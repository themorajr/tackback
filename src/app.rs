//! The background app: reacts to events and restores pinned windows.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Instant, SystemTime};

use windows::Win32::Foundation::HWND;

use crate::config::{self, Config, Hotkeys, Pin, Settings};
use crate::diagnostics;
use crate::engine::{self, Job, Mode, Outcome};
use crate::logger;
use crate::pinning::{self, PinError};
use crate::scheduler::{Cooldown, LAST_PASS, Scheduler, Trigger};
use crate::text;
use crate::topology::Monitor;
use crate::tray::{self, Tray};
use crate::win32::autostart;
use crate::win32::events::{Event, EventWindow, run_loop};
use crate::win32::folder::FolderWatch;
use crate::win32::instance::SingleInstance;
use crate::win32::{monitor, window};

/// Timer ids. Every other id is the handle of a window that just opened, and
/// those are always larger.
const RESTORE_TIMER: usize = 1;
const RELOAD_TIMER: usize = 2;
const MANUAL_TIMER: usize = 3;
const TRAY_TIMER: usize = 4;
const FIRST_WINDOW_ID: usize = 0x100;

/// Editors write a file in several steps, so wait for the last one.
const RELOAD_DELAY_MS: u32 = 300;
/// Try again this much later when the user is dragging a window.
const DRAG_DELAY_MS: u32 = 500;

/// Pause between the checks of a restore the user asked for.
const MANUAL_DELAY_MS: u32 = 500;
/// At sign-in the taskbar may not be ready for the icon yet.
const TRAY_DELAY_MS: u32 = 2000;
const TRAY_ATTEMPTS: u8 = 15;

mod command {
    pub const PIN: u16 = 1;
    pub const RESTORE: u16 = 2;
    pub const AUTO_RESTORE: u16 = 3;
    pub const AUTOSTART: u16 = 4;
    pub const OPEN_CONFIG: u16 = 5;
    pub const DUMP: u16 = 6;
    pub const QUIT: u16 = 7;
}

const PIN_HOTKEY: i32 = 1;
const RESTORE_HOTKEY: i32 = 2;

/// What one restore did, over all its passes, for the message at the end.
#[derive(Default)]
struct Summary {
    moved: HashSet<isize>,
    failed: BTreeSet<String>,
}

struct App {
    // Before `events`, whose window the icon belongs to.
    tray: Tray,
    tray_attempts: u8,
    events: EventWindow,
    /// The window that "pin" in the open menu refers to.
    menu_target: Option<isize>,
    config_path: PathBuf,
    config_stamp: Option<(SystemTime, u64)>,
    config: Config,
    scheduler: Scheduler,
    cooldown: Cooldown,
    /// Windows that just opened, with the number of the next check.
    launches: HashMap<isize, u8>,
    /// Main windows in the order they were first seen.
    known: Vec<isize>,
    /// Apps already reported as running with higher privileges.
    denied: HashSet<String>,
    /// Results of the automatic restore that is under way.
    summary: Summary,
    /// The restore the user asked for: the next pass and the results so far.
    manual: Option<(u8, Summary)>,
}

/// Runs until the user quits. An error means it could not start.
pub fn run() -> Result<(), String> {
    let Some(_instance) = SingleInstance::claim()
        .map_err(|e| format!("could not check for another tackback: {e}"))?
    else {
        return Err("tackback is already running".into());
    };

    let config_path = config::default_path().ok_or("%APPDATA% is not set")?;
    let loaded = config::load(&config_path);
    let broken = loaded.is_err();
    let config = loaded.unwrap_or_else(|e| {
        // The broken file stays as it is. Pinning refuses to replace it too.
        logger::error!("using default settings: {e}");
        Config::default()
    });
    logger::set_level(config.settings.log_level);

    let events = EventWindow::create().map_err(|e| format!("could not start: {e}"))?;
    let folder = config_path.parent().and_then(watch);
    let mut app = App {
        tray: Tray::new(events.hwnd()),
        tray_attempts: 0,
        events,
        menu_target: None,
        config_stamp: stamp(&config_path),
        config_path,
        config,
        scheduler: Scheduler::default(),
        cooldown: Cooldown::default(),
        launches: HashMap::new(),
        known: Vec::new(),
        denied: HashSet::new(),
        summary: Summary::default(),
        manual: None,
    };
    logger::info!("started, version {}", env!("CARGO_PKG_VERSION"));
    app.add_tray_icon();
    if broken {
        app.tray.warn(text::CONFIG_BROKEN);
    }
    app.register_hotkeys();
    app.trigger(Trigger::Startup);
    run_loop(folder.as_ref(), |event| app.handle(event));
    logger::info!("stopped");
    Ok(())
}

fn watch(folder: &Path) -> Option<FolderWatch> {
    fs::create_dir_all(folder).ok()?;
    FolderWatch::new(folder)
        .inspect_err(|e| logger::warning!("config changes need a restart: {e}"))
        .ok()
}

fn stamp(path: &Path) -> Option<(SystemTime, u64)> {
    let file = fs::metadata(path).ok()?;
    Some((file.modified().ok()?, file.len()))
}

fn primary_dpi() -> u32 {
    monitor::enumerate()
        .iter()
        .find(|m| m.primary)
        .map_or(96, |m| m.dpi)
}

/// Notepad is on every PC and always knows what to do with a text file, while
/// `.toml` often has no app at all.
fn open_in_notepad(path: &Path) -> Result<(), String> {
    let windows = std::env::var_os("SystemRoot").ok_or("%SystemRoot% is not set")?;
    Command::new(Path::new(&windows).join("System32").join("notepad.exe"))
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

impl App {
    /// Returns false to quit.
    fn handle(&mut self, event: Event) -> bool {
        match event {
            Event::System(trigger) => {
                self.trigger(trigger);
                if trigger == Trigger::DisplayChanged {
                    // The scale may have changed, and the icon size with it.
                    self.update_tray_icon();
                }
            }
            Event::Shown(window) => self.window_opened(window),
            Event::Uncloaked(window) => {
                // Switching virtual desktops must not undo a manual move.
                if !self.known.contains(&window) {
                    self.window_opened(window);
                }
            }
            Event::Timer(id) => match id {
                RESTORE_TIMER => self.restore_pass(),
                RELOAD_TIMER => self.reload_config(),
                MANUAL_TIMER => self.manual_pass(),
                TRAY_TIMER => self.add_tray_icon(),
                FIRST_WINDOW_ID.. => self.launch_pass(id as isize),
                _ => {}
            },
            Event::FolderChanged => self.events.set_timer(RELOAD_TIMER, RELOAD_DELAY_MS),
            Event::TrayClicked(x, y) => self.show_menu((x, y)),
            Event::TaskbarCreated => {
                self.tray_attempts = 0;
                self.add_tray_icon();
            }
            Event::Hotkey(PIN_HOTKEY) => self.pin(window::foreground()),
            Event::Hotkey(RESTORE_HOTKEY) => self.restore_now(),
            Event::Hotkey(_) => {}
            Event::Command(command::QUIT) => return false,
            Event::Command(id) => self.command(id),
            Event::Quit => return false,
        }
        true
    }

    fn trigger(&mut self, trigger: Trigger) {
        let start = self.scheduler.trigger(trigger);
        logger::debug!("{trigger:?}, restore planned: {start}");
        if start {
            // Starting the timer again is the debounce: the restore runs once
            // the last monitor has been quiet for the whole delay.
            self.events
                .set_timer(RESTORE_TIMER, self.config.settings.restore_delay_ms);
        }
    }

    fn restore_pass(&mut self) {
        let Some(pass) = self.scheduler.due() else {
            return;
        };
        if window::is_dragging() {
            self.events.set_timer(RESTORE_TIMER, DRAG_DELAY_MS);
            return;
        }
        let in_place = !self.config.settings.auto_restore || self.restore_all(pass);
        let delay = self.config.settings.verify_delay_ms;
        if self.scheduler.finish(in_place) && delay > 0 {
            self.events.set_timer(RESTORE_TIMER, delay);
        } else {
            let summary = std::mem::take(&mut self.summary);
            if !summary.moved.is_empty() {
                self.report(&summary);
            }
        }
    }

    /// Restores because the user asked, also while automatic restore is off.
    fn restore_now(&mut self) {
        self.manual = Some((1, Summary::default()));
        self.manual_pass();
    }

    fn manual_pass(&mut self) {
        let Some((pass, mut summary)) = self.manual.take() else {
            return;
        };
        let monitors = monitor::enumerate();
        let Some(jobs) = self.jobs(&monitors) else {
            self.tray.warn(text::LAYOUT_MISMATCH);
            return;
        };
        if jobs.is_empty() {
            self.tray.say(text::NOTHING_OPEN);
            return;
        }
        let mode = if pass < LAST_PASS {
            Mode::Manual
        } else {
            Mode::CheckOnly
        };
        summary.failed.clear();
        let mut done = true;
        for job in &jobs {
            done &= self.run(job, &monitors, mode, &mut summary);
        }
        if done || pass == LAST_PASS {
            self.report(&summary);
        } else {
            self.manual = Some((pass + 1, summary));
            self.events.set_timer(MANUAL_TIMER, MANUAL_DELAY_MS);
        }
    }

    fn report(&self, summary: &Summary) {
        let moved = summary.moved.len();
        if !summary.failed.is_empty() {
            let failed: Vec<&str> = summary.failed.iter().map(String::as_str).collect();
            self.tray
                .warn(&text::restored_some(moved, &failed.join(", ")));
        } else if moved > 0 {
            self.tray.say(&text::restored(moved));
        } else {
            self.tray.say(text::ALL_IN_PLACE);
        }
    }

    /// Saves where a window is. Only reached from the hotkey and the menu.
    fn pin(&mut self, window: Option<HWND>) {
        let monitors = monitor::enumerate();
        let window = window
            .and_then(|hwnd| window::inspect(hwnd, &monitors).ok())
            .filter(engine::is_pinnable);
        let Some(window) = window else {
            self.tray.warn(text::CANNOT_PIN);
            return;
        };
        match pinning::pin(&self.config_path, &window, &monitors) {
            Ok(saved) => {
                self.apply_config(saved.config);
                let name = text::app_name(window.exe_name());
                self.tray.say(&text::pinned(name, saved.result));
            }
            Err(PinError::OffScreen) => self.tray.warn(text::NOT_ON_A_MONITOR),
            Err(PinError::Config(e)) => {
                logger::error!("not pinned: {e}");
                self.tray.warn(text::NOT_SAVED);
            }
        }
    }

    fn show_menu(&mut self, position: (i32, i32)) {
        use tray::Item;

        let target = engine::topmost(&monitor::enumerate());
        self.menu_target = target.as_ref().map(|w| w.hwnd.0 as isize);
        let hotkeys = &self.config.settings.hotkeys;
        let pin = match &target {
            Some(window) => Item::Command {
                id: command::PIN,
                label: text::menu_pin(text::app_name(window.exe_name())),
                shortcut: hotkeys.pin.clone(),
            },
            None => Item::Disabled(text::MENU_PIN_NOTHING),
        };
        let simple = |id, label: &str| Item::Command {
            id,
            label: label.into(),
            shortcut: String::new(),
        };
        let items = [
            pin,
            Item::Command {
                id: command::RESTORE,
                label: text::MENU_RESTORE.into(),
                shortcut: hotkeys.restore.clone(),
            },
            Item::Separator,
            Item::Toggle {
                id: command::AUTO_RESTORE,
                label: text::MENU_AUTO,
                on: self.config.settings.auto_restore,
            },
            Item::Toggle {
                id: command::AUTOSTART,
                label: text::MENU_AUTOSTART,
                on: autostart::is_enabled(),
            },
            Item::Separator,
            simple(command::OPEN_CONFIG, text::MENU_CONFIG),
            simple(command::DUMP, text::MENU_DUMP),
            Item::Separator,
            simple(command::QUIT, text::MENU_QUIT),
        ];
        if let Err(e) = tray::show_menu(self.events.hwnd(), &items, position) {
            logger::error!("could not show the menu: {e}");
        }
    }

    fn command(&mut self, id: u16) {
        match id {
            command::PIN => {
                let target = self.menu_target.take();
                self.pin(target.map(|id| HWND(id as _)));
            }
            command::RESTORE => self.restore_now(),
            command::AUTO_RESTORE => {
                let on = !self.config.settings.auto_restore;
                self.change_settings(|settings| settings.auto_restore = on);
            }
            command::AUTOSTART => {
                if let Err(e) = autostart::set_enabled(!autostart::is_enabled()) {
                    logger::error!("could not change autostart: {e}");
                    self.tray.warn(text::AUTOSTART_FAILED);
                }
            }
            command::OPEN_CONFIG => {
                if let Err(e) = self.open_config() {
                    logger::error!("could not open the config: {e}");
                }
            }
            command::DUMP => {
                if let Err(e) = self.dump_windows() {
                    logger::error!("could not list the windows: {e}");
                }
            }
            _ => {}
        }
    }

    fn open_config(&self) -> Result<(), String> {
        if !self.config_path.exists() {
            config::save(&self.config_path, &self.config)?;
        }
        open_in_notepad(&self.config_path)
    }

    fn dump_windows(&self) -> Result<(), String> {
        let list = diagnostics::list_windows(false)?;
        let folder = self.config_path.with_file_name("logs");
        let path = folder.join("windows.txt");
        fs::create_dir_all(&folder)
            .and_then(|()| fs::write(&path, list))
            .map_err(|e| e.to_string())?;
        open_in_notepad(&path)
    }

    /// Changes settings in the file. Pinned positions stay untouched.
    fn change_settings(&mut self, change: impl FnOnce(&mut Settings)) {
        let saved = config::load(&self.config_path).and_then(|mut config| {
            change(&mut config.settings);
            config::save(&self.config_path, &config)?;
            Ok(config)
        });
        match saved {
            Ok(config) => self.apply_config(config),
            Err(e) => {
                logger::error!("settings not saved: {e}");
                self.tray.warn(text::NOT_SAVED);
            }
        }
    }

    /// Switches to a config that is already on disk.
    fn apply_config(&mut self, config: Config) {
        self.config_stamp = stamp(&self.config_path);
        logger::set_level(config.settings.log_level);
        let old = std::mem::replace(&mut self.config, config);
        if old.settings.hotkeys != self.config.settings.hotkeys {
            self.register_hotkeys();
        }
        if old.settings.auto_restore != self.config.settings.auto_restore {
            logger::info!("automatic restore: {}", self.config.settings.auto_restore);
            self.update_tray_icon();
        }
    }

    fn register_hotkeys(&self) {
        let hotkeys = &self.config.settings.hotkeys;
        for (id, shortcut) in [
            (PIN_HOTKEY, &hotkeys.pin),
            (RESTORE_HOTKEY, &hotkeys.restore),
        ] {
            self.events.unregister_hotkey(id);
            // Loading the config already refused shortcuts that make no sense.
            let Ok(Some(hotkey)) = Hotkeys::parse(shortcut) else {
                continue;
            };
            if let Err(e) = self.events.register_hotkey(id, hotkey) {
                logger::warning!("shortcut {hotkey} is not available: {e}");
                self.tray.warn(&text::hotkey_taken(shortcut));
            }
        }
    }

    fn add_tray_icon(&mut self) {
        if self.tray.add(self.paused(), primary_dpi()) {
            logger::debug!("tray icon added");
            return;
        }
        self.tray_attempts += 1;
        if self.tray_attempts < TRAY_ATTEMPTS {
            self.events.set_timer(TRAY_TIMER, TRAY_DELAY_MS);
        } else {
            // Explorer announces itself when it does start.
            logger::warning!("the taskbar does not accept the tray icon");
        }
    }

    fn update_tray_icon(&mut self) {
        self.tray.update(self.paused(), primary_dpi());
    }

    const fn paused(&self) -> bool {
        !self.config.settings.auto_restore
    }

    /// Returns true when every pinned window was already in place.
    fn restore_all(&mut self, pass: u8) -> bool {
        let monitors = monitor::enumerate();
        let Some(jobs) = self.jobs(&monitors) else {
            if pass == 1 {
                logger::info!(
                    "no pins for these {} monitors, nothing moved",
                    monitors.len()
                );
            }
            // A monitor may still be waking up, so look again.
            return false;
        };
        let mode = if pass < LAST_PASS {
            Mode::Automatic
        } else {
            Mode::CheckOnly
        };
        let mut summary = std::mem::take(&mut self.summary);
        summary.failed.clear();
        let mut in_place = true;
        for job in &jobs {
            in_place &= self.run(job, &monitors, mode, &mut summary);
        }
        self.summary = summary;
        in_place
    }

    /// `None` when no profile fits the monitors.
    fn jobs(&mut self, monitors: &[Monitor]) -> Option<Vec<Job>> {
        self.known.retain(|&id| window::exists(id));
        let windows = engine::main_windows(monitors, &self.known)
            .inspect_err(|e| logger::error!("{e}"))
            .unwrap_or_default();
        for window in &windows {
            let id = window.hwnd.0 as isize;
            if !self.known.contains(&id) {
                self.known.push(id);
            }
        }
        Some(engine::jobs(self.config.profile(monitors)?, &windows))
    }

    /// Returns true when there is nothing left to do for this window.
    fn run(&mut self, job: &Job, monitors: &[Monitor], mode: Mode, summary: &mut Summary) -> bool {
        let name = text::app_name(&job.name);
        match engine::run(job, monitors, mode) {
            Outcome::InPlace(_) | Outcome::Fullscreen => true,
            Outcome::OffScreen => {
                summary.failed.insert(name.into());
                true
            }
            Outcome::Moved => {
                self.cooldown.start(job.hwnd.0 as isize, Instant::now());
                summary.moved.insert(job.hwnd.0 as isize);
                false
            }
            Outcome::Misplaced(_) => {
                summary.moved.remove(&(job.hwnd.0 as isize));
                summary.failed.insert(name.into());
                false
            }
            Outcome::Failed(window::MoveError::AccessDenied) => {
                if self.denied.insert(job.name.clone()) {
                    logger::warning!("{}: {}", job.name, window::MoveError::AccessDenied);
                    self.tray.warn(&text::needs_admin(name));
                }
                summary.failed.insert(name.into());
                true
            }
            Outcome::Failed(e) => {
                logger::warning!("could not move {}: {e}", job.name);
                summary.failed.insert(name.into());
                false
            }
        }
    }

    fn window_opened(&mut self, id: isize) {
        // Menus and tooltips land here too, so drop what no pin asks for early.
        if !self.config.settings.auto_restore || self.cooldown.active(id, Instant::now()) {
            return;
        }
        let Some(exe_name) = window::exe_name(HWND(id as _)) else {
            return;
        };
        let wanted = |pin: &Pin| {
            pin.enabled && pin.restore_on_launch && pin.exe_name.eq_ignore_ascii_case(&exe_name)
        };
        if self
            .config
            .profiles
            .iter()
            .flat_map(|p| &p.pins)
            .any(wanted)
        {
            self.launches.insert(id, 1);
            self.events
                .set_timer(id as usize, self.config.settings.launch_delay_ms);
        }
    }

    /// Places a window that just opened. A second check follows because apps
    /// often apply their own remembered position a moment later.
    fn launch_pass(&mut self, id: isize) {
        let Some(pass) = self.launches.remove(&id) else {
            return;
        };
        // Unlocking restores everything, this window included.
        if !self.scheduler.ready() || !window::exists(id) {
            return;
        }
        if window::is_dragging() {
            self.launches.insert(id, pass);
            self.events.set_timer(id as usize, DRAG_DELAY_MS);
            return;
        }
        let monitors = monitor::enumerate();
        let job = self
            .jobs(&monitors)
            .unwrap_or_default()
            .into_iter()
            .find(|job| job.hwnd.0 as isize == id && job.restore_on_launch);
        if let Some(job) = job {
            self.run(&job, &monitors, Mode::Automatic, &mut Summary::default());
        }
        let delay = self.config.settings.verify_delay_ms;
        if pass == 1 && delay > 0 {
            self.launches.insert(id, 2);
            self.events.set_timer(id as usize, delay);
        }
    }

    fn reload_config(&mut self) {
        let stamp = stamp(&self.config_path);
        if stamp == self.config_stamp {
            return;
        }
        self.config_stamp = stamp;
        match config::load(&self.config_path) {
            Ok(config) => {
                self.apply_config(config);
                logger::info!("config reloaded");
            }
            Err(e) => {
                logger::error!("config not reloaded, keeping the previous one: {e}");
                self.tray.warn(text::CONFIG_BROKEN);
            }
        }
    }
}

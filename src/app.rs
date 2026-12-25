//! The background app: reacts to events and restores pinned windows.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Instant, SystemTime};

use windows::Win32::Foundation::HWND;

use crate::config::{self, Config, Hotkeys, Pin, Profile};
use crate::diagnostics;
use crate::engine::{self, Job, Mode, Outcome};
use crate::hotkey::Hotkey;
use crate::logger;
use crate::pinning::{self, PinError};
use crate::restore::ShowState;
use crate::scheduler::{Cooldown, LAST_PASS, Scheduler, Trigger};
use crate::settings::model::Model;
use crate::settings::ui::{Action, Shortcut};
use crate::settings::{SECOND_CHECK_MS, Settings};
use crate::text;
use crate::topology::Monitor;
use crate::tray::{self, Tray};
use crate::win32::autostart;
use crate::win32::events::{self, Event, EventWindow, run_loop};
use crate::win32::folder::FolderWatch;
use crate::win32::instance::SingleInstance;
use crate::win32::{monitor, window};

/// Timer ids. Every other id is the handle of a window that just opened, and
/// those are always larger.
const RESTORE_TIMER: usize = 1;
const RELOAD_TIMER: usize = 2;
const MANUAL_TIMER: usize = 3;
const TRAY_TIMER: usize = 4;
const TOAST_TIMER: usize = 5;
const FIRST_WINDOW_ID: usize = 0x100;

/// Editors write a file in several steps, so wait for the last one.
const RELOAD_DELAY_MS: u32 = 300;
/// Try again this much later when the user is dragging a window.
const DRAG_DELAY_MS: u32 = 500;

/// Enough for the animation when a minimized window opens.
const REOPEN_DELAY_MS: u32 = 300;
/// Pause between the checks of a restore the user asked for.
const MANUAL_DELAY_MS: u32 = 500;
/// At sign-in the taskbar may not be ready for the icon yet.
const TRAY_DELAY_MS: u32 = 2000;
const TOAST_MS: u32 = 6000;
const TRAY_ATTEMPTS: u8 = 15;

mod command {
    pub const PIN: u16 = 1;
    pub const RESTORE: u16 = 2;
    pub const AUTO_RESTORE: u16 = 3;
    pub const AUTOSTART: u16 = 4;
    pub const OPEN_CONFIG: u16 = 5;
    pub const DUMP: u16 = 6;
    pub const QUIT: u16 = 7;
    pub const OPEN: u16 = 8;
}

const PIN_HOTKEY: i32 = 1;
const RESTORE_HOTKEY: i32 = 2;

/// What one restore did, over all its passes, for the message at the end.
#[derive(Default)]
struct Summary {
    moved: HashSet<isize>,
    failed: BTreeSet<String>,
}

#[derive(Clone, Copy)]
struct Launch {
    pass: u8,
    /// Opened again after being minimized, so the app itself is not new.
    reopened: bool,
}

struct App {
    settings: Option<Settings>,
    /// The pins before the last change made in Settings.
    undo: Option<Vec<Profile>>,
    /// The user is typing a new shortcut, and the old ones are released.
    recording: bool,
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
    /// Windows that just opened and still have to be checked.
    launches: HashMap<isize, Launch>,
    /// Windows that got their place while minimized. Windows may scale them
    /// when they open again, so they need a look then.
    minimized: HashSet<isize>,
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
        logger::info!("already running, showing its settings");
        return if events::open_running() {
            Ok(())
        } else {
            Err("tackback is already running".into())
        };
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
    text::set_language(config.settings.language);

    let events = EventWindow::create().map_err(|e| format!("could not start: {e}"))?;
    let folder = config_path.parent().and_then(watch);
    let mut app = App {
        settings: None,
        undo: None,
        recording: false,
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
        minimized: HashSet::new(),
        known: Vec::new(),
        denied: HashSet::new(),
        summary: Summary::default(),
        manual: None,
    };
    logger::info!("started, version {}", env!("CARGO_PKG_VERSION"));
    app.add_tray_icon();
    if broken {
        app.tray.warn(text::CONFIG_BROKEN.get());
    }
    app.register_hotkeys();
    if !broken && app.config.profiles.iter().all(|p| p.pins.is_empty()) {
        // Nothing to do yet, so show where to start.
        app.open_settings();
    }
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
                    self.refresh_settings();
                }
            }
            Event::Shown(window) => self.window_opened(window),
            Event::Uncloaked(window) => {
                // Switching virtual desktops must not undo a manual move.
                if !self.known.contains(&window) {
                    self.window_opened(window);
                }
            }
            Event::Reopened(window) => {
                if self.minimized.remove(&window) {
                    let launch = Launch {
                        pass: 1,
                        reopened: true,
                    };
                    self.launches.insert(window, launch);
                    self.events.set_timer(window as usize, REOPEN_DELAY_MS);
                }
            }
            Event::Timer(id) => match id {
                RESTORE_TIMER => self.restore_pass(),
                RELOAD_TIMER => self.reload_config(),
                MANUAL_TIMER => self.manual_pass(),
                TRAY_TIMER => self.add_tray_icon(),
                TOAST_TIMER => self.hide_toast(),
                FIRST_WINDOW_ID.. => self.launch_pass(id as isize),
                _ => {}
            },
            Event::FolderChanged => self.events.set_timer(RELOAD_TIMER, RELOAD_DELAY_MS),
            Event::OpenSettings => self.open_settings(),
            Event::TrayMenu(x, y) => self.show_menu((x, y)),
            Event::Settings(event) => {
                let action = self.settings.as_mut().and_then(|s| s.handle(event));
                if let Some(action) = action {
                    self.act(action);
                }
            }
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
            self.warn(text::LAYOUT_MISMATCH.get());
            return;
        };
        if jobs.is_empty() {
            self.say(text::NOTHING_OPEN.get());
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

    fn report(&mut self, summary: &Summary) {
        let moved = summary.moved.len();
        if !summary.failed.is_empty() {
            let failed: Vec<&str> = summary.failed.iter().map(String::as_str).collect();
            self.warn(&text::restored_some(moved, &failed.join(", ")));
        } else if moved > 0 {
            self.say(&text::restored(moved));
        } else {
            self.say(text::ALL_IN_PLACE.get());
        }
    }

    /// Saves where a window is. Only reached from the hotkey and the menu.
    fn pin(&mut self, window: Option<HWND>) {
        let monitors = monitor::enumerate();
        let window = window
            .and_then(|hwnd| window::inspect(hwnd, &monitors).ok())
            .filter(engine::is_pinnable);
        let Some(window) = window else {
            self.warn(text::CANNOT_PIN.get());
            return;
        };
        let before = self.config.profiles.clone();
        match pinning::pin(&self.config_path, &window, &monitors) {
            Ok(saved) => {
                self.apply_config(saved.config);
                let name = text::app_name(window.exe_name());
                let message = text::pinned(name, saved.result);
                if !self.toast(&message, Some(before)) {
                    self.tray.say(&message);
                }
            }
            Err(PinError::OffScreen) => self.warn(text::NOT_ON_A_MONITOR.get()),
            Err(PinError::Config(e)) => {
                logger::error!("not pinned: {e}");
                self.warn(text::NOT_SAVED.get());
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
            None => Item::Disabled(text::MENU_PIN_NOTHING.get()),
        };
        let simple = |id, label: &str| Item::Command {
            id,
            label: label.into(),
            shortcut: String::new(),
        };
        let items = [
            simple(command::OPEN, text::MENU_OPEN.get()),
            Item::Separator,
            pin,
            Item::Command {
                id: command::RESTORE,
                label: text::MENU_RESTORE.get().into(),
                shortcut: hotkeys.restore.clone(),
            },
            Item::Separator,
            Item::Toggle {
                id: command::AUTO_RESTORE,
                label: text::MENU_AUTO.get(),
                on: self.config.settings.auto_restore,
            },
            Item::Toggle {
                id: command::AUTOSTART,
                label: text::MENU_AUTOSTART.get(),
                on: autostart::is_enabled(),
            },
            Item::Separator,
            simple(command::OPEN_CONFIG, text::MENU_CONFIG.get()),
            simple(command::DUMP, text::MENU_DUMP.get()),
            Item::Separator,
            simple(command::QUIT, text::MENU_QUIT.get()),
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
            command::OPEN => self.open_settings(),
            command::RESTORE => self.restore_now(),
            command::AUTO_RESTORE => {
                let on = !self.config.settings.auto_restore;
                self.change(|config| config.settings.auto_restore = on);
            }
            command::AUTOSTART => self.set_autostart(!autostart::is_enabled()),
            command::OPEN_CONFIG => self.open_config(),
            command::DUMP => {
                if let Err(e) = self.dump_windows() {
                    logger::error!("could not list the windows: {e}");
                }
            }
            _ => {}
        }
    }

    fn set_autostart(&mut self, on: bool) {
        if let Err(e) = autostart::set_enabled(on) {
            logger::error!("could not change autostart: {e}");
            self.warn(text::AUTOSTART_FAILED.get());
        }
        self.refresh_settings();
    }

    fn open_config(&self) {
        let opened = if self.config_path.exists() {
            Ok(())
        } else {
            config::save(&self.config_path, &self.config)
        }
        .and_then(|()| open_in_notepad(&self.config_path));
        if let Err(e) = opened {
            logger::error!("could not open the config: {e}");
        }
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

    /// Changes the config on disk because the user asked. Starts from the file
    /// as it is now, it may have been edited a moment ago.
    fn change(&mut self, change: impl FnOnce(&mut Config)) -> bool {
        let saved = config::load(&self.config_path).and_then(|mut config| {
            change(&mut config);
            config::save(&self.config_path, &config)?;
            Ok(config)
        });
        match saved {
            Ok(config) => {
                logger::debug!("config saved");
                self.apply_config(config);
                true
            }
            Err(e) => {
                logger::error!("settings not saved: {e}");
                self.warn(text::NOT_SAVED.get());
                false
            }
        }
    }

    fn open_settings(&mut self) {
        self.refresh_settings();
        if let Some(settings) = &self.settings {
            settings.show();
            return;
        }
        let model = Model::new(&self.config, &monitor::enumerate(), autostart::is_enabled());
        match Settings::open(model) {
            Ok(settings) => {
                logger::debug!("settings window opened");
                self.settings = Some(settings);
            }
            Err(e) => logger::error!("could not open the settings window: {e}"),
        }
    }

    /// Shows the current state in the Settings window, if it is open.
    fn refresh_settings(&mut self) {
        if let Some(settings) = &mut self.settings {
            settings.update(Model::new(
                &self.config,
                &monitor::enumerate(),
                autostart::is_enabled(),
            ));
        }
    }

    /// Does what the user asked for in the Settings window.
    fn act(&mut self, action: Action) {
        match action {
            Action::Minimize => {}
            Action::CloseToast => self.undo = None,
            Action::Close => {
                self.settings = None;
                self.undo = None;
                if self.recording {
                    self.recording = false;
                    self.register_hotkeys();
                }
            }
            Action::ListWindows => self.list_open_windows(),
            Action::SetEnabled(row, on) => {
                // Undoing an earlier step would take this one back too.
                self.hide_toast();
                self.edit_pin(row, |pins, i| pins[i].enabled = on);
            }
            Action::Unpin(row) => {
                let before = self.config.profiles.clone();
                if let Some(name) = self.edit_pin(row, |pins, i| {
                    pins.remove(i);
                }) {
                    logger::info!("{name} unpinned");
                    self.toast(&text::unpinned(&name), Some(before));
                }
            }
            Action::PinWindow(id) => self.pin(Some(HWND(id as _))),
            Action::Undo => {
                if let Some(profiles) = self.undo.take() {
                    self.change(|config| config.profiles = profiles);
                }
            }
            Action::Restore => self.restore_now(),
            Action::SetAutoRestore(on) => {
                self.change(|config| config.settings.auto_restore = on);
            }
            Action::SetAutostart(on) => self.set_autostart(on),
            Action::Record(true) => {
                self.recording = true;
                // Or the old shortcut would do its job instead of arriving.
                self.events.unregister_hotkey(PIN_HOTKEY);
                self.events.unregister_hotkey(RESTORE_HOTKEY);
            }
            Action::Record(false) => {
                self.recording = false;
                self.register_hotkeys();
            }
            Action::SetHotkey(shortcut, hotkey) => self.set_hotkey(shortcut, hotkey),
            Action::SetRestoreDelay(delay) => {
                self.change(|config| config.settings.restore_delay_ms = delay);
            }
            Action::SetSecondCheck(on) => {
                let delay = if on { SECOND_CHECK_MS } else { 0 };
                self.change(|config| config.settings.verify_delay_ms = delay);
            }
            Action::SetLanguage(language) => {
                self.change(|config| config.settings.language = language);
            }
            Action::OpenConfig => self.open_config(),
        }
    }

    fn list_open_windows(&mut self) {
        let Some(settings) = &mut self.settings else {
            return;
        };
        let monitors = monitor::enumerate();
        let windows = engine::main_windows(&monitors, &self.known).unwrap_or_default();
        let mut model = settings.model().clone();
        model.set_open(&self.config, &monitors, &windows);
        settings.update(model);
    }

    /// Changes the pins a row of the Settings window belongs to. Returns the
    /// app's name, or `None` when the file has changed in the meantime.
    fn edit_pin(&mut self, row: usize, edit: impl FnOnce(&mut Vec<Pin>, usize)) -> Option<String> {
        let row = self.settings.as_ref()?.model().rows.get(row)?.clone();
        let mut found = false;
        let saved = self.change(|config| {
            let Some(profile) = config.profiles.get_mut(row.profile) else {
                return;
            };
            if let Some(i) = profile.pins.iter().position(|pin| *pin == row.pin) {
                found = true;
                edit(&mut profile.pins, i);
            }
        });
        (saved && found).then_some(row.name)
    }

    fn set_hotkey(&mut self, shortcut: Shortcut, hotkey: Hotkey) {
        self.recording = false;
        // Try it first, so the old one stays when another app has this one.
        let free = self.events.register_hotkey(PIN_HOTKEY, hotkey).is_ok();
        self.events.unregister_hotkey(PIN_HOTKEY);
        if free {
            self.change(|config| {
                let hotkeys = &mut config.settings.hotkeys;
                match shortcut {
                    Shortcut::Pin => hotkeys.pin = hotkey.to_string(),
                    Shortcut::Restore => hotkeys.restore = hotkey.to_string(),
                }
            });
        } else {
            self.warn(text::HOTKEY_TAKEN.get());
        }
        self.register_hotkeys();
    }

    /// Tells the user something, in the Settings window if they look at it.
    fn say(&mut self, message: &str) {
        if !self.toast(message, None) {
            self.tray.say(message);
        }
    }

    fn warn(&mut self, message: &str) {
        if !self.toast(message, None) {
            self.tray.warn(message);
        }
    }

    /// `undo` holds the pins from before what the message is about. Returns
    /// false when the Settings window is not there to show it.
    fn toast(&mut self, message: &str, undo: Option<Vec<Profile>>) -> bool {
        let Some(settings) = self.settings.as_mut().filter(|s| s.is_visible()) else {
            return false;
        };
        settings.toast(message, undo.is_some());
        self.undo = undo;
        self.events.set_timer(TOAST_TIMER, TOAST_MS);
        true
    }

    fn hide_toast(&mut self) {
        self.undo = None;
        if let Some(settings) = &mut self.settings {
            settings.hide_toast();
        }
    }

    /// Switches to a config that is already on disk.
    fn apply_config(&mut self, config: Config) {
        self.config_stamp = stamp(&self.config_path);
        logger::set_level(config.settings.log_level);
        text::set_language(config.settings.language);
        let old = std::mem::replace(&mut self.config, config);
        if old.settings.hotkeys != self.config.settings.hotkeys {
            self.register_hotkeys();
        }
        if old.settings.auto_restore != self.config.settings.auto_restore {
            logger::info!("automatic restore: {}", self.config.settings.auto_restore);
            self.update_tray_icon();
        }
        if old.settings.language != self.config.settings.language {
            // Both still show the old one.
            self.update_tray_icon();
            self.hide_toast();
        }
        self.refresh_settings();
    }

    fn register_hotkeys(&mut self) {
        let hotkeys = self.config.settings.hotkeys.clone();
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
                self.warn(&text::hotkey_taken(shortcut));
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
        self.minimized.retain(|&id| window::exists(id));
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
            Outcome::Adjusted => false,
            outcome @ (Outcome::Moved | Outcome::MovedMinimized) => {
                if matches!(outcome, Outcome::MovedMinimized) {
                    self.minimized.insert(job.hwnd.0 as isize);
                }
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
                    self.warn(&text::needs_admin(name));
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
            let launch = Launch {
                pass: 1,
                reopened: false,
            };
            self.launches.insert(id, launch);
            self.events
                .set_timer(id as usize, self.config.settings.launch_delay_ms);
        }
    }

    /// Places a window that just opened. A second check follows because apps
    /// often apply their own remembered position a moment later.
    fn launch_pass(&mut self, id: isize) {
        let Some(launch) = self.launches.remove(&id) else {
            return;
        };
        // Unlocking restores everything, this window included.
        if !self.scheduler.ready() || !window::exists(id) {
            return;
        }
        if window::is_dragging() {
            self.launches.insert(id, launch);
            self.events.set_timer(id as usize, DRAG_DELAY_MS);
            return;
        }
        let monitors = monitor::enumerate();
        let job = self
            .jobs(&monitors)
            .unwrap_or_default()
            .into_iter()
            .find(|job| job.hwnd.0 as isize == id && (launch.reopened || job.restore_on_launch));
        if let Some(mut job) = job {
            if launch.reopened && job.target.state == ShowState::Minimized {
                // The user wants to see it now.
                job.target.state = ShowState::Normal;
            }
            self.run(&job, &monitors, Mode::Automatic, &mut Summary::default());
        }
        let delay = if launch.reopened {
            REOPEN_DELAY_MS
        } else {
            self.config.settings.verify_delay_ms
        };
        if launch.pass == 1 && delay > 0 {
            self.launches.insert(id, Launch { pass: 2, ..launch });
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
                self.warn(text::CONFIG_BROKEN.get());
            }
        }
    }
}

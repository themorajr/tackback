//! The background app: reacts to events and restores pinned windows.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

use windows::Win32::Foundation::HWND;

use crate::config::{self, Config, Pin};
use crate::engine::{self, Job, Mode, Outcome};
use crate::logger;
use crate::scheduler::{Cooldown, LAST_PASS, Scheduler, Trigger};
use crate::topology::Monitor;
use crate::win32::events::{Event, EventWindow, run_loop};
use crate::win32::folder::FolderWatch;
use crate::win32::instance::SingleInstance;
use crate::win32::{monitor, window};

/// Timer ids. Every other id is the handle of a window that just opened, and
/// those are always larger.
const RESTORE_TIMER: usize = 1;
const RELOAD_TIMER: usize = 2;
const FIRST_WINDOW_ID: usize = 0x100;

/// Editors write a file in several steps, so wait for the last one.
const RELOAD_DELAY_MS: u32 = 300;
/// Try again this much later when the user is dragging a window.
const DRAG_DELAY_MS: u32 = 500;

struct App {
    events: EventWindow,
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
}

/// Runs until the user quits. An error means it could not start.
pub fn run() -> Result<(), String> {
    let Some(_instance) = SingleInstance::claim()
        .map_err(|e| format!("could not check for another tackback: {e}"))?
    else {
        return Err("tackback is already running".into());
    };

    let config_path = config::default_path().ok_or("%APPDATA% is not set")?;
    let config = config::load(&config_path).unwrap_or_else(|e| {
        // The broken file stays as it is. Pinning refuses to replace it too.
        logger::error!("using default settings: {e}");
        Config::default()
    });
    logger::set_level(config.settings.log_level);

    let events = EventWindow::create().map_err(|e| format!("could not start: {e}"))?;
    let folder = config_path.parent().and_then(watch);
    let mut app = App {
        events,
        config_stamp: stamp(&config_path),
        config_path,
        config,
        scheduler: Scheduler::default(),
        cooldown: Cooldown::default(),
        launches: HashMap::new(),
        known: Vec::new(),
        denied: HashSet::new(),
    };
    logger::info!("started, version {}", env!("CARGO_PKG_VERSION"));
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

impl App {
    /// Returns false to quit.
    fn handle(&mut self, event: Event) -> bool {
        match event {
            Event::System(trigger) => self.trigger(trigger),
            Event::Shown(window) => self.window_opened(window),
            Event::Uncloaked(window) => {
                // Switching virtual desktops must not undo a manual move.
                if !self.known.contains(&window) {
                    self.window_opened(window);
                }
            }
            Event::Timer(id) => {
                self.events.stop_timer(id);
                match id {
                    RESTORE_TIMER => self.restore_pass(),
                    RELOAD_TIMER => self.reload_config(),
                    FIRST_WINDOW_ID.. => self.launch_pass(id as isize),
                    _ => {}
                }
            }
            Event::FolderChanged => self.events.set_timer(RELOAD_TIMER, RELOAD_DELAY_MS),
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
        }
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
        let mut in_place = true;
        for job in &jobs {
            in_place &= self.run(job, &monitors, mode);
        }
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
    fn run(&mut self, job: &Job, monitors: &[Monitor], mode: Mode) -> bool {
        match engine::run(job, monitors, mode) {
            Outcome::InPlace(_) | Outcome::OffScreen | Outcome::Fullscreen => true,
            Outcome::Moved => {
                self.cooldown.start(job.hwnd.0 as isize, Instant::now());
                false
            }
            Outcome::Misplaced(_) => false,
            Outcome::Failed(window::MoveError::AccessDenied) => {
                if self.denied.insert(job.name.clone()) {
                    logger::warning!("{}: {}", job.name, window::MoveError::AccessDenied);
                }
                true
            }
            Outcome::Failed(e) => {
                logger::warning!("could not move {}: {e}", job.name);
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
            self.run(&job, &monitors, Mode::Automatic);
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
                logger::set_level(config.settings.log_level);
                self.config = config;
                logger::info!("config reloaded");
            }
            Err(e) => logger::error!("config not reloaded, keeping the previous one: {e}"),
        }
    }
}

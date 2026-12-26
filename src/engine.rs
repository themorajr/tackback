//! Puts pinned windows in place. Shared by the command line and the background
//! app. It receives saved positions read-only.

use windows::Win32::Foundation::HWND;

use crate::config::{Pin, Profile};
use crate::logger;
use crate::matcher::{WindowKind, assign, best_pin, classify, is_splash};
use crate::restore::{Placement, Plan, ShowState, Target, is_fullscreen, plan};
use crate::topology::Monitor;
use crate::win32::window::{MoveError, WindowInfo, enumerate, execute, inspect};

/// Main windows, those in `known` first and in that order, then the largest.
/// Whoever is first gets the pin, so a popout does not take it from the window
/// that had it.
pub fn main_windows(monitors: &[Monitor], known: &[isize]) -> Result<Vec<WindowInfo>, String> {
    let mut windows = enumerate(monitors).map_err(|e| format!("could not list windows: {e}"))?;
    windows.retain(is_pinnable);
    windows.sort_by_key(|w| {
        let id = w.hwnd.0 as isize;
        let rank = known.iter().position(|&k| k == id).unwrap_or(known.len());
        (rank, std::cmp::Reverse(w.placement.normal.area()))
    });
    Ok(windows)
}

/// A main window of an app other than tackback itself.
pub fn is_pinnable(window: &WindowInfo) -> bool {
    window.pid != std::process::id() && classify(&window.traits) == WindowKind::Main
}

/// The window the user most likely means when they pick "pin" from the tray
/// menu, where the menu itself has the focus.
pub fn topmost(monitors: &[Monitor]) -> Option<WindowInfo> {
    enumerate(monitors)
        .ok()?
        .into_iter()
        .find(|w| is_pinnable(w) && w.placement.state != ShowState::Minimized)
}

/// One window that has to be at one place.
pub struct Job {
    pub name: String,
    pub hwnd: HWND,
    pub target: Target,
    pub restore_on_launch: bool,
}

pub fn jobs(profile: &Profile, windows: &[WindowInfo]) -> Vec<Job> {
    let is_splash = |window: &WindowInfo| {
        best_pin(&profile.pins, &window.subject()).is_some_and(|p| {
            let pinned = profile.pins[p].target().frame.area();
            is_splash(
                window.traits.resizable,
                window.placement.normal.area(),
                pinned,
            )
        })
    };
    let windows: Vec<_> = windows.iter().filter(|w| !is_splash(w)).collect();
    let subjects: Vec<_> = windows.iter().map(|w| w.subject()).collect();
    for subject in &subjects {
        let same_app = |pin: &Pin| pin.exe_name.eq_ignore_ascii_case(subject.exe_name);
        if best_pin(&profile.pins, subject).is_none() && profile.pins.iter().any(same_app) {
            logger::debug!(
                "no pin of {} fits its window of class {}",
                subject.exe_name,
                subject.class
            );
        }
    }
    assign(&profile.pins, &subjects)
        .into_iter()
        .map(|(p, w)| {
            let pin = &profile.pins[p];
            Job {
                name: pin.exe_name.clone(),
                hwnd: windows[w].hwnd,
                target: pin.target(),
                restore_on_launch: pin.restore_on_launch,
            }
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// The user asked for it.
    Manual,
    /// Like `Manual`, but leaves fullscreen games and videos alone.
    Automatic,
    /// Looks without moving anything.
    CheckOnly,
}

pub enum Outcome {
    InPlace(Placement),
    /// Asked to move. Where it lands is known at the next check.
    Moved,
    /// Like `Moved`, but the window is minimized. If it has to change to a
    /// monitor with another scale, Windows resizes it when it opens again.
    MovedMinimized,
    /// Corrected something the user does not see.
    Adjusted,
    Misplaced(Placement),
    OffScreen,
    Fullscreen,
    Failed(MoveError),
}

/// Checks one window and moves it if needed.
pub fn run(job: &Job, monitors: &[Monitor], mode: Mode) -> Outcome {
    let Job { name, target, .. } = job;
    let placement = match inspect(job.hwnd, monitors) {
        Ok(window) => window.placement,
        Err(e) => return Outcome::Failed(e.into()),
    };
    let step = plan(&placement, target, monitors);
    match step {
        Plan::AlreadyThere => {
            let state = placement.state.label();
            logger::debug!("{name} is in place at {}, {state}", placement.frame());
            Outcome::InPlace(placement)
        }
        Plan::OffScreen => {
            logger::warning!("{name}: {} is on no monitor, not moved", target.frame);
            Outcome::OffScreen
        }
        Plan::SetNormal { .. } => {
            if mode == Mode::CheckOnly {
                logger::debug!("{name} keeps its own size under the maximized one");
                return Outcome::InPlace(placement);
            }
            match execute(job.hwnd, &step) {
                Ok(()) => {
                    logger::debug!("{name}: corrected the size under the maximized one");
                    Outcome::Adjusted
                }
                Err(e) => Outcome::Failed(e),
            }
        }
        Plan::Move { .. } | Plan::Minimize { .. } => {
            if mode == Mode::CheckOnly {
                logger::warning!(
                    "{name} did not stay at {}, it is at {}, {}",
                    target.frame,
                    placement.frame(),
                    placement.state.label()
                );
                return Outcome::Misplaced(placement);
            }
            if mode == Mode::Automatic && is_fullscreen(&placement, monitors) {
                logger::info!("{name} is fullscreen, not moved");
                return Outcome::Fullscreen;
            }
            match execute(job.hwnd, &step) {
                Ok(()) => {
                    logger::info!(
                        "{name} moved from {} ({}) to {} ({})",
                        placement.frame(),
                        placement.state.label(),
                        target.frame,
                        target.state.label()
                    );
                    if matches!(step, Plan::Minimize { .. }) {
                        Outcome::MovedMinimized
                    } else {
                        Outcome::Moved
                    }
                }
                Err(e) => Outcome::Failed(e),
            }
        }
    }
}

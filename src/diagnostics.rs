//! The command line tools: listing, placing, pinning and restoring windows.

use std::fmt::Write;
use std::thread::sleep;
use std::time::Duration;

use windows::Win32::Foundation::HWND;

use crate::config::{self, Pinned};
use crate::logger;
use crate::matcher::{WindowKind, assign, classify};
use crate::restore::{Plan, Target, capture, plan};
use crate::topology::{Monitor, monitor_at};
use crate::win32::window::{WindowInfo, enumerate, execute, inspect};
use crate::win32::{local_datetime, local_timestamp, monitor};

/// A report of the monitors and windows, for finding an app's class and title.
pub fn list_windows(all: bool) -> Result<String, String> {
    let monitors = monitor::enumerate();
    let windows = enumerate(&monitors).map_err(|e| format!("could not list windows: {e}"))?;

    let mut out = format!("tackback window list, {}\n\nMONITORS\n", local_timestamp());
    for (index, m) in monitors.iter().enumerate() {
        let primary = if m.primary { "  primary" } else { "" };
        let _ = writeln!(
            out,
            "  {}  {}  {}  bounds {}  work {}  dpi {} ({}%){primary}",
            index + 1,
            m.name,
            if m.id.is_empty() { "no EDID" } else { &m.id },
            m.bounds,
            m.work,
            m.dpi,
            m.dpi * 100 / 96,
        );
    }

    let (main, other): (Vec<_>, Vec<_>) = windows
        .iter()
        .map(|w| (classify(&w.traits), w))
        .partition(|(kind, _)| *kind == WindowKind::Main);
    let shown = other
        .into_iter()
        .filter(|(kind, _)| all || *kind != WindowKind::Hidden);

    out.push_str("\nMAIN WINDOWS\n");
    for (kind, window) in main {
        describe(&mut out, kind, window, &monitors);
    }
    out.push_str("\nOTHER WINDOWS (never pinned)\n");
    for (kind, window) in shown {
        describe(&mut out, kind, window, &monitors);
    }
    Ok(out)
}

fn describe(out: &mut String, kind: WindowKind, w: &WindowInfo, monitors: &[Monitor]) {
    let p = &w.placement;
    let monitor = monitor_at(monitors, p.frame().center())
        .map_or("off screen".to_string(), |i| format!("monitor {}", i + 1));
    let i = p.insets;
    let _ = writeln!(
        out,
        "  {}  [{}]  pid {}  hwnd {:#x}\n\
         \x20     title   {:?}\n\
         \x20     class   {:?}\n\
         \x20     state   {}, {monitor}\n\
         \x20     frame   {}\n\
         \x20     window  {}  borders l{} t{} r{} b{}\n\
         \x20     normal  {}\n\
         \x20     style   {:#010x}  ex {:#010x}\n\
         \x20     path    {}",
        w.exe_name(),
        kind.label(),
        w.pid,
        w.hwnd.0 as usize,
        w.title,
        w.class,
        p.state.label(),
        p.frame(),
        p.window,
        i.left,
        i.top,
        i.right,
        i.bottom,
        p.normal,
        w.style,
        w.ex_style,
        w.exe_path.as_deref().unwrap_or("access denied"),
    );
}

/// Moves an app's main window, then checks where it really ended up.
pub fn place(exe_name: &str, target: &Target) -> Result<String, String> {
    let monitors = monitor::enumerate();
    let windows = main_windows(&monitors)?;
    let window = find(&windows, exe_name)?;
    let job = Job {
        name: exe_name.to_string(),
        hwnd: window.hwnd,
        target: *target,
    };
    report(settle(&[job], &monitors))
}

/// Saves where an app's main window is now. This is the only command that
/// changes a saved position.
pub fn pin(exe_name: &str) -> Result<String, String> {
    let path = config::default_path().ok_or("%APPDATA% is not set")?;
    let mut config = config::load(&path)?;
    let monitors = monitor::enumerate();
    let windows = main_windows(&monitors)?;
    let window = find(&windows, exe_name)?;
    let target = capture(&window.placement, &monitors)
        .ok_or_else(|| format!("{exe_name} is not on any monitor, so it was not pinned"))?;

    let result = config
        .profile_or_new(&monitors)
        .pin(&window.subject(), &target, local_datetime());
    config::save(&path, &config)?;

    let verb = match result {
        Pinned::Added => "pinned",
        Pinned::Updated => "pinned again",
    };
    let line = format!(
        "{} {verb} at {}, {}",
        window.exe_name(),
        target.frame,
        target.state.label()
    );
    logger::info!("{line}");
    Ok(format!("{line}\nsaved to {}\n", path.display()))
}

/// Moves every pinned window back. Never writes the config.
pub fn restore() -> Result<String, String> {
    let path = config::default_path().ok_or("%APPDATA% is not set")?;
    let config = config::load(&path)?;
    logger::set_level(config.settings.log_level);
    let monitors = monitor::enumerate();
    let Some(profile) = config.profile(&monitors) else {
        logger::info!("no pins for the current {} monitors", monitors.len());
        return Ok("nothing is pinned for the current monitors, so nothing moved\n".into());
    };

    let windows = main_windows(&monitors)?;
    let subjects: Vec<_> = windows.iter().map(WindowInfo::subject).collect();
    let jobs: Vec<Job> = assign(&profile.pins, &subjects)
        .into_iter()
        .map(|(p, w)| Job {
            name: profile.pins[p].exe_name.clone(),
            hwnd: windows[w].hwnd,
            target: profile.pins[p].target(),
        })
        .collect();
    logger::debug!("{} pins, {} open windows", profile.pins.len(), jobs.len());
    if jobs.is_empty() {
        return Ok("no pinned app has a window open\n".into());
    }
    report(settle(&jobs, &monitors))
}

/// Main windows, the largest first. An app's popouts are usually smaller.
fn main_windows(monitors: &[Monitor]) -> Result<Vec<WindowInfo>, String> {
    let mut windows = enumerate(monitors).map_err(|e| format!("could not list windows: {e}"))?;
    windows.retain(|w| classify(&w.traits) == WindowKind::Main);
    windows.sort_by_key(|w| std::cmp::Reverse(w.placement.normal.area()));
    Ok(windows)
}

fn find<'a>(windows: &'a [WindowInfo], exe_name: &str) -> Result<&'a WindowInfo, String> {
    windows
        .iter()
        .find(|w| w.exe_name().eq_ignore_ascii_case(exe_name))
        .ok_or_else(|| format!("{exe_name} has no main window open"))
}

struct Job {
    name: String,
    hwnd: HWND,
    target: Target,
}

/// Moves all windows at once and checks them until each is in place or has used
/// up its attempts. One message per job, `Err` for those that failed.
fn settle(jobs: &[Job], monitors: &[Monitor]) -> Vec<Result<String, String>> {
    const ATTEMPTS: u32 = 3;
    const PAUSE: Duration = Duration::from_millis(500);

    let mut results: Vec<Option<Result<String, String>>> = jobs.iter().map(|_| None).collect();
    for attempt in 0..=ATTEMPTS {
        let mut moved = false;
        for (job, result) in jobs.iter().zip(&mut results) {
            if result.is_none() {
                *result = step(job, monitors, attempt, attempt == ATTEMPTS);
                moved |= result.is_none();
            }
        }
        if !moved {
            break;
        }
        sleep(PAUSE);
    }
    results.into_iter().flatten().collect()
}

/// One check of one window. `None` means it was moved and needs another look.
fn step(job: &Job, monitors: &[Monitor], moves: u32, last: bool) -> Option<Result<String, String>> {
    let Job { name, hwnd, target } = job;
    let placement = match inspect(*hwnd, monitors) {
        Ok(window) => window.placement,
        Err(e) => return Some(Err(format!("{name}: {e}"))),
    };
    let (frame, state) = (placement.frame(), placement.state.label());
    let step = plan(&placement, target, monitors);
    match step {
        Plan::AlreadyThere => {
            logger::info!("{name} in place at {frame} ({state}), {moves} moves");
            Some(Ok(format!(
                "{name} is in place after {moves} moves: frame {frame}, {state}"
            )))
        }
        Plan::OffScreen => {
            logger::warning!("{name}: {} is on no monitor, not moved", target.frame);
            Some(Err(format!(
                "{} is not on any connected monitor, so {name} was not moved",
                target.frame
            )))
        }
        Plan::Move { .. } | Plan::Minimize { .. } if last => {
            logger::warning!("{name} did not reach {}, it is at {frame}", target.frame);
            Some(Err(format!(
                "{name} did not stay at {} after {moves} moves, it is at {frame}, {state}",
                target.frame
            )))
        }
        Plan::Move { .. } | Plan::Minimize { .. } => match execute(*hwnd, &step) {
            Ok(()) => None,
            Err(e) => {
                logger::warning!("could not move {name}: {e}");
                Some(Err(format!("could not move {name}: {e}")))
            }
        },
    }
}

fn report(results: Vec<Result<String, String>>) -> Result<String, String> {
    let failed = results.iter().any(Result::is_err);
    let lines: Vec<String> = results
        .into_iter()
        .map(|result| result.unwrap_or_else(|message| message))
        .collect();
    if failed {
        Err(lines.join("\n"))
    } else {
        Ok(lines.join("\n") + "\n")
    }
}

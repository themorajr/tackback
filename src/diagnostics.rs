//! The command line tools: listing windows and moving one by hand.

use std::fmt::Write;
use std::thread::sleep;
use std::time::Duration;

use crate::logger;
use crate::matcher::{WindowKind, classify};
use crate::restore::{Plan, Target, plan};
use crate::topology::{Monitor, monitor_at};
use crate::win32::window::{WindowInfo, enumerate, execute, inspect};
use crate::win32::{local_timestamp, monitor};

/// A report of the monitors and windows, for finding an app's class and title.
pub fn list_windows(all: bool) -> Result<String, String> {
    let monitors = monitor::enumerate();
    let windows = enumerate(&monitors).map_err(|e| format!("could not list windows: {e}"))?;

    let mut out = format!("tackback window list, {}\n\nMONITORS\n", local_timestamp());
    for (index, m) in monitors.iter().enumerate() {
        let primary = if m.primary { "  primary" } else { "" };
        let _ = writeln!(
            out,
            "  {}  {}  bounds {}  work {}  dpi {} ({}%){primary}",
            index + 1,
            m.name,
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
    const ATTEMPTS: u32 = 3;
    const SETTLE: Duration = Duration::from_millis(500);

    let monitors = monitor::enumerate();
    let hwnd = enumerate(&monitors)
        .map_err(|e| format!("could not list windows: {e}"))?
        .into_iter()
        .filter(|w| w.exe_name().eq_ignore_ascii_case(exe_name))
        .filter(|w| classify(&w.traits) == WindowKind::Main)
        .max_by_key(|w| w.placement.normal.area())
        .map(|w| w.hwnd)
        .ok_or_else(|| format!("{exe_name} has no main window open"))?;

    for attempt in 0..=ATTEMPTS {
        let window = inspect(hwnd, &monitors).map_err(|e| format!("{exe_name}: {e}"))?;
        let placement = &window.placement;
        let step = plan(placement, target, &monitors);
        match step {
            Plan::AlreadyThere => {
                let frame = placement.frame();
                let state = placement.state.label();
                logger::info!("{exe_name} in place at {frame} ({state}), {attempt} moves");
                return Ok(format!(
                    "{exe_name} is in place after {attempt} moves: frame {frame}, {state}\n"
                ));
            }
            Plan::OffScreen => {
                logger::warning!("{exe_name}: {} is on no monitor, not moved", target.frame);
                return Err(format!(
                    "{} is not on any connected monitor, so {exe_name} was not moved",
                    target.frame
                ));
            }
            Plan::Move { .. } | Plan::Minimize { .. } if attempt < ATTEMPTS => {
                if let Err(e) = execute(hwnd, &step) {
                    logger::warning!("could not move {exe_name}: {e}");
                    return Err(format!("could not move {exe_name}: {e}"));
                }
                sleep(SETTLE);
            }
            Plan::Move { .. } | Plan::Minimize { .. } => {}
        }
    }

    let now = inspect(hwnd, &monitors).map_err(|e| format!("{exe_name}: {e}"))?;
    let frame = now.placement.frame();
    logger::warning!(
        "{exe_name} did not reach {}, it is at {frame}",
        target.frame
    );
    Err(format!(
        "{exe_name} did not stay at {} after {ATTEMPTS} moves, it is at {frame}, {}",
        target.frame,
        now.placement.state.label()
    ))
}

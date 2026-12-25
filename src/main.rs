//! tackback tacks app windows to fixed coordinates.
//!
//! Core rule: a position is saved only when the user explicitly pins a window.
//! Moving, resizing, closing, sleeping or unlocking never changes a saved one.

// No console window pops up. Tests keep one to print their results.
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod app;
mod cli;
mod config;
mod diagnostics;
mod engine;
mod geometry;
mod hotkey;
mod logger;
mod matcher;
mod pinning;
mod restore;
mod scheduler;
mod settings;
mod text;
mod topology;
mod tray;
mod win32;

use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use cli::Command;

fn main() -> ExitCode {
    let dpi = win32::enable_per_monitor_dpi();
    let has_console = win32::console::attach();

    let args = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned());
    let args = match cli::parse(args) {
        Ok(args) => args,
        Err(message) => {
            let _ = writeln!(io::stderr(), "tackback: {message}\n\n{}", cli::USAGE);
            return ExitCode::from(2);
        }
    };

    // A listing goes to --log-file as it is. Other commands log there.
    let listing = matches!(args.command, Command::ListWindows { .. });
    if !listing {
        start_log(args.log_file.clone());
    }
    if let Err(e) = dpi {
        logger::error!("could not enable per-monitor DPI awareness: {e}");
    }

    let result = match &args.command {
        Command::Help => Ok(format!("{}\n", cli::USAGE)),
        Command::ListWindows { all } => diagnostics::list_windows(*all),
        Command::Place { exe_name, target } => diagnostics::place(exe_name, target),
        Command::Pin { exe_name } => diagnostics::pin(exe_name),
        Command::Restore => diagnostics::restore(),
        Command::Run => app::run().map(|()| String::new()),
        Command::Quit if win32::events::quit_running() => Ok("tackback is stopping\n".into()),
        Command::Quit => Err("tackback is not running".into()),
    };

    let written = result.and_then(|text| match args.log_file {
        Some(path) if listing => {
            fs::write(&path, text).map_err(|e| format!("could not write {}: {e}", path.display()))
        }
        _ if has_console => {
            let _ = io::stdout().write_all(text.as_bytes());
            Ok(())
        }
        _ => Ok(()),
    });
    match written {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            logger::error!("{message}");
            let _ = writeln!(io::stderr(), "tackback: {message}");
            ExitCode::FAILURE
        }
    }
}

/// Running without a log is better than not running, so failure is reported
/// but not fatal.
fn start_log(path: Option<PathBuf>) {
    let Some(path) = path.or_else(logger::default_path) else {
        return;
    };
    if let Err(e) = logger::init(&path) {
        let _ = writeln!(io::stderr(), "tackback: no log at {}: {e}", path.display());
    }
}

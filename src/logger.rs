//! A small log file. Window titles are never logged, they can contain the
//! names of private chats.

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Past this size the log is renamed to `*.old` at the next start.
const MAX_BYTES: u64 = 512 * 1024;

static LOG: Mutex<Option<File>> = Mutex::new(None);

#[derive(Clone, Copy)]
pub enum Level {
    Error,
    Warn,
    Info,
}

impl Level {
    const fn label(self) -> &'static str {
        match self {
            Self::Error => "ERROR",
            Self::Warn => "WARN ",
            Self::Info => "INFO ",
        }
    }
}

/// `%APPDATA%\tackback\tackback.log`
pub fn default_path() -> Option<PathBuf> {
    let app_data = std::env::var_os("APPDATA")?;
    Some(Path::new(&app_data).join("tackback").join("tackback.log"))
}

pub fn init(path: &Path) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    if fs::metadata(path).is_ok_and(|file| file.len() > MAX_BYTES) {
        fs::rename(path, path.with_extension("log.old"))?;
    }
    let file = OpenOptions::new().create(true).append(true).open(path)?;
    if let Ok(mut log) = LOG.lock() {
        *log = Some(file);
    }
    Ok(())
}

/// Does nothing before `init`. A failed write is dropped: there is nowhere
/// left to report it, and logging must not stop the app.
pub fn write(level: Level, message: fmt::Arguments<'_>) {
    let Ok(mut log) = LOG.lock() else { return };
    if let Some(file) = log.as_mut() {
        let time = crate::win32::local_timestamp();
        let _ = writeln!(file, "{time} {} {message}", level.label());
    }
}

macro_rules! error {
    ($($arg:tt)*) => { $crate::logger::write($crate::logger::Level::Error, format_args!($($arg)*)) };
}
macro_rules! warning {
    ($($arg:tt)*) => { $crate::logger::write($crate::logger::Level::Warn, format_args!($($arg)*)) };
}
macro_rules! info {
    ($($arg:tt)*) => { $crate::logger::write($crate::logger::Level::Info, format_args!($($arg)*)) };
}
pub(crate) use {error, info, warning};

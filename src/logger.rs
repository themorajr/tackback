//! A small log file. Window titles are never logged, they can contain the
//! names of private chats.

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};

/// Past this size the log is renamed to `*.old` at the next start.
const MAX_BYTES: u64 = 512 * 1024;

static LOG: Mutex<Option<File>> = Mutex::new(None);
static MAX_LEVEL: AtomicU8 = AtomicU8::new(Level::Info as u8);

/// From most to least important.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Error,
    Warn,
    Info,
    Debug,
}

impl Level {
    const fn label(self) -> &'static str {
        match self {
            Self::Error => "ERROR",
            Self::Warn => "WARN ",
            Self::Info => "INFO ",
            Self::Debug => "DEBUG",
        }
    }
}

/// `%APPDATA%\tackback\logs\tackback.log`. In a folder of its own, so writing to
/// it does not look like a change to the config next to it.
pub fn default_path() -> Option<PathBuf> {
    let app_data = std::env::var_os("APPDATA")?;
    let folder = Path::new(&app_data).join("tackback").join("logs");
    Some(folder.join("tackback.log"))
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

pub fn set_level(level: Level) {
    MAX_LEVEL.store(level as u8, Ordering::Relaxed);
}

/// Does nothing before `init`. A failed write is dropped: there is nowhere
/// left to report it, and logging must not stop the app.
pub fn write(level: Level, message: fmt::Arguments<'_>) {
    if level as u8 > MAX_LEVEL.load(Ordering::Relaxed) {
        return;
    }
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
macro_rules! debug {
    ($($arg:tt)*) => { $crate::logger::write($crate::logger::Level::Debug, format_args!($($arg)*)) };
}
pub(crate) use {debug, error, info, warning};

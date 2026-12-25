//! Saving a window's position. The only code that does so, and it runs only
//! when the user asks: from the hotkey, the tray menu, Settings or `--pin`.

use std::path::Path;

use crate::config::{self, Config, Pinned};
use crate::logger;
use crate::restore::{Target, capture};
use crate::topology::Monitor;
use crate::win32::local_datetime;
use crate::win32::window::WindowInfo;

pub enum PinError {
    OffScreen,
    /// The config could not be read or written. It was left as it was.
    Config(String),
}

pub struct Saved {
    pub config: Config,
    pub result: Pinned,
    pub target: Target,
}

pub fn pin(path: &Path, window: &WindowInfo, monitors: &[Monitor]) -> Result<Saved, PinError> {
    let target = capture(&window.placement, monitors).ok_or(PinError::OffScreen)?;
    // Read the file again, it may have been edited a moment ago.
    let mut config = config::load(path).map_err(PinError::Config)?;
    let result = config
        .profile_or_new(monitors)
        .pin(&window.subject(), &target, local_datetime());
    config::save(path, &config).map_err(PinError::Config)?;
    logger::info!(
        "{} pinned at {}, {}",
        window.exe_name(),
        target.frame,
        target.state.label()
    );
    Ok(Saved {
        config,
        result,
        target,
    })
}

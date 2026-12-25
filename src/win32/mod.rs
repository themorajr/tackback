//! Every Win32 call lives below this module.

pub mod autostart;
pub mod canvas;
pub mod console;
pub mod events;
pub mod folder;
pub mod instance;
pub mod monitor;
pub mod settings_window;
pub mod window;

use toml::value::{Date, Datetime, Time};
use windows::Win32::Foundation::RECT;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};

use crate::geometry::Rect;

impl From<RECT> for Rect {
    fn from(r: RECT) -> Self {
        Self {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        }
    }
}

impl From<Rect> for RECT {
    fn from(r: Rect) -> Self {
        Self {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        }
    }
}

/// Must run before any window exists. Without it Windows reports scaled
/// coordinates and windows land in the wrong place on mixed-DPI setups.
pub fn enable_per_monitor_dpi() -> windows::core::Result<()> {
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) }
}

/// Local time without an offset, for `pinned_at`.
pub fn local_datetime() -> Datetime {
    let t = unsafe { GetLocalTime() };
    Datetime {
        date: Some(Date {
            year: t.wYear,
            month: t.wMonth as u8,
            day: t.wDay as u8,
        }),
        time: Some(Time {
            hour: t.wHour as u8,
            minute: t.wMinute as u8,
            second: Some(t.wSecond as u8),
            nanosecond: None,
        }),
        offset: None,
    }
}

/// Local time as `2026-12-25 08:30:00.123`.
pub fn local_timestamp() -> String {
    let t = unsafe { GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds
    )
}

//! Reads the connected monitors.

use windows::Win32::Foundation::{LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{MONITORINFOF_PRIMARY, USER_DEFAULT_SCREEN_DPI};
use windows::core::BOOL;

use super::window::utf16_until_nul;
use crate::topology::Monitor;

/// All active monitors, ordered left to right, then top to bottom.
pub fn enumerate() -> Vec<Monitor> {
    let mut monitors: Vec<Monitor> = Vec::new();
    let _ = unsafe {
        EnumDisplayMonitors(
            None,
            None,
            Some(collect),
            LPARAM(&raw mut monitors as isize),
        )
    };
    monitors.sort_by_key(|m| (m.bounds.left, m.bounds.top));
    monitors
}

unsafe extern "system" fn collect(handle: HMONITOR, _: HDC, _: *mut RECT, param: LPARAM) -> BOOL {
    // SAFETY: `param` is the Vec that `enumerate` keeps alive for this call.
    let monitors = unsafe { &mut *(param.0 as *mut Vec<Monitor>) };
    monitors.extend(read(handle));
    true.into()
}

fn read(handle: HMONITOR) -> Option<Monitor> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: MONITORINFOEXW starts with MONITORINFO and cbSize says which it is.
    let ok = unsafe { GetMonitorInfoW(handle, (&raw mut info).cast::<MONITORINFO>()) };
    if !ok.as_bool() {
        return None;
    }

    let (mut dpi, mut dpi_y) = (0, 0);
    if unsafe { GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y) }.is_err() {
        dpi = USER_DEFAULT_SCREEN_DPI;
    }

    Some(Monitor {
        name: utf16_until_nul(&info.szDevice),
        bounds: info.monitorInfo.rcMonitor.into(),
        work: info.monitorInfo.rcWork.into(),
        dpi,
        primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
    })
}

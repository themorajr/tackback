//! Starts tackback with Windows through the user's own `Run` key, so it needs
//! no administrator rights.

use std::ffi::c_void;

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW,
    RegSetKeyValueW,
};
use windows::core::{HSTRING, PCWSTR, w};

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
/// Where Task Manager and Windows Settings note that the user turned an entry
/// off, without removing it from `Run`.
const APPROVED: PCWSTR =
    w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");
const NAME: PCWSTR = w!("tackback");

/// True when Windows will really start this copy of tackback.
pub fn is_enabled() -> bool {
    command().is_some_and(|command| {
        saved_command().is_some_and(|saved| saved.eq_ignore_ascii_case(&command))
    }) && !is_blocked()
}

pub fn set_enabled(enabled: bool) -> windows::core::Result<()> {
    if enabled {
        let command = HSTRING::from(command().unwrap_or_default());
        let bytes = (command.len() + 1) * 2;
        let data = command.as_ptr().cast::<c_void>();
        // SAFETY: an HSTRING ends with a nul, which `bytes` includes.
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN,
                NAME,
                REG_SZ.0,
                Some(data),
                bytes as u32,
            )
        }
        .ok()?;
        delete(APPROVED)
    } else {
        delete(RUN)
    }
}

fn command() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    Some(format!("\"{}\"", exe.display()))
}

fn delete(key: PCWSTR) -> windows::core::Result<()> {
    match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, NAME) } {
        ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
        error => error.ok(),
    }
}

fn saved_command() -> Option<String> {
    let mut buffer = [0u16; 1024];
    let mut bytes = size_of_val(&buffer) as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            NAME,
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    (result == ERROR_SUCCESS).then(|| super::window::utf16_until_nul(&buffer))
}

fn is_blocked() -> bool {
    let mut data = [0u8; 32];
    let mut bytes = data.len() as u32;
    let result: WIN32_ERROR = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            APPROVED,
            NAME,
            RRF_RT_REG_BINARY,
            None,
            Some(data.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    // An odd first byte means turned off.
    result == ERROR_SUCCESS && data[0] & 1 == 1
}

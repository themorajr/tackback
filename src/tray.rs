//! The tray icon, its menu and its balloon messages.

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetSystemMetricsForDpi;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_NONE, NIIF_WARNING, NIM_ADD,
    NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NOTIFY_ICON_DATA_FLAGS, NOTIFYICON_VERSION_4,
    NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyIcon, DestroyMenu, HICON, IMAGE_ICON, LR_DEFAULTCOLOR,
    LoadImageW, MF_CHECKED, MF_GRAYED, MF_SEPARATOR, MF_STRING, PostMessageW, SM_CXSMICON,
    SetForegroundWindow, TPM_BOTTOMALIGN, TPM_RIGHTBUTTON, TrackPopupMenuEx, WM_NULL,
};
use windows::core::{HSTRING, PCWSTR};

use crate::logger;
use crate::text;
use crate::win32::events::TRAY_MESSAGE;

/// Resource ids, set in build.rs.
const ICON_ACTIVE: u16 = 1;
const ICON_PAUSED: u16 = 2;

const ICON_ID: u32 = 1;

pub struct Tray {
    hwnd: HWND,
    icon: HICON,
}

impl Tray {
    /// `hwnd` receives the clicks and menu choices.
    pub const fn new(hwnd: HWND) -> Self {
        Self {
            hwnd,
            icon: HICON(std::ptr::null_mut()),
        }
    }

    /// Adds the icon. Also used after Explorer restarts, when the old one is
    /// gone. Returns false when the taskbar is not ready yet.
    pub fn add(&mut self, paused: bool, dpi: u32) -> bool {
        self.load_icon(paused, dpi);
        let mut data = self.data(NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP);
        data.uCallbackMessage = TRAY_MESSAGE;
        set_text(&mut data.szTip, tip(paused));
        // Clears an icon left by a failed attempt. Usually there is none.
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &data) };
        if !unsafe { Shell_NotifyIconW(NIM_ADD, &data) }.as_bool() {
            return false;
        }
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        let _ = unsafe { Shell_NotifyIconW(NIM_SETVERSION, &data) };
        true
    }

    /// Shows the paused or active icon at the size the taskbar needs now.
    pub fn update(&mut self, paused: bool, dpi: u32) {
        let old = self.icon;
        self.icon = HICON::default();
        self.load_icon(paused, dpi);
        let mut data = self.data(NIF_ICON | NIF_TIP | NIF_SHOWTIP);
        set_text(&mut data.szTip, tip(paused));
        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
        destroy_icon(old);
    }

    pub fn say(&self, message: &str) {
        self.balloon(message, false);
    }

    pub fn warn(&self, message: &str) {
        self.balloon(message, true);
    }

    fn balloon(&self, message: &str, warning: bool) {
        let mut data = self.data(NIF_INFO | NIF_SHOWTIP);
        set_text(&mut data.szInfoTitle, text::APP);
        set_text(&mut data.szInfo, message);
        data.dwInfoFlags = if warning { NIIF_WARNING } else { NIIF_NONE };
        if !unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) }.as_bool() {
            logger::debug!("a balloon could not be shown");
        }
    }

    fn load_icon(&mut self, paused: bool, dpi: u32) {
        destroy_icon(self.icon);
        self.icon = load_icon(paused, unsafe { GetSystemMetricsForDpi(SM_CXSMICON, dpi) });
    }

    fn data(&self, flags: NOTIFY_ICON_DATA_FLAGS) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: ICON_ID,
            uFlags: flags,
            hIcon: self.icon,
            ..Default::default()
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        let data = self.data(NOTIFY_ICON_DATA_FLAGS(0));
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &data) };
        destroy_icon(self.icon);
    }
}

/// Loads the app icon in one size. A failure is logged and gives no icon.
pub fn load_icon(paused: bool, size: i32) -> HICON {
    let id = if paused { ICON_PAUSED } else { ICON_ACTIVE };
    let icon = unsafe { GetModuleHandleW(None) }.and_then(|module| unsafe {
        LoadImageW(
            Some(HINSTANCE(module.0)),
            PCWSTR(id as usize as *const u16),
            IMAGE_ICON,
            size,
            size,
            LR_DEFAULTCOLOR,
        )
    });
    match icon {
        Ok(handle) => HICON(handle.0),
        Err(e) => {
            logger::error!("could not load the icon: {e}");
            HICON::default()
        }
    }
}

pub fn destroy_icon(icon: HICON) {
    if !icon.is_invalid() {
        let _ = unsafe { DestroyIcon(icon) };
    }
}

const fn tip(paused: bool) -> &'static str {
    if paused {
        text::TIP_PAUSED
    } else {
        text::TIP_ACTIVE
    }
}

/// Copies `text` into a fixed buffer, cut to fit, with a nul at the end.
fn set_text(buffer: &mut [u16], text: &str) {
    let mut length = 0;
    for c in text.chars() {
        if length + c.len_utf16() >= buffer.len() {
            break;
        }
        length += c.encode_utf16(&mut buffer[length..]).len();
    }
    buffer[length] = 0;
}

pub enum Item {
    Command {
        id: u16,
        label: String,
        shortcut: String,
    },
    Toggle {
        id: u16,
        label: &'static str,
        on: bool,
    },
    Disabled(&'static str),
    Separator,
}

/// Shows the menu at a screen position until the user picks or leaves. The
/// choice arrives as `WM_COMMAND` on `hwnd`.
pub fn show_menu(hwnd: HWND, items: &[Item], (x, y): (i32, i32)) -> windows::core::Result<()> {
    let menu = unsafe { CreatePopupMenu() }?;
    for item in items {
        let (flags, id, label) = match item {
            Item::Command {
                id,
                label,
                shortcut,
            } if shortcut.is_empty() => (MF_STRING, *id, label.clone()),
            Item::Command {
                id,
                label,
                shortcut,
            } => (MF_STRING, *id, format!("{label}\t{shortcut}")),
            Item::Toggle {
                id,
                label,
                on: true,
            } => (MF_STRING | MF_CHECKED, *id, (*label).to_string()),
            Item::Toggle {
                id,
                label,
                on: false,
            } => (MF_STRING, *id, (*label).to_string()),
            Item::Disabled(label) => (MF_STRING | MF_GRAYED, 0, (*label).to_string()),
            Item::Separator => (MF_SEPARATOR, 0, String::new()),
        };
        // In a menu label `&` marks the next letter as its access key.
        let label = HSTRING::from(label.replace('&', "&&"));
        unsafe { AppendMenuW(menu, flags, id as usize, &label) }?;
    }
    unsafe {
        // Without the focus the menu would stay open when clicking elsewhere,
        // and without the extra message it can close at once the next time.
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenuEx(
            menu,
            (TPM_RIGHTBUTTON | TPM_BOTTOMALIGN).0,
            x,
            y,
            hwnd,
            None,
        );
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        DestroyMenu(menu)
    }
}

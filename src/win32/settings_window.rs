//! The window behind Settings: a normal window that draws its own title bar.
//! Like the hidden window, it only queues what happens to it.

use std::cell::Cell;

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{InvalidateRect, ScreenToClient, ValidateRect};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
    VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetCursorPos, HICON, HTCAPTION,
    HTCLIENT, ICON_BIG, ICON_SMALL, IDC_ARROW, IsIconic, IsWindowVisible, LoadCursorW,
    RegisterClassW, SC_KEYMENU, SW_MINIMIZE, SW_RESTORE, SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER,
    SendMessageW, SetForegroundWindow, SetWindowPos, ShowWindow, WA_INACTIVE, WHEEL_DELTA,
    WINDOW_EX_STYLE, WM_ACTIVATE, WM_CLOSE, WM_DPICHANGED, WM_ERASEBKGND, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCACTIVATE, WM_NCCALCSIZE,
    WM_NCHITTEST, WM_PAINT, WM_SETICON, WM_SETTINGCHANGE, WM_SYSCHAR, WM_SYSCOMMAND, WM_SYSKEYDOWN,
    WNDCLASSW, WS_CAPTION, WS_MINIMIZEBOX, WS_SYSMENU,
};
use windows::core::{PCWSTR, w};

use super::events::{Event, push};
use super::monitor;
use crate::geometry::Rect;
use crate::hotkey::{ALT, CTRL, SHIFT, WIN};
use crate::settings::ui::Input;
use crate::settings::{HEIGHT, MIN_HEIGHT, TITLE_BAR, TITLE_BUTTONS, WIDTH};
use crate::topology::monitor_at;
use crate::tray;

const CLASS: PCWSTR = w!("tackback.settings");
/// Space to keep around the window on a low screen.
const MARGIN: i32 = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WindowEvent {
    Paint,
    /// Moved to a monitor with another scale.
    Rescaled,
    ThemeChanged,
    Close,
    Input(Input),
}

thread_local! {
    /// While the user types a new shortcut, Alt must not open the system menu
    /// and Alt+F4 must not close the window.
    static RECORDING: Cell<bool> = const { Cell::new(false) };
}

pub struct SettingsWindow {
    hwnd: HWND,
    icons: [HICON; 2],
}

impl SettingsWindow {
    /// Creates it hidden, in the middle of the monitor the mouse is on.
    pub fn create() -> windows::core::Result<Self> {
        let instance = HINSTANCE(unsafe { GetModuleHandleW(None) }?.0);
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hCursor: unsafe { LoadCursorW(None, IDC_ARROW) }?,
            lpszClassName: CLASS,
            ..Default::default()
        };
        // Fails from the second time on, because the class stays registered.
        unsafe { RegisterClassW(&class) };

        let (area, dpi) = start_area();
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                CLASS,
                w!("Tackback"),
                WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
                area.left,
                area.top,
                area.width(),
                area.height(),
                None,
                None,
                Some(instance),
                None,
            )
        }?;
        RECORDING.set(false);

        // Keeps the system's shadow around a window without a system frame.
        let margins = MARGINS {
            cyTopHeight: 1,
            ..Default::default()
        };
        let _ = unsafe { DwmExtendFrameIntoClientArea(hwnd, &margins) };
        let corners = DWMWCP_ROUND;
        // Windows 10 does not know rounded corners and refuses, which is fine.
        let _ = unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&raw const corners).cast(),
                size_of_val(&corners) as u32,
            )
        };
        let icons = [16, 32].map(|size| tray::load_icon(false, size * dpi as i32 / 96));
        for (kind, icon) in [ICON_SMALL, ICON_BIG].into_iter().zip(icons) {
            unsafe {
                SendMessageW(
                    hwnd,
                    WM_SETICON,
                    Some(WPARAM(kind as usize)),
                    Some(LPARAM(icon.0 as isize)),
                )
            };
        }
        Ok(Self { hwnd, icons })
    }

    pub const fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn dpi(&self) -> u32 {
        unsafe { GetDpiForWindow(self.hwnd) }.max(96)
    }

    pub fn pixel_size(&self) -> (u32, u32) {
        let mut client = RECT::default();
        let _ = unsafe { GetClientRect(self.hwnd, &mut client) };
        (client.right.max(1) as u32, client.bottom.max(1) as u32)
    }

    pub fn logical_height(&self) -> f32 {
        self.pixel_size().1 as f32 * 96.0 / self.dpi() as f32
    }

    pub fn show(&self) {
        unsafe {
            let minimized = IsIconic(self.hwnd).as_bool();
            let _ = ShowWindow(self.hwnd, if minimized { SW_RESTORE } else { SW_SHOW });
            let _ = SetForegroundWindow(self.hwnd);
        }
    }

    pub fn minimize(&self) {
        let _ = unsafe { ShowWindow(self.hwnd, SW_MINIMIZE) };
    }

    pub fn is_visible(&self) -> bool {
        unsafe { IsWindowVisible(self.hwnd).as_bool() && !IsIconic(self.hwnd).as_bool() }
    }

    pub fn redraw(&self) {
        let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
    }

    pub fn set_recording(&self, recording: bool) {
        RECORDING.set(recording);
    }

    /// The thin system border follows the theme too.
    pub fn set_dark(&self, dark: bool) {
        let value = i32::from(dark);
        let _ = unsafe {
            DwmSetWindowAttribute(
                self.hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&raw const value).cast(),
                size_of_val(&value) as u32,
            )
        };
    }
}

impl Drop for SettingsWindow {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.hwnd) };
        self.icons.into_iter().for_each(tray::destroy_icon);
    }
}

/// Where to open, in physical pixels, and the scale there.
fn start_area() -> (Rect, u32) {
    let mut mouse = POINT::default();
    let _ = unsafe { GetCursorPos(&mut mouse) };
    let monitors = monitor::enumerate();
    let monitor = monitor_at(&monitors, (mouse.x, mouse.y))
        .and_then(|i| monitors.get(i))
        .or_else(|| monitors.first());
    let (work, dpi) = monitor.map_or((Rect::from_xywh(0, 0, 1024, 720), 96), |m| (m.work, m.dpi));
    let scale = |logical: f32| (logical * dpi as f32 / 96.0).round() as i32;
    let height = scale(HEIGHT)
        .min(work.height() - 2 * MARGIN)
        .max(scale(MIN_HEIGHT));
    let size = Rect::from_xywh(0, 0, scale(WIDTH), height);
    (size.centered_in(&work), dpi)
}

/// What the user chose for apps in the Windows settings.
pub fn uses_dark_theme() -> bool {
    let mut light = 1u32;
    let mut bytes = size_of_val(&light) as u32;
    // Fails when it was never set, and light is the default then.
    let _ = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut light).cast()),
            Some(&mut bytes),
        )
    };
    light == 0
}

fn input(input: Input) {
    push(Event::Settings(WindowEvent::Input(input)));
}

/// Splits a packed position. Signed, monitors can lie left of the primary.
const fn position(lparam: LPARAM) -> (i32, i32) {
    (lparam.0 as i16 as i32, (lparam.0 >> 16) as i16 as i32)
}

fn to_logical(hwnd: HWND, (x, y): (i32, i32)) -> (f32, f32) {
    let scale = 96.0 / unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
    (x as f32 * scale, y as f32 * scale)
}

fn modifiers() -> u32 {
    let down = |key: VIRTUAL_KEY| unsafe { GetKeyState(i32::from(key.0)) } < 0;
    let mut held = 0;
    for (flag, on) in [
        (CTRL, down(VK_CONTROL)),
        (ALT, down(VK_MENU)),
        (SHIFT, down(VK_SHIFT)),
        (WIN, down(VK_LWIN) || down(VK_RWIN)),
    ] {
        if on {
            held |= flag;
        }
    }
    held
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let default = || unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
    match message {
        // No system frame: the whole window is ours to draw.
        WM_NCCALCSIZE => {}
        // -1 keeps the old system title bar from being drawn over it.
        WM_NCACTIVATE => return unsafe { DefWindowProcW(hwnd, message, wparam, LPARAM(-1)) },
        WM_NCHITTEST => {
            let (x, y) = position(lparam);
            let mut point = POINT { x, y };
            let _ = unsafe { ScreenToClient(hwnd, &mut point) };
            let (x, y) = to_logical(hwnd, (point.x, point.y));
            // Dragging the title bar is left to Windows.
            let draggable = y < TITLE_BAR && x < TITLE_BUTTONS;
            return LRESULT(if draggable { HTCAPTION } else { HTCLIENT } as isize);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            let _ = unsafe { ValidateRect(Some(hwnd), None) };
            push(Event::Settings(WindowEvent::Paint));
        }
        WM_DPICHANGED => {
            // SAFETY: Windows passes the suggested position for this message.
            let area = Rect::from(unsafe { *(lparam.0 as *const RECT) });
            let _ = unsafe {
                SetWindowPos(
                    hwnd,
                    None,
                    area.left,
                    area.top,
                    area.width(),
                    area.height(),
                    SWP_NOZORDER | SWP_NOACTIVATE,
                )
            };
            push(Event::Settings(WindowEvent::Rescaled));
        }
        WM_SETTINGCHANGE => push(Event::Settings(WindowEvent::ThemeChanged)),
        WM_ACTIVATE => {
            if wparam.0 as u32 & 0xFFFF == WA_INACTIVE {
                input(Input::Blur);
            }
            return default();
        }
        WM_MOUSEMOVE => {
            let mut track = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                ..Default::default()
            };
            let _ = unsafe { TrackMouseEvent(&mut track) };
            let (x, y) = to_logical(hwnd, position(lparam));
            input(Input::MouseMove(x, y));
        }
        WM_MOUSELEAVE => input(Input::MouseLeave),
        WM_LBUTTONDOWN => {
            unsafe { SetCapture(hwnd) };
            let (x, y) = to_logical(hwnd, position(lparam));
            input(Input::MouseMove(x, y));
            input(Input::MouseDown);
        }
        WM_LBUTTONUP => {
            let _ = unsafe { ReleaseCapture() };
            input(Input::MouseUp);
        }
        WM_MOUSEWHEEL => {
            let delta = (wparam.0 >> 16) as i16;
            input(Input::Wheel(f32::from(delta) / WHEEL_DELTA as f32));
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let system = message == WM_SYSKEYDOWN && !RECORDING.get();
            if system {
                return default();
            }
            input(Input::Key {
                key: wparam.0 as u32,
                modifiers: modifiers(),
            });
        }
        // Without this Windows beeps at Alt with a letter.
        WM_SYSCHAR if RECORDING.get() => {}
        // Alt alone would wait for a menu this window does not have.
        WM_SYSCOMMAND if wparam.0 as u32 & 0xFFF0 == SC_KEYMENU && lparam.0 == 0 => {}
        WM_CLOSE => push(Event::Settings(WindowEvent::Close)),
        _ => return default(),
    }
    LRESULT(0)
}

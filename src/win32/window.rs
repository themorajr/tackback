//! Reads top-level windows and moves them.

use std::cell::RefCell;
use std::collections::HashSet;
use std::ffi::c_void;
use std::fmt;

use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DWMWA_NCRENDERING_ENABLED, DWMWINDOWATTRIBUTE,
    DwmGetWindowAttribute,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::HiDpi::GetSystemMetricsForDpi;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GUI_INMOVESIZE, GUITHREADINFO, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetClassNameW,
    GetForegroundWindow, GetGUIThreadInfo, GetWindow, GetWindowLongW, GetWindowPlacement,
    GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsHungAppWindow, IsIconic, IsWindow,
    IsWindowVisible, IsZoomed, SM_CXPADDEDBORDER, SM_CXSIZEFRAME, SW_MAXIMIZE, SW_SHOWMINNOACTIVE,
    SW_SHOWNA, SW_SHOWNOACTIVATE, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOOWNERZORDER,
    SWP_NOZORDER, SetWindowPlacement, SetWindowPos, ShowWindowAsync, USER_DEFAULT_SCREEN_DPI,
    WINDOW_EX_STYLE, WINDOW_STYLE, WINDOWPLACEMENT, WPF_ASYNCWINDOWPLACEMENT,
    WPF_RESTORETOMAXIMIZED, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_MINIMIZEBOX,
    WS_THICKFRAME,
};
use windows::core::{BOOL, Error, HRESULT, Owned, PWSTR};

use crate::geometry::{FrameInsets, Rect, WorkspaceRect};
use crate::matcher::{Subject, WindowKind, WindowTraits, classify};
use crate::restore::{Placement, Plan, ShowState};
use crate::topology::{Monitor, monitor_at};

pub struct WindowInfo {
    pub hwnd: HWND,
    pub pid: u32,
    /// Full path of the executable, `None` when Windows denies access to it.
    pub exe_path: Option<String>,
    pub class: String,
    pub title: String,
    pub style: u32,
    pub ex_style: u32,
    pub traits: WindowTraits,
    pub placement: Placement,
}

impl WindowInfo {
    pub fn kind(&self) -> WindowKind {
        classify(&self.traits, &self.subject())
    }

    pub fn exe_name(&self) -> &str {
        let path = self.exe_path.as_deref().unwrap_or("?");
        path.rsplit('\\').next().unwrap_or(path)
    }

    pub fn subject(&self) -> Subject<'_> {
        Subject {
            exe_name: self.exe_name(),
            class: &self.class,
            title: &self.title,
        }
    }
}

/// Every top-level window, topmost first.
pub fn enumerate(monitors: &[Monitor]) -> windows::core::Result<Vec<WindowInfo>> {
    let mut handles: Vec<HWND> = Vec::new();
    unsafe { EnumWindows(Some(collect), LPARAM(&raw mut handles as isize)) }?;
    // A window may close between the two steps, so unreadable ones are skipped.
    Ok(handles
        .into_iter()
        .filter_map(|hwnd| inspect(hwnd, monitors).ok())
        .collect())
}

unsafe extern "system" fn collect(hwnd: HWND, param: LPARAM) -> BOOL {
    // SAFETY: `param` is the Vec that `enumerate` keeps alive for this call.
    let handles = unsafe { &mut *(param.0 as *mut Vec<HWND>) };
    handles.push(hwnd);
    true.into()
}

pub fn inspect(hwnd: HWND, monitors: &[Monitor]) -> windows::core::Result<WindowInfo> {
    let style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32;
    let ex_style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
    let has = |flag: WINDOW_STYLE| style & flag.0 != 0;
    let has_ex = |flag: WINDOW_EX_STYLE| ex_style & flag.0 != 0;

    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    let title = text(|buffer| unsafe { GetWindowTextW(hwnd, buffer) });

    Ok(WindowInfo {
        hwnd,
        pid,
        exe_path: process_path(pid),
        class: text(|buffer| unsafe { GetClassNameW(hwnd, buffer) }),
        traits: WindowTraits {
            visible: unsafe { IsWindowVisible(hwnd) }.as_bool(),
            cloaked: dwm_attribute::<u32>(hwnd, DWMWA_CLOAKED).is_ok_and(|reason| reason != 0),
            owned: unsafe { GetWindow(hwnd, GW_OWNER) }.is_ok_and(|owner| !owner.0.is_null()),
            app_window: has_ex(WS_EX_APPWINDOW),
            tool_window: has_ex(WS_EX_TOOLWINDOW),
            no_activate: has_ex(WS_EX_NOACTIVATE),
            has_title: !title.is_empty(),
            minimize_box: has(WS_MINIMIZEBOX),
            resizable: has(WS_THICKFRAME),
        },
        title,
        style,
        ex_style,
        placement: placement(hwnd, style, ex_style, monitors)?,
    })
}

fn placement(
    hwnd: HWND,
    style: u32,
    ex_style: u32,
    monitors: &[Monitor],
) -> windows::core::Result<Placement> {
    let mut raw = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    unsafe { GetWindowPlacement(hwnd, &mut raw) }?;
    let mut window = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut window) }?;
    let window = Rect::from(window);

    // rcNormalPosition is in workspace coordinates, except for tool windows.
    let normal = Rect::from(raw.rcNormalPosition);
    let normal_monitor = monitor_at(monitors, normal.center()).map(|i| &monitors[i]);
    let origin = match normal_monitor {
        Some(monitor) if ex_style & WS_EX_TOOLWINDOW.0 == 0 => monitor.workspace_origin(),
        _ => (0, 0),
    };

    let state = if unsafe { IsIconic(hwnd) }.as_bool() {
        ShowState::Minimized
    } else if unsafe { IsZoomed(hwnd) }.as_bool() {
        ShowState::Maximized
    } else {
        ShowState::Normal
    };

    // Only a normal window shows its real borders. For the other states the
    // system metrics give an estimate, and the next check corrects it.
    let measured = (state == ShowState::Normal)
        .then(|| dwm_attribute::<RECT>(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS).ok())
        .flatten()
        .and_then(|frame| FrameInsets::measure(&window, &frame.into()));
    if let Some(insets) = measured {
        let id = hwnd.0 as isize;
        BORDERLESS.with_borrow_mut(|known| {
            if insets == FrameInsets::default() {
                known.insert(id);
            } else {
                known.remove(&id);
            }
        });
    }
    let insets = measured.unwrap_or_else(|| {
        let dpi = normal_monitor.map_or(USER_DEFAULT_SCREEN_DPI, |monitor| monitor.dpi);
        estimate_insets(hwnd, style, dpi)
    });

    Ok(Placement {
        state,
        window,
        insets,
        normal: WorkspaceRect(normal).to_screen(origin),
        restores_maximized: raw.flags.contains(WPF_RESTORETOMAXIMIZED),
    })
}

thread_local! {
    /// Windows seen without an invisible border while they were normal. Apps
    /// that draw their own frame, such as LINE, still carry the resizable
    /// style, so nothing tells them apart once they are minimized.
    static BORDERLESS: RefCell<HashSet<isize>> = RefCell::new(HashSet::new());
}

/// The resize border minus the one visible pixel, on every side but the top.
fn estimate_insets(hwnd: HWND, style: u32, dpi: u32) -> FrameInsets {
    let system_frame =
        dwm_attribute::<BOOL>(hwnd, DWMWA_NCRENDERING_ENABLED).is_ok_and(|on| on.as_bool());
    let borderless = BORDERLESS.with_borrow(|known| known.contains(&(hwnd.0 as isize)));
    if style & WS_THICKFRAME.0 == 0 || !system_frame || borderless {
        return FrameInsets::default();
    }
    let border = unsafe {
        GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
    };
    let side = (border - 1).max(0);
    FrameInsets {
        left: side,
        top: 0,
        right: side,
        bottom: side,
    }
}

#[derive(Debug)]
pub enum MoveError {
    /// The app runs with higher privileges than tackback (UIPI).
    AccessDenied,
    NotResponding,
    Win32(Error),
}

impl From<Error> for MoveError {
    fn from(error: Error) -> Self {
        if error.code() == HRESULT::from(ERROR_ACCESS_DENIED) {
            Self::AccessDenied
        } else {
            Self::Win32(error)
        }
    }
}

impl fmt::Display for MoveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AccessDenied => f.write_str(
                "access denied: the app runs as administrator, so tackback can only move it \
                 when it runs as administrator too",
            ),
            Self::NotResponding => f.write_str("the app is not responding"),
            Self::Win32(error) => write!(f, "{error}"),
        }
    }
}

/// The window the user is working in.
pub fn foreground() -> Option<HWND> {
    let hwnd = unsafe { GetForegroundWindow() };
    (!hwnd.is_invalid()).then_some(hwnd)
}

pub fn exists(id: isize) -> bool {
    unsafe { IsWindow(Some(HWND(id as _))) }.as_bool()
}

pub fn exe_name(hwnd: HWND) -> Option<String> {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    let path = process_path(pid)?;
    path.rsplit('\\').next().map(String::from)
}

/// True while the user is dragging or resizing a window.
pub fn is_dragging() -> bool {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // Thread 0 is the one the user is working in.
    unsafe { GetGUIThreadInfo(0, &mut info) }.is_ok() && info.flags.contains(GUI_INMOVESIZE)
}

/// Carries out a plan. Requests are posted to the app's own thread, so a slow
/// app cannot block tackback. The result has to be checked afterwards.
pub fn execute(hwnd: HWND, plan: &Plan) -> Result<(), MoveError> {
    if matches!(plan, Plan::AlreadyThere | Plan::OffScreen) {
        return Ok(());
    }
    if unsafe { IsHungAppWindow(hwnd) }.as_bool() {
        return Err(MoveError::NotResponding);
    }

    match *plan {
        Plan::AlreadyThere | Plan::OffScreen => {}
        Plan::Move {
            unmaximize,
            window,
            maximize,
        } => {
            if unmaximize {
                // Like SW_RESTORE, but without taking the focus.
                show(hwnd, SW_SHOWNOACTIVATE)?;
            }
            unsafe {
                SetWindowPos(
                    hwnd,
                    None,
                    window.left,
                    window.top,
                    window.width(),
                    window.height(),
                    SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
                )
            }?;
            if maximize {
                show(hwnd, SW_MAXIMIZE)?;
            }
        }
        Plan::SetNormal {
            window,
            workspace_origin,
        } => {
            let placement = WINDOWPLACEMENT {
                length: size_of::<WINDOWPLACEMENT>() as u32,
                flags: WPF_ASYNCWINDOWPLACEMENT,
                // Keeps the window as it is and does not take the focus.
                showCmd: SW_SHOWNA.0 as u32,
                rcNormalPosition: WorkspaceRect::from_screen(window, workspace_origin)
                    .0
                    .into(),
                ..Default::default()
            };
            unsafe { SetWindowPlacement(hwnd, &placement) }?;
        }
        Plan::Minimize {
            window,
            restores_maximized,
            workspace_origin,
        } => {
            let mut flags = WPF_ASYNCWINDOWPLACEMENT;
            if restores_maximized {
                flags |= WPF_RESTORETOMAXIMIZED;
            }
            let placement = WINDOWPLACEMENT {
                length: size_of::<WINDOWPLACEMENT>() as u32,
                flags,
                showCmd: SW_SHOWMINNOACTIVE.0 as u32,
                rcNormalPosition: WorkspaceRect::from_screen(window, workspace_origin)
                    .0
                    .into(),
                ..Default::default()
            };
            unsafe { SetWindowPlacement(hwnd, &placement) }?;
        }
    }
    Ok(())
}

fn show(
    hwnd: HWND,
    command: windows::Win32::UI::WindowsAndMessaging::SHOW_WINDOW_CMD,
) -> Result<(), MoveError> {
    if unsafe { ShowWindowAsync(hwnd, command) }.as_bool() {
        Ok(())
    } else {
        Err(Error::from_thread().into())
    }
}

/// Reads one fixed-size DWM attribute.
fn dwm_attribute<T: Default>(
    hwnd: HWND,
    attribute: DWMWINDOWATTRIBUTE,
) -> windows::core::Result<T> {
    let mut value = T::default();
    unsafe {
        DwmGetWindowAttribute(
            hwnd,
            attribute,
            (&raw mut value).cast::<c_void>(),
            size_of::<T>() as u32,
        )
    }?;
    Ok(value)
}

fn process_path(pid: u32) -> Option<String> {
    // SAFETY: the handle is valid and not owned by anything else.
    let process =
        unsafe { Owned::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?) };
    let mut buffer = vec![0u16; 32_768];
    let mut length = buffer.len() as u32;
    unsafe {
        QueryFullProcessImageNameW(
            *process,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        )
    }
    .ok()?;
    Some(String::from_utf16_lossy(&buffer[..length as usize]))
}

fn text(read: impl FnOnce(&mut [u16]) -> i32) -> String {
    let mut buffer = [0u16; 512];
    let length = read(&mut buffer).max(0) as usize;
    String::from_utf16_lossy(&buffer[..length])
}

pub fn utf16_until_nul(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

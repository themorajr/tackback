//! The hidden window that receives system events, and the queue they wait in.
//!
//! Window procedures only add to the queue. The app takes events out from its
//! main loop, one at a time, so a nested message loop can never run app code
//! while other app code is halfway through.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{
    HPOWERNOTIFY, POWERBROADCAST_SETTING, RegisterPowerSettingNotification,
    UnregisterPowerSettingNotification,
};
use windows::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification, WTSUnRegisterSessionNotification,
};
use windows::Win32::System::SystemServices::GUID_SESSION_DISPLAY_STATUS;
use windows::Win32::System::Threading::INFINITE;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DEVICE_NOTIFY_WINDOW_HANDLE, DefWindowProcW, DestroyWindow, DispatchMessageW,
    EVENT_OBJECT_SHOW, EVENT_OBJECT_UNCLOAKED, FindWindowW, GA_ROOT, GetAncestor, KillTimer, MSG,
    MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, OBJID_WINDOW, PBT_APMRESUMEAUTOMATIC,
    PBT_POWERSETTINGCHANGE, PM_REMOVE, PeekMessageW, PostMessageW, QS_ALLINPUT, RegisterClassW,
    SetTimer, TranslateMessage, WINDOW_EX_STYLE, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
    WM_CLOSE, WM_DISPLAYCHANGE, WM_POWERBROADCAST, WM_TIMER, WM_WTSSESSION_CHANGE, WNDCLASSW,
    WS_OVERLAPPED, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
};
use windows::core::{PCWSTR, w};

use crate::logger;
use crate::scheduler::Trigger;

const CLASS: PCWSTR = w!("tackback.events");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    System(Trigger),
    /// A top-level window became visible.
    Shown(isize),
    /// A window came back from being hidden by the system. This also happens
    /// when the user switches virtual desktops.
    Uncloaked(isize),
    Timer(usize),
    /// Something changed in the config folder.
    FolderChanged,
    Quit,
}

thread_local! {
    static QUEUE: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
}

pub fn push(event: Event) {
    QUEUE.with_borrow_mut(|queue| queue.push_back(event));
}

fn pop() -> Option<Event> {
    QUEUE.with_borrow_mut(VecDeque::pop_front)
}

/// The hidden window with everything registered on it.
pub struct EventWindow {
    hwnd: HWND,
    display_status: Option<HPOWERNOTIFY>,
    hooks: Vec<HWINEVENTHOOK>,
}

impl EventWindow {
    /// A real top-level window that is never shown. A message-only window would
    /// not receive broadcasts such as `WM_DISPLAYCHANGE`.
    pub fn create() -> windows::core::Result<Self> {
        let instance = unsafe { GetModuleHandleW(None) }?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        unsafe { RegisterClassW(&class) };
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                CLASS,
                w!("tackback"),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance.into()),
                None,
            )
        }?;

        // Each of these only adds a trigger, so losing one is not fatal.
        if let Err(e) = unsafe { WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) } {
            logger::error!("no lock and unlock events: {e}");
        }
        let display_status = unsafe {
            RegisterPowerSettingNotification(
                HANDLE(hwnd.0),
                &GUID_SESSION_DISPLAY_STATUS,
                DEVICE_NOTIFY_WINDOW_HANDLE,
            )
        }
        .inspect_err(|e| logger::error!("no display on and off events: {e}"))
        .ok();
        // Two hooks, because the range between these events holds the very
        // frequent EVENT_OBJECT_LOCATIONCHANGE.
        let hooks: Vec<_> = [EVENT_OBJECT_SHOW, EVENT_OBJECT_UNCLOAKED]
            .into_iter()
            .map(|event| unsafe {
                SetWinEventHook(
                    event,
                    event,
                    None,
                    Some(window_event),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                )
            })
            .filter(|hook| !hook.is_invalid())
            .collect();
        if hooks.len() < 2 {
            logger::error!("no events for newly opened windows");
        }

        Ok(Self {
            hwnd,
            display_status,
            hooks,
        })
    }

    /// Starts a one-shot timer, or starts it over if it is already running.
    pub fn set_timer(&self, id: usize, milliseconds: u32) {
        if unsafe { SetTimer(Some(self.hwnd), id, milliseconds, None) } == 0 {
            logger::error!("could not start timer {id}");
        }
    }

    pub fn stop_timer(&self, id: usize) {
        // Fails when the timer is not running, which is fine.
        let _ = unsafe { KillTimer(Some(self.hwnd), id) };
    }
}

impl Drop for EventWindow {
    fn drop(&mut self) {
        for hook in &self.hooks {
            let _ = unsafe { UnhookWinEvent(*hook) };
        }
        if let Some(handle) = self.display_status {
            let _ = unsafe { UnregisterPowerSettingNotification(handle) };
        }
        let _ = unsafe { WTSUnRegisterSessionNotification(self.hwnd) };
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_DISPLAYCHANGE => push(Event::System(Trigger::DisplayChanged)),
        WM_WTSSESSION_CHANGE => match wparam.0 as u32 {
            WTS_SESSION_LOCK => push(Event::System(Trigger::Locked)),
            WTS_SESSION_UNLOCK => push(Event::System(Trigger::Unlocked)),
            _ => {}
        },
        WM_POWERBROADCAST => {
            match wparam.0 as u32 {
                PBT_APMRESUMEAUTOMATIC => push(Event::System(Trigger::Resumed)),
                PBT_POWERSETTINGCHANGE if lparam.0 != 0 => {
                    // SAFETY: Windows passes a valid setting for this message.
                    let setting = unsafe { &*(lparam.0 as *const POWERBROADCAST_SETTING) };
                    if setting.PowerSetting == GUID_SESSION_DISPLAY_STATUS {
                        // 0 off, 1 on, 2 dimmed. The low byte tells them apart.
                        push(Event::System(match setting.Data[0] {
                            0 => Trigger::DisplayOff,
                            _ => Trigger::DisplayOn,
                        }));
                    }
                }
                _ => {}
            }
            return LRESULT(1);
        }
        WM_TIMER => push(Event::Timer(wparam.0)),
        // Not passed on: the app closes the window itself while it shuts down.
        WM_CLOSE => push(Event::Quit),
        _ => return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
    LRESULT(0)
}

unsafe extern "system" fn window_event(
    _: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    let is_window = object == OBJID_WINDOW.0 && child == 0 && !hwnd.is_invalid();
    if is_window && unsafe { GetAncestor(hwnd, GA_ROOT) } == hwnd {
        let id = hwnd.0 as isize;
        push(match event {
            EVENT_OBJECT_SHOW => Event::Shown(id),
            _ => Event::Uncloaked(id),
        });
    }
}

/// Waits for events without polling and hands them to `handle` until it returns
/// false. `folder` is signalled when the config folder changes.
pub fn run_loop(
    folder: Option<&super::folder::FolderWatch>,
    mut handle: impl FnMut(Event) -> bool,
) {
    let handles: Vec<HANDLE> = folder.iter().map(|watch| watch.handle()).collect();
    let watching = Cell::new(!handles.is_empty());
    loop {
        while let Some(event) = pop() {
            if !handle(event) {
                return;
            }
        }
        let active = if watching.get() { &handles[..] } else { &[] };
        let woken = unsafe {
            MsgWaitForMultipleObjectsEx(Some(active), INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
        };
        if !active.is_empty() && woken.0 == 0 {
            push(Event::FolderChanged);
            // If the watch cannot continue it would stay signalled forever.
            watching.set(folder.is_some_and(|watch| watch.rearm()));
        }
        let mut message = MSG::default();
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
}

/// Asks a running tackback to quit. Returns false when there is none.
pub fn quit_running() -> bool {
    unsafe { FindWindowW(CLASS, None) }
        .and_then(|hwnd| unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) })
        .is_ok()
}

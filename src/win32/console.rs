//! Console output for a program built without a console window.

use windows::Win32::System::Console::{
    ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE,
};

/// Makes stdout usable when started from a terminal. Returns false when there
/// is nowhere to print, for example after a double click in Explorer.
pub fn attach() -> bool {
    // A redirected stdout (`> file` or a pipe) is already set, and attaching
    // to the console would only get in its way.
    let redirected = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) }
        .is_ok_and(|handle| !handle.is_invalid() && !handle.0.is_null());
    redirected || unsafe { AttachConsole(ATTACH_PARENT_PROCESS) }.is_ok()
}

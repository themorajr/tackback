//! Notices changes in one folder without polling.

use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::{
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FindCloseChangeNotification,
    FindFirstChangeNotificationW, FindNextChangeNotification,
};
use windows::core::PCWSTR;

pub struct FolderWatch(HANDLE);

impl FolderWatch {
    /// Watches the files directly in `folder`, not those in its subfolders.
    pub fn new(folder: &Path) -> windows::core::Result<Self> {
        let path: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
        let filter = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE;
        // SAFETY: `path` ends with a nul and outlives the call.
        unsafe { FindFirstChangeNotificationW(PCWSTR(path.as_ptr()), false, filter) }.map(Self)
    }

    /// Signalled when something changed. Call `rearm` before waiting again.
    pub const fn handle(&self) -> HANDLE {
        self.0
    }

    pub fn rearm(&self) -> bool {
        unsafe { FindNextChangeNotification(self.0) }.is_ok()
    }
}

impl Drop for FolderWatch {
    fn drop(&mut self) {
        let _ = unsafe { FindCloseChangeNotification(self.0) };
    }
}

//! Lets only one tackback run per signed-in session.

use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
use windows::Win32::System::Threading::CreateMutexW;
use windows::core::{Owned, w};

/// Holds the claim until it is dropped.
pub struct SingleInstance(#[allow(dead_code)] Owned<HANDLE>);

impl SingleInstance {
    /// `None` when another tackback is already running.
    pub fn claim() -> windows::core::Result<Option<Self>> {
        let mutex = unsafe { CreateMutexW(None, false, w!("Local\\tackback-single-instance")) }?;
        let exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        // SAFETY: the handle is new and nothing else closes it.
        let mutex = unsafe { Owned::new(mutex) };
        Ok((!exists).then_some(Self(mutex)))
    }
}

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, LPARAM, WPARAM,
};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW};

use crate::app::WM_APP_OPEN_EDITOR;

pub struct SingleInstanceGuard(HANDLE);

impl SingleInstanceGuard {
    /// Returns `Some(guard)` if this is the primary instance, or `None` if another
    /// instance is already running (after signaling it to open the editor).
    pub fn acquire() -> Option<Self> {
        let handle =
            unsafe { CreateMutexW(None, true, w!("Local\\GlassDo_SingleInstance_Mutex")) }.ok()?;
        let err = unsafe { GetLastError() };
        if err == ERROR_ALREADY_EXISTS {
            unsafe {
                let _ = CloseHandle(handle);
                if let Ok(existing) = FindWindowW(w!("GlassDoWidgetClass"), PCWSTR::null()) {
                    if !existing.0.is_null() {
                        let _ = PostMessageW(existing, WM_APP_OPEN_EDITOR, WPARAM(0), LPARAM(0));
                    }
                }
            }
            return None;
        }
        Some(Self(handle))
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if !self.0 .0.is_null() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

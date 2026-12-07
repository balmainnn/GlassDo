use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WPARAM};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, ReadDirectoryChangesW, FILE_ACTION_ADDED, FILE_ACTION_MODIFIED,
    FILE_ACTION_RENAMED_NEW_NAME, FILE_FLAG_BACKUP_SEMANTICS, FILE_LIST_DIRECTORY,
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_INFORMATION,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::app::WM_APP_RELOAD_DATA;
use crate::platform::logger;

pub struct DirWatcher {
    stop: Arc<AtomicBool>,
}

impl DirWatcher {
    pub fn start(dir: PathBuf, target_hwnd: HWND) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);
        let hwnd_raw = target_hwnd.0 as isize;

        thread::Builder::new()
            .name("glassdo-watcher".to_string())
            .spawn(move || {
                let wide_dir: Vec<u16> = dir
                    .as_os_str()
                    .to_string_lossy()
                    .encode_utf16()
                    .chain(std::iter::once(0))
                    .collect();

                let handle = unsafe {
                    CreateFileW(
                        PCWSTR(wide_dir.as_ptr()),
                        FILE_LIST_DIRECTORY.0,
                        FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                        None,
                        OPEN_EXISTING,
                        FILE_FLAG_BACKUP_SEMANTICS,
                        None,
                    )
                };

                let Ok(handle) = handle else {
                    logger::log_warn("ReadDirectoryChangesW: failed to open data dir handle");
                    return;
                };

                let mut buf = vec![0u8; 4096];
                while !stop_flag.load(Ordering::Relaxed) {
                    let mut bytes_returned = 0u32;
                    let ok = unsafe {
                        ReadDirectoryChangesW(
                            handle,
                            buf.as_mut_ptr() as *mut _,
                            buf.len() as u32,
                            false,
                            FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE,
                            Some(&mut bytes_returned),
                            None,
                            None,
                        )
                    };

                    if ok.is_err() || stop_flag.load(Ordering::Relaxed) {
                        break;
                    }

                    if bytes_returned == 0 {
                        continue;
                    }

                    let mut offset = 0usize;
                    let mut relevant = false;
                    while offset < bytes_returned as usize {
                        let info = unsafe {
                            &*(buf.as_ptr().add(offset) as *const FILE_NOTIFY_INFORMATION)
                        };
                        let name_len = (info.FileNameLength as usize) / 2;
                        let name_slice =
                            unsafe { std::slice::from_raw_parts(info.FileName.as_ptr(), name_len) };
                        let name = String::from_utf16_lossy(name_slice).to_ascii_lowercase();
                        if (name == "tasks.json" || name == "settings.json")
                            && matches!(
                                info.Action,
                                FILE_ACTION_MODIFIED
                                    | FILE_ACTION_ADDED
                                    | FILE_ACTION_RENAMED_NEW_NAME
                            )
                        {
                            relevant = true;
                        }
                        if info.NextEntryOffset == 0 {
                            break;
                        }
                        offset += info.NextEntryOffset as usize;
                    }

                    if relevant {
                        // Brief coalesce so atomic rename + write settles
                        thread::sleep(std::time::Duration::from_millis(40));
                        let hwnd = HWND(hwnd_raw as *mut _);
                        unsafe {
                            let _ = PostMessageW(hwnd, WM_APP_RELOAD_DATA, WPARAM(0), LPARAM(0));
                        }
                    }
                }

                unsafe {
                    let _ = CloseHandle(handle);
                }
            })
            .ok();

        Self { stop }
    }
}

impl Drop for DirWatcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

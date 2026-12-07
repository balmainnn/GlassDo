use std::path::Path;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    ShellExecuteW, Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE,
    NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, LoadIconW, RegisterWindowMessageW,
    SetForegroundWindow, TrackPopupMenu, HICON, IDI_APPLICATION, MF_CHECKED, MF_POPUP,
    MF_SEPARATOR, MF_STRING, MF_UNCHECKED, SW_SHOWNORMAL, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
    TPM_RIGHTBUTTON,
};

use crate::app::WM_APP_TRAY;
use crate::model::settings::ThemeMode;

pub const IDM_EDIT: usize = 1001;
pub const IDM_TOGGLE_VISIBLE: usize = 1002;
pub const IDM_CLICK_THROUGH: usize = 1003;
pub const IDM_THEME_AUTO: usize = 1004;
pub const IDM_THEME_LIGHT: usize = 1005;
pub const IDM_THEME_DARK: usize = 1006;
pub const IDM_AUTOSTART: usize = 1007;
pub const IDM_OPEN_DATA: usize = 1008;
pub const IDM_OPEN_SETTINGS: usize = 1009;
pub const IDM_QUIT: usize = 1010;

pub fn taskbar_created_msg() -> u32 {
    unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) }
}

fn load_app_icon() -> HICON {
    unsafe {
        if let Ok(hinst) = GetModuleHandleW(None) {
            // Resource ID 1 is embedded by winres when assets/glassdo.ico exists
            if let Ok(icon) = LoadIconW(hinst, PCWSTR(std::ptr::without_provenance::<u16>(1))) {
                if !icon.is_invalid() {
                    return icon;
                }
            }
        }
        LoadIconW(None, IDI_APPLICATION).unwrap_or_default()
    }
}

pub fn add_tray_icon(hwnd: HWND) -> bool {
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_APP_TRAY,
        hIcon: load_app_icon(),
        ..Default::default()
    };

    let tip = "GlassDo — Liquid Glass To-Do";
    for (i, ch) in tip.encode_utf16().take(127).enumerate() {
        nid.szTip[i] = ch;
    }

    unsafe { Shell_NotifyIconW(NIM_ADD, &nid).as_bool() }
}

pub fn remove_tray_icon(hwnd: HWND) {
    let nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        ..Default::default()
    };
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

pub fn show_tray_menu(
    hwnd: HWND,
    visible: bool,
    click_through: bool,
    theme: ThemeMode,
    autostart: bool,
) {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };
        let Ok(theme_menu) = CreatePopupMenu() else {
            let _ = DestroyMenu(menu);
            return;
        };

        let _ = AppendMenuW(
            theme_menu,
            MF_STRING
                | if theme == ThemeMode::Auto {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                },
            IDM_THEME_AUTO,
            w!("Auto (Wallpaper & System)"),
        );
        let _ = AppendMenuW(
            theme_menu,
            MF_STRING
                | if theme == ThemeMode::Light {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                },
            IDM_THEME_LIGHT,
            w!("Light Glass"),
        );
        let _ = AppendMenuW(
            theme_menu,
            MF_STRING
                | if theme == ThemeMode::Dark {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                },
            IDM_THEME_DARK,
            w!("Dark Glass"),
        );

        let _ = AppendMenuW(menu, MF_STRING, IDM_EDIT, w!("Edit Tasks..."));
        let _ = AppendMenuW(
            menu,
            MF_STRING | if visible { MF_CHECKED } else { MF_UNCHECKED },
            IDM_TOGGLE_VISIBLE,
            w!("Show Widget"),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING
                | if click_through {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                },
            IDM_CLICK_THROUGH,
            w!("Click-Through Mode"),
        );
        let _ = AppendMenuW(menu, MF_POPUP, theme_menu.0 as usize, w!("Theme"));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(
            menu,
            MF_STRING | if autostart { MF_CHECKED } else { MF_UNCHECKED },
            IDM_AUTOSTART,
            w!("Start with Windows"),
        );
        let _ = AppendMenuW(menu, MF_STRING, IDM_OPEN_DATA, w!("Open Data Folder"));
        let _ = AppendMenuW(menu, MF_STRING, IDM_OPEN_SETTINGS, w!("Settings (JSON)"));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, IDM_QUIT, w!("Quit GlassDo"));

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(
            menu,
            TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            hwnd,
            None,
        );
        let _ = DestroyMenu(menu);
    }
}

pub fn open_path_with_shell(path: &Path) {
    let wide: Vec<u16> = path
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let _ = ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

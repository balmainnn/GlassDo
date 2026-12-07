#![windows_subsystem = "windows"]

mod app;
mod model;
mod platform;
mod ui;

use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, PostMessageW, TranslateMessage, MSG,
};

use crate::app::{AppState, WM_APP_OPEN_EDITOR};
use crate::platform::single_instance::SingleInstanceGuard;
use crate::platform::watcher::DirWatcher;
use crate::platform::{autostart, desktop_layer, logger};
use crate::ui::widget_window::WidgetController;

fn main() {
    desktop_layer::enable_per_monitor_v2_dpi();

    let Some(_instance_guard) = SingleInstanceGuard::acquire() else {
        // Another instance is already running and was signaled to open the editor.
        return;
    };

    let open_editor_on_start = std::env::args().any(|a| a == "--edit");

    let state = AppState::load();
    {
        let mut st = state.borrow_mut();
        st.settings.autostart = autostart::is_enabled();
    }
    let data_dir = state.borrow().data_dir.clone();
    logger::init(&data_dir);
    logger::log_info("GlassDo starting");

    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    let _fg_hook = desktop_layer::install_foreground_hook();

    let Ok(widget_hwnd) = WidgetController::create(state) else {
        logger::log_error("Failed to create widget window");
        unsafe { CoUninitialize() };
        return;
    };

    let _watcher = DirWatcher::start(data_dir, widget_hwnd);

    if open_editor_on_start {
        unsafe {
            let _ = PostMessageW(widget_hwnd, WM_APP_OPEN_EDITOR, WPARAM(0), LPARAM(0));
        }
    }

    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        CoUninitialize();
    }
}

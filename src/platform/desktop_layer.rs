use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

use windows::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_EXCLUDED_FROM_PEEK};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, HDC, HMONITOR,
    MONITORINFOEXW, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, SetWindowPos, EVENT_SYSTEM_FOREGROUND, HWND_BOTTOM,
    HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WINEVENT_OUTOFCONTEXT,
    WINEVENT_SKIPOWNPROCESS,
};

static WIDGET_HWND: AtomicIsize = AtomicIsize::new(0);
static ALLOW_RAISE_ABOVE_DESKTOP: AtomicBool = AtomicBool::new(false);

pub fn enable_per_monitor_v2_dpi() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

pub fn configure_desktop_attributes(hwnd: HWND) {
    WIDGET_HWND.store(hwnd.0 as isize, Ordering::SeqCst);
    unsafe {
        let excluded = BOOL(1);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_EXCLUDED_FROM_PEEK,
            &excluded as *const _ as *const _,
            std::mem::size_of::<BOOL>() as u32,
        );
    }
    send_to_bottom(hwnd);
}

pub fn send_to_bottom(hwnd: HWND) {
    ALLOW_RAISE_ABOVE_DESKTOP.store(false, Ordering::SeqCst);
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            HWND_BOTTOM,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

pub fn raise_above_desktop(hwnd: HWND) {
    ALLOW_RAISE_ABOVE_DESKTOP.store(true, Ordering::SeqCst);
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            HWND_TOP,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
    ALLOW_RAISE_ABOVE_DESKTOP.store(false, Ordering::SeqCst);
}

pub fn is_allowing_z_change() -> bool {
    ALLOW_RAISE_ABOVE_DESKTOP.load(Ordering::SeqCst)
}

fn is_desktop_window(hwnd: HWND) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    let mut buf = [0u16; 64];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return false;
    }
    let name = String::from_utf16_lossy(&buf[..len as usize]);
    name == "Progman" || name == "WorkerW"
}

pub fn sync_z_order_with_foreground() {
    let raw = WIDGET_HWND.load(Ordering::SeqCst);
    if raw == 0 {
        return;
    }
    let widget = HWND(raw as *mut _);
    let fg = unsafe { GetForegroundWindow() };
    if is_desktop_window(fg) {
        raise_above_desktop(widget);
    } else if fg != widget {
        send_to_bottom(widget);
    }
}

pub struct WinEventGuard(HWINEVENTHOOK);

impl Drop for WinEventGuard {
    fn drop(&mut self) {
        if !self.0 .0.is_null() {
            unsafe {
                let _ = UnhookWinEvent(self.0);
            }
        }
    }
}

unsafe extern "system" fn foreground_hook_proc(
    _h_win_event_hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _id_event_thread: u32,
    _dwms_event_time: u32,
) {
    let raw = WIDGET_HWND.load(Ordering::SeqCst);
    if raw == 0 {
        return;
    }
    let widget = HWND(raw as *mut _);
    if hwnd == widget {
        return;
    }
    if is_desktop_window(hwnd) {
        raise_above_desktop(widget);
    } else {
        send_to_bottom(widget);
    }
}

pub fn install_foreground_hook() -> WinEventGuard {
    let hook = unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(foreground_hook_proc),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        )
    };
    WinEventGuard(hook)
}

#[derive(Debug, Clone)]
pub struct MonitorRect {
    pub name: String,
    pub work: RECT,
}

unsafe extern "system" fn enum_monitor_proc(
    hmonitor: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    let list = &mut *(lparam.0 as *mut Vec<MonitorRect>);
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(hmonitor, &mut info.monitorInfo).as_bool() {
        let end = info
            .szDevice
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(info.szDevice.len());
        let name = String::from_utf16_lossy(&info.szDevice[..end]);
        list.push(MonitorRect {
            name,
            work: info.monitorInfo.rcWork,
        });
    }
    BOOL(1)
}

pub fn enumerate_monitors() -> Vec<MonitorRect> {
    let mut list = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(enum_monitor_proc),
            LPARAM(&mut list as *mut _ as isize),
        );
    }
    list
}

pub fn current_monitor_name(hwnd: HWND) -> Option<String> {
    let hmon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if unsafe { GetMonitorInfoW(hmon, &mut info.monitorInfo).as_bool() } {
        let end = info
            .szDevice
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(info.szDevice.len());
        Some(String::from_utf16_lossy(&info.szDevice[..end]))
    } else {
        None
    }
}

pub fn clamp_to_monitor(
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    preferred_monitor: Option<&str>,
) -> (i32, i32, i32, i32) {
    let monitors = enumerate_monitors();
    if monitors.is_empty() {
        return (x, y, width, height);
    }

    let work = if let Some(pref) = preferred_monitor {
        monitors
            .iter()
            .find(|m| m.name == pref)
            .map(|m| m.work)
            .unwrap_or_else(|| {
                let hmon = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) };
                let mut info = MONITORINFOEXW::default();
                info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
                if unsafe { GetMonitorInfoW(hmon, &mut info.monitorInfo).as_bool() } {
                    info.monitorInfo.rcWork
                } else {
                    monitors[0].work
                }
            })
    } else {
        let hmon = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) };
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if unsafe { GetMonitorInfoW(hmon, &mut info.monitorInfo).as_bool() } {
            info.monitorInfo.rcWork
        } else {
            monitors[0].work
        }
    };

    let mon_w = (work.right - work.left).max(260);
    let mon_h = (work.bottom - work.top).max(200);
    let w = width.min(mon_w);
    let h = height.min(mon_h);
    let cx = x.clamp(work.left, work.right - w);
    let cy = y.clamp(work.top, work.bottom - h);
    (cx, cy, w, h)
}

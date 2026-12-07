use windows::core::s;
use windows::Win32::Foundation::{BOOL, HWND};
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMSBT_TRANSIENTWINDOW,
    DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{CreateRoundRectRgn, DeleteObject, SetWindowRgn};
use windows::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
use windows::Win32::UI::Controls::MARGINS;

#[repr(C)]
struct AccentPolicy {
    accent_state: u32,
    accent_flags: u32,
    gradient_color: u32,
    animation_id: u32,
}

#[repr(C)]
struct WindowCompositionAttribData {
    attrib: u32,
    pv_data: *mut core::ffi::c_void,
    cb_data: usize,
}

type SetWindowCompositionAttributeFn =
    unsafe extern "system" fn(HWND, *mut WindowCompositionAttribData) -> BOOL;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackdropKind {
    Win11Acrylic,
    Win10Acrylic,
    FallbackGradient,
}

pub fn windows_build_number() -> u32 {
    type RtlGetVersionFn = unsafe extern "system" fn(*mut OsVersionInfoExW) -> i32;

    #[repr(C)]
    struct OsVersionInfoExW {
        dw_os_version_info_size: u32,
        dw_major_version: u32,
        dw_minor_version: u32,
        dw_build_number: u32,
        dw_platform_id: u32,
        sz_csd_version: [u16; 128],
        w_service_pack_major: u16,
        w_service_pack_minor: u16,
        w_suite_mask: u16,
        w_product_type: u8,
        w_reserved: u8,
    }

    unsafe {
        if let Ok(ntdll) = GetModuleHandleA(s!("ntdll.dll")) {
            if let Some(proc) = GetProcAddress(ntdll, s!("RtlGetVersion")) {
                let rtl_get_version: RtlGetVersionFn = std::mem::transmute(proc);
                let mut info = std::mem::zeroed::<OsVersionInfoExW>();
                info.dw_os_version_info_size = std::mem::size_of::<OsVersionInfoExW>() as u32;
                if rtl_get_version(&mut info) == 0 {
                    return info.dw_build_number;
                }
            }
        }
    }
    0
}

pub fn apply_backdrop(
    hwnd: HWND,
    dark: bool,
    blur_strength: f32,
    width_px: i32,
    height_px: i32,
    corner_radius_px: i32,
) -> BackdropKind {
    if blur_strength <= 0.05 {
        clear_win10_accent(hwnd);
        return BackdropKind::FallbackGradient;
    }

    let build = windows_build_number();
    unsafe {
        let margins = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
    }

    // Windows 11 22H2+ (build >= 22621)
    if build >= 22621 {
        unsafe {
            let corner = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &corner as *const _ as *const _,
                std::mem::size_of_val(&corner) as u32,
            );
            let backdrop = DWMSBT_TRANSIENTWINDOW;
            if DwmSetWindowAttribute(
                hwnd,
                DWMWA_SYSTEMBACKDROP_TYPE,
                &backdrop as *const _ as *const _,
                std::mem::size_of_val(&backdrop) as u32,
            )
            .is_ok()
            {
                return BackdropKind::Win11Acrylic;
            }
        }
    }

    // Windows 10 (build >= 17763 / 1909+)
    if build >= 17763
        && apply_win10_acrylic(
            hwnd,
            dark,
            blur_strength,
            width_px,
            height_px,
            corner_radius_px,
        )
    {
        return BackdropKind::Win10Acrylic;
    }

    BackdropKind::FallbackGradient
}

fn apply_win10_acrylic(
    hwnd: HWND,
    dark: bool,
    blur_strength: f32,
    width_px: i32,
    height_px: i32,
    corner_radius_px: i32,
) -> bool {
    unsafe {
        let Ok(user32) = GetModuleHandleA(s!("user32.dll")) else {
            return false;
        };
        let Some(proc) = GetProcAddress(user32, s!("SetWindowCompositionAttribute")) else {
            return false;
        };
        let set_wca: SetWindowCompositionAttributeFn = std::mem::transmute(proc);

        // Clip window region to rounded corners (inset 2px to match D2D panel_rect) so Win10 Acrylic blur doesn't bleed outside corners.
        let r = (corner_radius_px * 2).max(2);
        let rgn = CreateRoundRectRgn(2, 2, width_px - 1, height_px - 1, r, r);
        if !rgn.0.is_null() && SetWindowRgn(hwnd, rgn, true) == 0 {
            let _ = DeleteObject(rgn);
        }

        // Low alpha tint so D2D liquid-glass layer controls the final look while DWM blurs behind.
        let tint_alpha = ((blur_strength * 24.0).clamp(1.0, 40.0)) as u32;
        let rgb = if dark { 0x00141418u32 } else { 0x00F4F6FAu32 };
        let mut policy = AccentPolicy {
            accent_state: 4, // ACCENT_ENABLE_ACRYLICBLURBEHIND
            accent_flags: 2,
            gradient_color: (tint_alpha << 24) | rgb,
            animation_id: 0,
        };
        let mut data = WindowCompositionAttribData {
            attrib: 19, // WCA_ACCENT_POLICY
            pv_data: &mut policy as *mut _ as *mut _,
            cb_data: std::mem::size_of::<AccentPolicy>(),
        };
        set_wca(hwnd, &mut data).as_bool()
    }
}

fn clear_win10_accent(hwnd: HWND) {
    unsafe {
        let _ = SetWindowRgn(hwnd, None, true);
        if let Ok(user32) = GetModuleHandleA(s!("user32.dll")) {
            if let Some(proc) = GetProcAddress(user32, s!("SetWindowCompositionAttribute")) {
                let set_wca: SetWindowCompositionAttributeFn = std::mem::transmute(proc);
                let mut policy = AccentPolicy {
                    accent_state: 0,
                    accent_flags: 0,
                    gradient_color: 0,
                    animation_id: 0,
                };
                let mut data = WindowCompositionAttribData {
                    attrib: 19,
                    pv_data: &mut policy as *mut _ as *mut _,
                    cb_data: std::mem::size_of::<AccentPolicy>(),
                };
                let _ = set_wca(hwnd, &mut data);
            }
        }
    }
}

use windows::core::w;
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, SRCCOPY,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY_CURRENT_USER, KEY_READ,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetDesktopWindow, GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
    SM_YVIRTUALSCREEN,
};

pub fn is_system_dark_mode() -> bool {
    unsafe {
        let mut hkey = Default::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            0,
            KEY_READ,
            &mut hkey,
        )
        .is_err()
        {
            return true;
        }
        let mut val: u32 = 1;
        let mut size = std::mem::size_of::<u32>() as u32;
        let ok = RegQueryValueExW(
            hkey,
            w!("AppsUseLightTheme"),
            None,
            None,
            Some(&mut val as *mut _ as *mut u8),
            Some(&mut size),
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        if ok {
            val == 0
        } else {
            true
        }
    }
}

/// Samples average relative luminance (0.0 dark .. 1.0 bright) behind the widget rect.
/// Called only on startup, wallpaper change, or widget move/resize.
pub fn sample_region_luminance(x: i32, y: i32, w: i32, h: i32) -> Option<f32> {
    if w <= 0 || h <= 0 {
        return None;
    }
    unsafe {
        let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1);

        let sx = x.clamp(vx, vx + vw - 1);
        let sy = y.clamp(vy, vy + vh - 1);
        let sw = w.min(vx + vw - sx).max(1);
        let sh = h.min(vy + vh - sy).max(1);

        let desktop = GetDesktopWindow();
        let hdc_screen = GetDC(desktop);
        if hdc_screen.0.is_null() {
            return None;
        }
        let hdc_mem = CreateCompatibleDC(hdc_screen);
        let hbmp = CreateCompatibleBitmap(hdc_screen, 16, 16);
        let old = SelectObject(hdc_mem, hbmp);

        // Downsample screen region directly into a 16x16 buffer
        let ok = windows::Win32::Graphics::Gdi::StretchBlt(
            hdc_mem, 0, 0, 16, 16, hdc_screen, sx, sy, sw, sh, SRCCOPY,
        )
        .as_bool();

        let _ = BitBlt(hdc_mem, 0, 0, 0, 0, hdc_mem, 0, 0, SRCCOPY);

        let mut luma = None;
        if ok {
            let mut bmi = BITMAPINFO::default();
            bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = 16;
            bmi.bmiHeader.biHeight = -16;
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB.0;

            let mut pixels = vec![0u8; 16 * 16 * 4];
            if GetDIBits(
                hdc_mem,
                hbmp,
                0,
                16,
                Some(pixels.as_mut_ptr() as *mut _),
                &mut bmi,
                DIB_RGB_COLORS,
            ) > 0
            {
                let mut sum = 0.0f32;
                let count = (16 * 16) as f32;
                for chunk in pixels.as_chunks::<4>().0 {
                    let b = chunk[0] as f32 / 255.0;
                    let g = chunk[1] as f32 / 255.0;
                    let r = chunk[2] as f32 / 255.0;
                    sum += 0.2126 * r + 0.7152 * g + 0.0722 * b;
                }
                luma = Some((sum / count).clamp(0.0, 1.0));
            }
        }

        SelectObject(hdc_mem, old);
        let _ = DeleteObject(hbmp);
        let _ = DeleteDC(hdc_mem);
        ReleaseDC(desktop, hdc_screen);
        luma
    }
}

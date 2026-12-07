use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    MOD_SHIFT, MOD_WIN,
};

pub const HOTKEY_OPEN_EDITOR_ID: i32 = 1;

pub fn register_from_string(hwnd: HWND, spec: &str) -> bool {
    unsafe {
        let _ = UnregisterHotKey(hwnd, HOTKEY_OPEN_EDITOR_ID);
    }
    let Some((mods, vk)) = parse_hotkey(spec) else {
        return false;
    };
    unsafe { RegisterHotKey(hwnd, HOTKEY_OPEN_EDITOR_ID, mods | MOD_NOREPEAT, vk).is_ok() }
}

pub fn unregister(hwnd: HWND) {
    unsafe {
        let _ = UnregisterHotKey(hwnd, HOTKEY_OPEN_EDITOR_ID);
    }
}

fn parse_hotkey(spec: &str) -> Option<(HOT_KEY_MODIFIERS, u32)> {
    let mut mods = HOT_KEY_MODIFIERS(0);
    let mut vk: Option<u32> = None;

    for part in spec.split('+').map(|s| s.trim().to_ascii_uppercase()) {
        match part.as_str() {
            "CTRL" | "CONTROL" => mods |= MOD_CONTROL,
            "ALT" => mods |= MOD_ALT,
            "SHIFT" => mods |= MOD_SHIFT,
            "WIN" | "SUPER" => mods |= MOD_WIN,
            s if s.len() == 1 => {
                let ch = s.as_bytes()[0];
                if ch.is_ascii_alphanumeric() {
                    vk = Some(ch as u32);
                }
            }
            "SPACE" => vk = Some(0x20),
            "ENTER" => vk = Some(0x0D),
            "TAB" => vk = Some(0x09),
            s if s.starts_with('F') => {
                if let Ok(n) = s[1..].parse::<u32>() {
                    if (1..=12).contains(&n) {
                        vk = Some(0x70 + n - 1);
                    }
                }
            }
            _ => {}
        }
    }

    vk.map(|k| (mods, k))
}

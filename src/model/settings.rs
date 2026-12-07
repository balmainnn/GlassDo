use serde::{Deserialize, Serialize};

pub const CURRENT_SETTINGS_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    Auto,
    Light,
    Dark,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub schema_version: u32,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub monitor_name: Option<String>,
    pub theme: ThemeMode,
    pub accent_color: String,
    pub opacity: f32,
    pub blur_strength: f32,
    pub corner_radius: f32,
    pub font_size: f32,
    pub click_through: bool,
    pub visible: bool,
    pub hotkey: String,
    pub autostart: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_SETTINGS_SCHEMA_VERSION,
            x: 48,
            y: 48,
            width: 340,
            height: 420,
            monitor_name: None,
            theme: ThemeMode::Auto,
            accent_color: "#0A84FF".to_string(),
            opacity: 0.72,
            blur_strength: 1.0,
            corner_radius: 26.0,
            font_size: 14.5,
            click_through: false,
            visible: true,
            hotkey: "Ctrl+Alt+T".to_string(),
            autostart: false,
        }
    }
}

impl Settings {
    pub fn clamp(&mut self) {
        self.width = self.width.clamp(240, 900);
        self.height = self.height.clamp(180, 1400);
        self.opacity = self.opacity.clamp(0.15, 0.98);
        self.blur_strength = self.blur_strength.clamp(0.0, 1.0);
        self.corner_radius = self.corner_radius.clamp(8.0, 36.0);
        self.font_size = self.font_size.clamp(11.0, 24.0);
    }

    pub fn accent_rgb(&self) -> (u8, u8, u8) {
        let hex = self.accent_color.trim_start_matches('#');
        if hex.len() == 6 {
            if let (Ok(r), Ok(g), Ok(b)) = (
                u8::from_str_radix(&hex[0..2], 16),
                u8::from_str_radix(&hex[2..4], 16),
                u8::from_str_radix(&hex[4..6], 16),
            ) {
                return (r, g, b);
            }
        }
        (10, 132, 255)
    }
}

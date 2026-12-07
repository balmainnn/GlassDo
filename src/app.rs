use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

use windows::Win32::Foundation::HWND;

use crate::model::settings::{Settings, ThemeMode};
use crate::model::storage;
use crate::model::task::TaskStore;
use crate::platform::wallpaper;

pub const WM_APP_RELOAD_DATA: u32 = 0x8001;
pub const WM_APP_OPEN_EDITOR: u32 = 0x8002;
pub const WM_APP_TRAY: u32 = 0x8003;

pub struct AppState {
    pub data_dir: PathBuf,
    pub store: TaskStore,
    pub settings: Settings,
    pub widget_hwnd: HWND,
    pub editor_hwnd: HWND,
    pub is_dark_mode: bool,
    pub wallpaper_luma: Option<f32>,
    pub last_self_write: Option<Instant>,
}

impl AppState {
    pub fn load() -> Rc<RefCell<Self>> {
        let data_dir = storage::data_dir();
        let doc = storage::load_tasks(&data_dir);
        let settings = storage::load_settings(&data_dir);
        let mut st = Self {
            data_dir,
            store: TaskStore::from_document(doc),
            settings,
            widget_hwnd: HWND::default(),
            editor_hwnd: HWND::default(),
            is_dark_mode: true,
            wallpaper_luma: None,
            last_self_write: None,
        };
        st.refresh_theme(false);
        Rc::new(RefCell::new(st))
    }

    pub fn refresh_theme(&mut self, sample_wallpaper: bool) {
        if sample_wallpaper {
            self.wallpaper_luma = wallpaper::sample_region_luminance(
                self.settings.x,
                self.settings.y,
                self.settings.width,
                self.settings.height,
            );
        }
        self.is_dark_mode = match self.settings.theme {
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
            ThemeMode::Auto => {
                if let Some(luma) = self.wallpaper_luma {
                    // Light wallpaper (luma > 0.58) -> Light Glass with dark text
                    // Dark wallpaper (luma <= 0.58) -> Dark Glass with light text
                    luma <= 0.58
                } else {
                    wallpaper::is_system_dark_mode()
                }
            }
        };
    }

    pub fn save_tasks(&mut self) {
        self.last_self_write = Some(Instant::now());
        storage::save_tasks(&self.data_dir, &self.store.doc);
    }

    pub fn save_settings(&mut self) {
        self.last_self_write = Some(Instant::now());
        storage::save_settings(&self.data_dir, &self.settings);
    }
}

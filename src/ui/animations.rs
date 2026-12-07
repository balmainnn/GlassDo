use std::collections::HashMap;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

pub const ANIM_TIMER_ID: usize = 101;
const ANIM_DURATION: Duration = Duration::from_millis(220);

pub struct AnimState {
    task_pulses: HashMap<u64, Instant>,
    timer_running: bool,
}

impl AnimState {
    pub fn new() -> Self {
        Self {
            task_pulses: HashMap::new(),
            timer_running: false,
        }
    }

    pub fn trigger_task(&mut self, hwnd: HWND, task_id: u64) {
        self.task_pulses.insert(task_id, Instant::now());
        if !self.timer_running {
            unsafe {
                SetTimer(hwnd, ANIM_TIMER_ID, 16, None);
            }
            self.timer_running = true;
        }
    }

    /// Returns progress in `0.0..=1.0` (eased) if animating, or `1.0` if idle.
    pub fn progress(&self, task_id: u64) -> f32 {
        let Some(start) = self.task_pulses.get(&task_id) else {
            return 1.0;
        };
        let t = (start.elapsed().as_secs_f32() / ANIM_DURATION.as_secs_f32()).clamp(0.0, 1.0);
        // Ease-out cubic
        1.0 - (1.0 - t).powi(3)
    }

    /// Advances animations; kills timer immediately when all animations finish.
    pub fn tick(&mut self, hwnd: HWND) -> bool {
        self.task_pulses
            .retain(|_, start| start.elapsed() < ANIM_DURATION);
        if self.task_pulses.is_empty() && self.timer_running {
            unsafe {
                let _ = KillTimer(hwnd, ANIM_TIMER_ID);
            }
            self.timer_running = false;
            return false;
        }
        !self.task_pulses.is_empty()
    }
}

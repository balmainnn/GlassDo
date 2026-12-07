use std::cell::RefCell;
use std::rc::Rc;

use windows::core::{w, Interface, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT,
    D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1BitmapBrush, ID2D1DeviceContext, ID2D1RenderTarget, ID2D1SolidColorBrush,
    D2D1_BITMAP_BRUSH_PROPERTIES, D2D1_BITMAP_PROPERTIES, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP, D2D1_EXTEND_MODE_WRAP, D2D1_GAMMA_2_2,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_TEXT_METRICS, DWRITE_TEXT_RANGE,
    DWRITE_WORD_WRAPPING_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, InvalidateRect, ScreenToClient, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW,
    GetWindowRect, LoadCursorW, PostMessageW, PostQuitMessage, RegisterClassExW, SendMessageW,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, CREATESTRUCTW, CS_DBLCLKS, GWLP_USERDATA,
    GWL_EXSTYLE, HMENU, HTBOTTOMRIGHT, HTCLIENT, HWND_BOTTOM, IDC_ARROW, SC_MOVE, SWP_NOACTIVATE,
    SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE, WINDOWPOS, WM_COMMAND, WM_CREATE, WM_DESTROY,
    WM_DISPLAYCHANGE, WM_DPICHANGED, WM_ERASEBKGND, WM_EXITSIZEMOVE, WM_HOTKEY, WM_LBUTTONDBLCLK,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCHITTEST, WM_PAINT, WM_POWERBROADCAST,
    WM_RBUTTONUP, WM_SETTINGCHANGE, WM_SIZE, WM_SYSCOMMAND, WM_TIMER, WM_WINDOWPOSCHANGING,
    WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
    WS_POPUP,
};

const WM_MOUSELEAVE: u32 = 0x02A3;

use crate::app::{AppState, WM_APP_OPEN_EDITOR, WM_APP_RELOAD_DATA, WM_APP_TRAY};
use crate::model::settings::ThemeMode;
use crate::model::storage;
use crate::model::task::Priority;
use crate::platform::glass::{self, BackdropKind};
use crate::platform::{autostart, desktop_layer, hotkey, logger, tray};
use crate::ui::animations::{AnimState, ANIM_TIMER_ID};
use crate::ui::d2d_context::{D2dDCompContext, FontWeight};
use crate::ui::editor_window;

#[derive(Clone)]
struct HitBullet {
    rect: D2D_RECT_F,
    task_id: u64,
    subtask_id: Option<u64>,
}

pub struct WidgetController {
    state: Rc<RefCell<AppState>>,
    d2d: Option<D2dDCompContext>,
    grain_brush: Option<ID2D1BitmapBrush>,
    backdrop: BackdropKind,
    anims: AnimState,
    bullets: Vec<HitBullet>,
    drag_pending: bool,
    drag_start: POINT,
    taskbar_created_msg: u32,
}

impl WidgetController {
    pub fn create(state: Rc<RefCell<AppState>>) -> windows::core::Result<HWND> {
        let hinstance = unsafe { GetModuleHandleW(None)? };
        let class_name = w!("GlassDoWidgetClass");

        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance.into(),
            hCursor: unsafe { LoadCursorW(None, IDC_ARROW)? },
            lpszClassName: class_name,
            ..Default::default()
        };
        unsafe { RegisterClassExW(&wc) };

        let (x, y, w, h, click_through, visible) = {
            let mut st = state.borrow_mut();
            let (cx, cy, cw, ch) = desktop_layer::clamp_to_monitor(
                st.settings.x,
                st.settings.y,
                st.settings.width,
                st.settings.height,
                st.settings.monitor_name.as_deref(),
            );
            st.settings.x = cx;
            st.settings.y = cy;
            st.settings.width = cw;
            st.settings.height = ch;
            st.refresh_theme(true);
            (
                cx,
                cy,
                cw,
                ch,
                st.settings.click_through,
                st.settings.visible,
            )
        };

        let mut ex_style = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP;
        if click_through {
            ex_style |= WS_EX_TRANSPARENT;
        }

        let ctrl = Box::new(Self {
            state: Rc::clone(&state),
            d2d: None,
            grain_brush: None,
            backdrop: BackdropKind::FallbackGradient,
            anims: AnimState::new(),
            bullets: Vec::new(),
            drag_pending: false,
            drag_start: POINT { x: 0, y: 0 },
            taskbar_created_msg: tray::taskbar_created_msg(),
        });
        let ctrl_ptr = Box::into_raw(ctrl);

        let hwnd = unsafe {
            CreateWindowExW(
                ex_style,
                class_name,
                w!("GlassDo"),
                WS_POPUP,
                x,
                y,
                w,
                h,
                None,
                HMENU::default(),
                hinstance,
                Some(ctrl_ptr as *const _),
            )?
        };

        state.borrow_mut().widget_hwnd = hwnd;
        desktop_layer::configure_desktop_attributes(hwnd);
        apply_current_backdrop(hwnd, &state);
        tray::add_tray_icon(hwnd);
        let hk = state.borrow().settings.hotkey.clone();
        if !hotkey::register_from_string(hwnd, &hk) {
            logger::log_warn(&format!("Failed to register global hotkey: {hk}"));
        }

        unsafe {
            let _ = ShowWindow(hwnd, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
        desktop_layer::sync_z_order_with_foreground();

        Ok(hwnd)
    }

    fn init_graphics(&mut self, hwnd: HWND) {
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(hwnd, &mut rc);
        }
        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
        let w = (rc.right - rc.left).max(1) as u32;
        let h = (rc.bottom - rc.top).max(1) as u32;

        self.grain_brush = None;
        match D2dDCompContext::new(hwnd, w, h, dpi) {
            Ok(ctx) => {
                self.grain_brush = create_grain_brush(&ctx.dc);
                self.d2d = Some(ctx);
            }
            Err(e) => logger::log_error(&format!("D2D/DComp init failed: {e}")),
        }
        self.backdrop = apply_current_backdrop(hwnd, &self.state);
    }

    fn render(&mut self, hwnd: HWND) {
        if self.d2d.is_none() {
            self.init_graphics(hwnd);
        }
        let Some(ctx) = self.d2d.as_ref() else {
            return;
        };

        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(hwnd, &mut rc);
        }
        let scale = ctx.dpi / 96.0;
        let dip_w = (rc.right - rc.left) as f32 / scale;
        let dip_h = (rc.bottom - rc.top) as f32 / scale;

        let st = self.state.borrow();
        let radius = st
            .settings
            .corner_radius
            .min(dip_w * 0.45)
            .min(dip_h * 0.45);
        let font_size = st.settings.font_size;
        let opacity = st.settings.opacity;
        let (ar, ag, ab) = st.settings.accent_rgb();
        let accent = D2D1_COLOR_F {
            r: ar as f32 / 255.0,
            g: ag as f32 / 255.0,
            b: ab as f32 / 255.0,
            a: 1.0,
        };
        let dark = st.is_dark_mode;
        let (done_count, total_count) = st.store.counts();
        let tasks = st.store.tasks().to_vec();
        drop(st);

        self.bullets.clear();

        let dc = &ctx.dc;
        let Ok(rt) = dc.cast::<ID2D1RenderTarget>() else {
            return;
        };
        unsafe {
            dc.BeginDraw();
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            dc.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));

            // Soft outer drop shadow (subtle multi-step ambient halo)
            for (inset, alpha) in [(0.5_f32, 0.06_f32), (1.5, 0.09)] {
                let sh_rect = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: inset,
                        top: inset + 1.0,
                        right: dip_w - inset,
                        bottom: dip_h - inset + 1.0,
                    },
                    radiusX: radius,
                    radiusY: radius,
                };
                if let Ok(sh_br) = rt.CreateSolidColorBrush(
                    &D2D1_COLOR_F {
                        r: 0.0,
                        g: 0.0,
                        b: 0.0,
                        a: alpha,
                    },
                    None,
                ) {
                    dc.DrawRoundedRectangle(&sh_rect, &sh_br, 2.0, None);
                }
            }

            let panel_rect = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: 2.0,
                    top: 2.0,
                    right: dip_w - 2.0,
                    bottom: dip_h - 2.0,
                },
                radiusX: radius,
                radiusY: radius,
            };

            // Base frosted glass tint (stronger if fallback gradient is active)
            let base_alpha = if self.backdrop == BackdropKind::FallbackGradient {
                (opacity * 0.90).clamp(0.45, 0.94)
            } else {
                opacity * 0.52
            };
            let bg_color = if dark {
                D2D1_COLOR_F {
                    r: 0.08,
                    g: 0.10,
                    b: 0.14,
                    a: base_alpha,
                }
            } else {
                D2D1_COLOR_F {
                    r: 0.96,
                    g: 0.97,
                    b: 0.99,
                    a: base_alpha,
                }
            };
            if let Ok(bg_brush) = rt.CreateSolidColorBrush(&bg_color, None) {
                dc.FillRoundedRectangle(&panel_rect, &bg_brush);
            }

            // Soft diagonal specular sheen (liquid-glass light refraction)
            let sheen_stops = [
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: D2D1_COLOR_F {
                        r: 1.0,
                        g: 1.0,
                        b: 1.0,
                        a: if dark { 0.16 } else { 0.36 },
                    },
                },
                D2D1_GRADIENT_STOP {
                    position: 0.42,
                    color: D2D1_COLOR_F {
                        r: 1.0,
                        g: 1.0,
                        b: 1.0,
                        a: if dark { 0.04 } else { 0.10 },
                    },
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: D2D1_COLOR_F {
                        r: accent.r,
                        g: accent.g,
                        b: accent.b,
                        a: 0.05,
                    },
                },
            ];
            if let Ok(stop_col) = rt.CreateGradientStopCollection(
                &sheen_stops,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            ) {
                let lg_props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: D2D_POINT_2F { x: 0.0, y: 0.0 },
                    endPoint: D2D_POINT_2F { x: dip_w, y: dip_h },
                };
                if let Ok(sheen_br) = rt.CreateLinearGradientBrush(&lg_props, None, &stop_col) {
                    dc.FillRoundedRectangle(&panel_rect, &sheen_br);
                }
            }

            // Subtle procedural noise/grain overlay
            if let Some(ref grain) = self.grain_brush {
                dc.FillRoundedRectangle(&panel_rect, grain);
            }

            // 1px directional inner highlight stroke (brighter at top-left edge)
            let stroke_stops = [
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: D2D1_COLOR_F {
                        r: 1.0,
                        g: 1.0,
                        b: 1.0,
                        a: if dark { 0.42 } else { 0.85 },
                    },
                },
                D2D1_GRADIENT_STOP {
                    position: 0.55,
                    color: D2D1_COLOR_F {
                        r: 1.0,
                        g: 1.0,
                        b: 1.0,
                        a: if dark { 0.12 } else { 0.30 },
                    },
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: D2D1_COLOR_F {
                        r: 1.0,
                        g: 1.0,
                        b: 1.0,
                        a: if dark { 0.22 } else { 0.45 },
                    },
                },
            ];
            if let Ok(stroke_col) = rt.CreateGradientStopCollection(
                &stroke_stops,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            ) {
                let lg_props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: D2D_POINT_2F { x: 0.0, y: 0.0 },
                    endPoint: D2D_POINT_2F { x: dip_w, y: dip_h },
                };
                if let Ok(edge_br) = rt.CreateLinearGradientBrush(&lg_props, None, &stroke_col) {
                    dc.DrawRoundedRectangle(&panel_rect, &edge_br, 1.15, None);
                }
            }

            let text_primary = if dark {
                D2D1_COLOR_F {
                    r: 0.96,
                    g: 0.97,
                    b: 0.99,
                    a: 0.96,
                }
            } else {
                D2D1_COLOR_F {
                    r: 0.08,
                    g: 0.10,
                    b: 0.14,
                    a: 0.94,
                }
            };
            let text_muted = if dark {
                D2D1_COLOR_F {
                    r: 0.78,
                    g: 0.82,
                    b: 0.88,
                    a: 0.60,
                }
            } else {
                D2D1_COLOR_F {
                    r: 0.20,
                    g: 0.24,
                    b: 0.30,
                    a: 0.58,
                }
            };
            let text_done = if dark {
                D2D1_COLOR_F {
                    r: 0.76,
                    g: 0.80,
                    b: 0.86,
                    a: 0.42,
                }
            } else {
                D2D1_COLOR_F {
                    r: 0.18,
                    g: 0.22,
                    b: 0.28,
                    a: 0.42,
                }
            };

            let primary_brush: ID2D1SolidColorBrush =
                rt.CreateSolidColorBrush(&text_primary, None).unwrap();
            let muted_brush: ID2D1SolidColorBrush =
                rt.CreateSolidColorBrush(&text_muted, None).unwrap();
            let done_brush: ID2D1SolidColorBrush =
                rt.CreateSolidColorBrush(&text_done, None).unwrap();
            let accent_brush: ID2D1SolidColorBrush =
                rt.CreateSolidColorBrush(&accent, None).unwrap();

            let pad_x = 22.0;
            let mut y = 20.0;

            let date_str = format_today_header();
            let count_str = format!("{done_count} of {total_count} done");

            if let Ok(title_fmt) = ctx.create_text_format(font_size + 3.0, FontWeight::SemiBold) {
                let w_date: Vec<u16> = date_str.encode_utf16().collect();
                let header_rect = D2D_RECT_F {
                    left: pad_x,
                    top: y,
                    right: dip_w - pad_x,
                    bottom: y + 26.0,
                };
                dc.DrawText(
                    &w_date,
                    &title_fmt,
                    &header_rect,
                    &primary_brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }
            y += 24.0;

            if let Ok(sub_fmt) = ctx.create_text_format(font_size - 2.0, FontWeight::Normal) {
                let w_cnt: Vec<u16> = count_str.encode_utf16().collect();
                let cnt_rect = D2D_RECT_F {
                    left: pad_x,
                    top: y,
                    right: dip_w - pad_x,
                    bottom: y + 20.0,
                };
                dc.DrawText(
                    &w_cnt,
                    &sub_fmt,
                    &cnt_rect,
                    &muted_brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }
            y += 28.0;

            let div_color = if dark {
                D2D1_COLOR_F {
                    r: 1.0,
                    g: 1.0,
                    b: 1.0,
                    a: 0.10,
                }
            } else {
                D2D1_COLOR_F {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 0.08,
                }
            };
            if let Ok(div_brush) = rt.CreateSolidColorBrush(&div_color, None) {
                dc.DrawLine(
                    D2D_POINT_2F { x: pad_x, y },
                    D2D_POINT_2F {
                        x: dip_w - pad_x,
                        y,
                    },
                    &div_brush,
                    1.0,
                    None,
                );
            }
            y += 14.0;

            if let Ok(task_fmt) = ctx.create_text_format(font_size, FontWeight::Normal) {
                let _ = task_fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP);
                let sub_fmt = ctx
                    .create_text_format(font_size - 1.5, FontWeight::Normal)
                    .ok();

                if tasks.is_empty() {
                    let empty_msg: Vec<u16> = "No tasks yet. Double-click to add one."
                        .encode_utf16()
                        .collect();
                    let rect = D2D_RECT_F {
                        left: pad_x,
                        top: y,
                        right: dip_w - pad_x,
                        bottom: dip_h - 20.0,
                    };
                    dc.DrawText(
                        &empty_msg,
                        &task_fmt,
                        &rect,
                        &muted_brush,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                }

                for task in &tasks {
                    if y > dip_h - 28.0 {
                        break;
                    }

                    let text_left = pad_x + 22.0;
                    let text_max_w = (dip_w - pad_x - text_left).max(40.0);
                    let w_title: Vec<u16> = task.title.encode_utf16().collect();

                    let layout = ctx
                        .dwrite_factory
                        .CreateTextLayout(&w_title, &task_fmt, text_max_w, 200.0)
                        .ok();

                    let row_h = if let Some(ref l) = layout {
                        if task.completed {
                            let _ = l.SetStrikethrough(
                                true,
                                DWRITE_TEXT_RANGE {
                                    startPosition: 0,
                                    length: w_title.len() as u32,
                                },
                            );
                        }
                        let mut metrics = DWRITE_TEXT_METRICS::default();
                        if l.GetMetrics(&mut metrics).is_ok() {
                            metrics.height.max(font_size * 1.35)
                        } else {
                            font_size * 1.4
                        }
                    } else {
                        font_size * 1.4
                    };

                    let anim_p = self.anims.progress(task.id);
                    let bullet_cx = pad_x + 7.0;
                    let bullet_cy = y + (font_size * 0.68);
                    let bullet_r = if anim_p < 1.0 {
                        4.2 + 2.2 * (1.0 - (anim_p * 2.0 - 1.0).abs())
                    } else {
                        4.2
                    };
                    let ellipse = D2D1_ELLIPSE {
                        point: D2D_POINT_2F {
                            x: bullet_cx,
                            y: bullet_cy,
                        },
                        radiusX: bullet_r,
                        radiusY: bullet_r,
                    };

                    if task.completed {
                        dc.FillEllipse(&ellipse, &accent_brush);
                    } else {
                        let b_brush = match task.priority {
                            Priority::High => rt
                                .CreateSolidColorBrush(
                                    &D2D1_COLOR_F {
                                        r: 1.0,
                                        g: 0.27,
                                        b: 0.23,
                                        a: 0.95,
                                    },
                                    None,
                                )
                                .ok(),
                            Priority::Medium => rt
                                .CreateSolidColorBrush(
                                    &D2D1_COLOR_F {
                                        r: 1.0,
                                        g: 0.62,
                                        b: 0.04,
                                        a: 0.95,
                                    },
                                    None,
                                )
                                .ok(),
                            Priority::Low => rt
                                .CreateSolidColorBrush(
                                    &D2D1_COLOR_F {
                                        r: 0.19,
                                        g: 0.82,
                                        b: 0.35,
                                        a: 0.95,
                                    },
                                    None,
                                )
                                .ok(),
                            Priority::None => None,
                        };
                        if let Some(ref pb) = b_brush {
                            dc.FillEllipse(&ellipse, pb);
                        } else {
                            dc.DrawEllipse(&ellipse, &primary_brush, 1.5, None);
                        }
                    }

                    self.bullets.push(HitBullet {
                        rect: D2D_RECT_F {
                            left: pad_x - 6.0,
                            top: y - 4.0,
                            right: pad_x + 20.0,
                            bottom: y + row_h + 4.0,
                        },
                        task_id: task.id,
                        subtask_id: None,
                    });

                    let brush = if task.completed {
                        &done_brush
                    } else {
                        &primary_brush
                    };
                    if let Some(ref l) = layout {
                        dc.DrawTextLayout(
                            D2D_POINT_2F { x: text_left, y },
                            l,
                            brush,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        );
                    }

                    y += row_h + 7.0;

                    if let Some(ref sfmt) = sub_fmt {
                        for sub in &task.subtasks {
                            if y > dip_h - 24.0 {
                                break;
                            }
                            let sub_left = text_left + 16.0;
                            let sub_w = (dip_w - pad_x - sub_left).max(40.0);
                            let w_sub: Vec<u16> = sub.title.encode_utf16().collect();
                            if let Ok(sl) = ctx
                                .dwrite_factory
                                .CreateTextLayout(&w_sub, sfmt, sub_w, 100.0)
                            {
                                if sub.completed {
                                    let _ = sl.SetStrikethrough(
                                        true,
                                        DWRITE_TEXT_RANGE {
                                            startPosition: 0,
                                            length: w_sub.len() as u32,
                                        },
                                    );
                                }
                                let sub_cx = text_left + 5.0;
                                let sub_cy = y + ((font_size - 1.5) * 0.68);
                                let sub_ell = D2D1_ELLIPSE {
                                    point: D2D_POINT_2F {
                                        x: sub_cx,
                                        y: sub_cy,
                                    },
                                    radiusX: 2.8,
                                    radiusY: 2.8,
                                };
                                if sub.completed {
                                    dc.FillEllipse(&sub_ell, &accent_brush);
                                } else {
                                    dc.DrawEllipse(&sub_ell, &muted_brush, 1.2, None);
                                }

                                self.bullets.push(HitBullet {
                                    rect: D2D_RECT_F {
                                        left: text_left - 4.0,
                                        top: y - 3.0,
                                        right: text_left + 14.0,
                                        bottom: y + (font_size * 1.3) + 3.0,
                                    },
                                    task_id: task.id,
                                    subtask_id: Some(sub.id),
                                });

                                let sb = if sub.completed {
                                    &done_brush
                                } else {
                                    &muted_brush
                                };
                                dc.DrawTextLayout(
                                    D2D_POINT_2F { x: sub_left, y },
                                    &sl,
                                    sb,
                                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                                );
                                y += font_size * 1.35 + 3.0;
                            }
                        }
                    }
                }
            }

            if let Err(e) = dc.EndDraw(None, None) {
                logger::log_warn(&format!("D2D EndDraw error: {e}"));
                self.d2d = None;
                return;
            }
        }

        if let Err(e) = ctx.present() {
            logger::log_warn(&format!("SwapChain present error: {e}"));
            self.d2d = None;
        }
        static TRIMMED_ONCE: std::sync::atomic::AtomicBool =
            std::sync::atomic::AtomicBool::new(false);
        if !TRIMMED_ONCE.swap(true, std::sync::atomic::Ordering::Relaxed) {
            unsafe {
                let _ = windows::Win32::System::Threading::SetProcessWorkingSetSize(
                    windows::Win32::System::Threading::GetCurrentProcess(),
                    usize::MAX,
                    usize::MAX,
                );
            }
        }
    }

    fn hit_test_bullet(&self, hwnd: HWND, x: i32, y: i32) -> Option<(u64, Option<u64>)> {
        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
        let scale = dpi / 96.0;
        let dx = x as f32 / scale;
        let dy = y as f32 / scale;
        for b in &self.bullets {
            if dx >= b.rect.left && dx <= b.rect.right && dy >= b.rect.top && dy <= b.rect.bottom {
                return Some((b.task_id, b.subtask_id));
            }
        }
        None
    }
}

fn apply_current_backdrop(hwnd: HWND, state: &Rc<RefCell<AppState>>) -> BackdropKind {
    let mut rc = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut rc);
    }
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
    let scale = dpi / 96.0;
    let st = state.borrow();
    let w = (rc.right - rc.left).max(1);
    let h = (rc.bottom - rc.top).max(1);
    let r_px = (st.settings.corner_radius * scale).round() as i32;
    glass::apply_backdrop(hwnd, st.is_dark_mode, st.settings.blur_strength, w, h, r_px)
}

fn create_grain_brush(dc: &ID2D1DeviceContext) -> Option<ID2D1BitmapBrush> {
    let Ok(rt) = dc.cast::<ID2D1RenderTarget>() else {
        return None;
    };
    const SIZE: u32 = 64;
    let mut pixels = vec![0u8; (SIZE * SIZE * 4) as usize];
    let mut seed: u32 = 0x1234_5678;
    for chunk in pixels.as_chunks_mut::<4>().0 {
        // Fast deterministic xorshift32 with premultiplied alpha
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let v = (seed & 0xFF) as u16;
        let a = ((seed >> 8) & 0x05) as u16; // ultra-subtle ~2% max opacity
        let premul = ((v * a) / 255) as u8;
        chunk[0] = premul;
        chunk[1] = premul;
        chunk[2] = premul;
        chunk[3] = a as u8;
    }

    let bmp_props = D2D1_BITMAP_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
    };

    unsafe {
        let bmp = rt
            .CreateBitmap(
                D2D_SIZE_U {
                    width: SIZE,
                    height: SIZE,
                },
                Some(pixels.as_ptr() as *const _),
                SIZE * 4,
                &bmp_props,
            )
            .ok()?;

        let brush_props = D2D1_BITMAP_BRUSH_PROPERTIES {
            extendModeX: D2D1_EXTEND_MODE_WRAP,
            extendModeY: D2D1_EXTEND_MODE_WRAP,
            interpolationMode:
                windows::Win32::Graphics::Direct2D::D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
        };
        rt.CreateBitmapBrush(&bmp, Some(&brush_props), None).ok()
    }
}

fn format_today_header() -> String {
    use windows::Win32::Globalization::{GetDateFormatEx, DATE_LONGDATE};
    let mut buf = [0u16; 128];
    let len = unsafe {
        GetDateFormatEx(
            PCWSTR::null(),
            DATE_LONGDATE,
            None,
            PCWSTR::null(),
            Some(&mut buf),
            None,
        )
    };
    if len > 1 {
        String::from_utf16_lossy(&buf[..(len as usize - 1)])
    } else {
        "Today".to_string()
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CREATE {
        let cs = &*(lparam.0 as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        return LRESULT(0);
    }

    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WidgetController;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let ctrl = &mut *ptr;

    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            ctrl.render(hwnd);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_SIZE => {
            let w = (lparam.0 & 0xFFFF) as u32;
            let h = ((lparam.0 >> 16) & 0xFFFF) as u32;
            let dpi = GetDpiForWindow(hwnd).max(96) as f32;
            if let Some(ref mut ctx) = ctrl.d2d {
                let _ = ctx.resize(w, h, dpi);
            }
            ctrl.backdrop = apply_current_backdrop(hwnd, &ctrl.state);
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_SETTINGCHANGE => {
            ctrl.state.borrow_mut().refresh_theme(true);
            ctrl.backdrop = apply_current_backdrop(hwnd, &ctrl.state);
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == ANIM_TIMER_ID {
                let _ = ctrl.anims.tick(hwnd);
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let suggested = &*(lparam.0 as *const RECT);
            let _ = SetWindowPos(
                hwnd,
                None,
                suggested.left,
                suggested.top,
                suggested.right - suggested.left,
                suggested.bottom - suggested.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            let dpi = (wparam.0 & 0xFFFF) as f32;
            if let Some(ref mut ctx) = ctrl.d2d {
                let _ = ctx.resize(
                    (suggested.right - suggested.left).max(1) as u32,
                    (suggested.bottom - suggested.top).max(1) as u32,
                    dpi,
                );
            }
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            let mut st = ctrl.state.borrow_mut();
            let (cx, cy, cw, ch) = desktop_layer::clamp_to_monitor(
                st.settings.x,
                st.settings.y,
                st.settings.width,
                st.settings.height,
                st.settings.monitor_name.as_deref(),
            );
            st.settings.x = cx;
            st.settings.y = cy;
            st.settings.width = cw;
            st.settings.height = ch;
            drop(st);
            let _ = SetWindowPos(hwnd, None, cx, cy, cw, ch, SWP_NOZORDER | SWP_NOACTIVATE);
            LRESULT(0)
        }
        WM_WINDOWPOSCHANGING => {
            if !desktop_layer::is_allowing_z_change() {
                let wp = &mut *(lparam.0 as *mut WINDOWPOS);
                wp.hwndInsertAfter = HWND_BOTTOM;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_NCHITTEST => {
            let pt_screen = POINT {
                x: (lparam.0 & 0xFFFF) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
            };
            let mut pt = pt_screen;
            let _ = ScreenToClient(hwnd, &mut pt);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            if pt.x >= rc.right - 18 && pt.y >= rc.bottom - 18 {
                return LRESULT(HTBOTTOMRIGHT as isize);
            }
            LRESULT(HTCLIENT as isize)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            if let Some((task_id, sub_id)) = ctrl.hit_test_bullet(hwnd, x, y) {
                let mut st = ctrl.state.borrow_mut();
                let changed = if let Some(sid) = sub_id {
                    st.store.toggle_subtask(task_id, sid)
                } else {
                    st.store.toggle_task(task_id)
                };
                if changed {
                    st.save_tasks();
                    drop(st);
                    ctrl.anims.trigger_task(hwnd, task_id);
                } else {
                    drop(st);
                }
                let _ = InvalidateRect(hwnd, None, false);
                return LRESULT(0);
            }
            ctrl.drag_pending = true;
            ctrl.drag_start = POINT { x, y };
            let mut tme = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut tme);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if ctrl.drag_pending && (wparam.0 & 1) != 0 {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                if (x - ctrl.drag_start.x).abs() > 4 || (y - ctrl.drag_start.y).abs() > 4 {
                    ctrl.drag_pending = false;
                    let _ = ReleaseCapture();
                    let _ = SendMessageW(
                        hwnd,
                        WM_SYSCOMMAND,
                        WPARAM((SC_MOVE | 2) as usize),
                        LPARAM(0),
                    );
                }
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            ctrl.drag_pending = false;
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            ctrl.drag_pending = false;
            let _ = PostMessageW(hwnd, WM_APP_OPEN_EDITOR, WPARAM(0), LPARAM(0));
            LRESULT(0)
        }
        WM_APP_OPEN_EDITOR => {
            editor_window::open_editor(Rc::clone(&ctrl.state));
            LRESULT(0)
        }
        WM_HOTKEY => {
            if wparam.0 as i32 == hotkey::HOTKEY_OPEN_EDITOR_ID {
                editor_window::open_editor(Rc::clone(&ctrl.state));
            }
            LRESULT(0)
        }
        WM_APP_TRAY => {
            let sub_msg = (lparam.0 & 0xFFFF) as u32;
            if sub_msg == WM_RBUTTONUP {
                let st = ctrl.state.borrow();
                tray::show_tray_menu(
                    hwnd,
                    st.settings.visible,
                    st.settings.click_through,
                    st.settings.theme,
                    st.settings.autostart,
                );
            } else if sub_msg == WM_LBUTTONDBLCLK || sub_msg == WM_LBUTTONUP {
                editor_window::open_editor(Rc::clone(&ctrl.state));
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let cmd = wparam.0 & 0xFFFF;
            match cmd {
                tray::IDM_EDIT => {
                    editor_window::open_editor(Rc::clone(&ctrl.state));
                }
                tray::IDM_TOGGLE_VISIBLE => {
                    let mut st = ctrl.state.borrow_mut();
                    st.settings.visible = !st.settings.visible;
                    let vis = st.settings.visible;
                    st.save_settings();
                    drop(st);
                    let _ = ShowWindow(hwnd, if vis { SW_SHOWNOACTIVATE } else { SW_HIDE });
                    if vis {
                        desktop_layer::sync_z_order_with_foreground();
                    }
                }
                tray::IDM_CLICK_THROUGH => {
                    let mut st = ctrl.state.borrow_mut();
                    st.settings.click_through = !st.settings.click_through;
                    let ct = st.settings.click_through;
                    st.save_settings();
                    drop(st);
                    let mut ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                    if ct {
                        ex |= WS_EX_TRANSPARENT.0 as isize;
                    } else {
                        ex &= !(WS_EX_TRANSPARENT.0 as isize);
                    }
                    SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex);
                }
                tray::IDM_THEME_AUTO | tray::IDM_THEME_LIGHT | tray::IDM_THEME_DARK => {
                    let mode = match cmd {
                        tray::IDM_THEME_LIGHT => ThemeMode::Light,
                        tray::IDM_THEME_DARK => ThemeMode::Dark,
                        _ => ThemeMode::Auto,
                    };
                    let mut st = ctrl.state.borrow_mut();
                    st.settings.theme = mode;
                    st.refresh_theme(true);
                    st.save_settings();
                    drop(st);
                    ctrl.backdrop = apply_current_backdrop(hwnd, &ctrl.state);
                    let _ = InvalidateRect(hwnd, None, false);
                }
                tray::IDM_AUTOSTART => {
                    let mut st = ctrl.state.borrow_mut();
                    let next = !st.settings.autostart;
                    if autostart::set_enabled(next) {
                        st.settings.autostart = next;
                        st.save_settings();
                    }
                }
                tray::IDM_OPEN_DATA => {
                    let dir = ctrl.state.borrow().data_dir.clone();
                    tray::open_path_with_shell(&dir);
                }
                tray::IDM_OPEN_SETTINGS => {
                    let path = storage::settings_path(&ctrl.state.borrow().data_dir);
                    tray::open_path_with_shell(&path);
                }
                tray::IDM_QUIT => {
                    let _ = DestroyWindow(hwnd);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_POWERBROADCAST => {
            // Re-apply backdrop & z-order on sleep/resume
            ctrl.state.borrow_mut().refresh_theme(false);
            ctrl.backdrop = apply_current_backdrop(hwnd, &ctrl.state);
            desktop_layer::sync_z_order_with_foreground();
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(1)
        }
        WM_APP_RELOAD_DATA => {
            let mut st = ctrl.state.borrow_mut();
            let recent_self = st
                .last_self_write
                .is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(450));
            if !recent_self {
                let doc = storage::load_tasks(&st.data_dir);
                let settings = storage::load_settings(&st.data_dir);
                st.store.replace_from_external(doc);
                st.settings = settings;
                let editor = st.editor_hwnd;
                drop(st);
                let _ = InvalidateRect(hwnd, None, false);
                if !editor.0.is_null() {
                    let _ = InvalidateRect(editor, None, false);
                }
            }
            LRESULT(0)
        }
        WM_EXITSIZEMOVE => {
            let mut rc = RECT::default();
            if GetWindowRect(hwnd, &mut rc).is_ok() {
                let mon = desktop_layer::current_monitor_name(hwnd);
                let mut st = ctrl.state.borrow_mut();
                st.settings.x = rc.left;
                st.settings.y = rc.top;
                st.settings.width = rc.right - rc.left;
                st.settings.height = rc.bottom - rc.top;
                st.settings.monitor_name = mon;
                st.settings.clamp();
                st.refresh_theme(false);
                st.save_settings();
            }
            ctrl.backdrop = apply_current_backdrop(hwnd, &ctrl.state);
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_DESTROY => {
            hotkey::unregister(hwnd);
            tray::remove_tray_icon(hwnd);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(ptr));
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => {
            if msg == ctrl.taskbar_created_msg && ctrl.taskbar_created_msg != 0 {
                tray::add_tray_icon(hwnd);
                desktop_layer::sync_z_order_with_foreground();
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }
}

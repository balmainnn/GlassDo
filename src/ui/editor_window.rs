use std::cell::RefCell;
use std::rc::Rc;

use windows::core::{w, Interface, PCWSTR};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_COLOR_F, D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1RenderTarget,
    D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_HWND_RENDER_TARGET_PROPERTIES, D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL, DWRITE_TEXT_RANGE,
    DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateSolidBrush, DeleteObject, EndPaint, InvalidateRect, SetBkColor,
    SetTextColor, HBRUSH, HFONT, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, VK_CONTROL, VK_DELETE, VK_DOWN, VK_ESCAPE,
    VK_F2, VK_MENU, VK_RETURN, VK_SPACE, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect,
    GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW, LoadCursorW, MoveWindow,
    RegisterClassExW, SendMessageW, SetForegroundWindow, SetWindowLongPtrW, SetWindowTextW,
    ShowWindow, CREATESTRUCTW, CS_DBLCLKS, ES_AUTOHSCROLL, GWLP_USERDATA, GWLP_WNDPROC, HMENU,
    IDC_ARROW, SW_SHOW, WM_CHAR, WM_CLOSE, WM_CREATE, WM_CTLCOLOREDIT, WM_DESTROY, WM_DPICHANGED,
    WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_PAINT, WM_SETFONT, WM_SIZE, WNDCLASSEXW, WS_CAPTION, WS_CHILD,
    WS_EX_CLIENTEDGE, WS_OVERLAPPED, WS_SYSMENU, WS_THICKFRAME, WS_VISIBLE,
};

use crate::app::AppState;
use crate::model::task::Priority;
use crate::platform::logger;

const INPUT_BAR_H: f32 = 54.0;
const ROW_H: f32 = 38.0;
const SUB_H: f32 = 28.0;

#[derive(Clone)]
enum HitAction {
    ToggleTask(u64),
    ToggleSubtask(u64, u64),
    CyclePriority(u64),
    AddSubtask(u64),
    DeleteTask(u64),
    DeleteSubtask(u64, u64),
    SelectTask(usize, u64),
}

#[derive(Clone)]
struct HitZone {
    rect: D2D_RECT_F,
    action: HitAction,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum InlineMode {
    EditTask(u64),
    AddSubtask(u64),
}

struct EditorController {
    state: Rc<RefCell<AppState>>,
    d2d_factory: ID2D1Factory,
    dwrite_factory: IDWriteFactory,
    rt: Option<ID2D1HwndRenderTarget>,
    add_edit: HWND,
    inline_edit: Option<HWND>,
    inline_mode: Option<InlineMode>,
    orig_add_proc: isize,
    orig_inline_proc: isize,
    edit_font: HFONT,
    edit_bg_brush: HBRUSH,
    new_priority: Priority,
    selected_task_id: Option<u64>,
    scroll_y: f32,
    hits: Vec<HitZone>,
    task_tops: Vec<(usize, f32, f32)>,
    drag_from_idx: Option<usize>,
    drag_start_y: f32,
    drag_cur_y: f32,
    dragging: bool,
    new_prio_rect: D2D_RECT_F,
    add_btn_rect: D2D_RECT_F,
    undo_btn_rect: D2D_RECT_F,
    redo_btn_rect: D2D_RECT_F,
}

pub fn open_editor(state: Rc<RefCell<AppState>>) {
    let existing = state.borrow().editor_hwnd;
    if !existing.0.is_null() {
        unsafe {
            let _ = ShowWindow(existing, SW_SHOW);
            let _ = SetForegroundWindow(existing);
        }
        return;
    }

    let Ok(hinstance) = (unsafe { GetModuleHandleW(None) }) else {
        return;
    };
    let class_name = w!("GlassDoEditorClass");
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_DBLCLKS,
        lpfnWndProc: Some(editor_wnd_proc),
        hInstance: hinstance.into(),
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
        lpszClassName: class_name,
        ..Default::default()
    };
    unsafe { RegisterClassExW(&wc) };

    let d2d_factory: ID2D1Factory =
        match unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) } {
            Ok(f) => f,
            Err(e) => {
                logger::log_error(&format!("Editor D2D factory error: {e}"));
                return;
            }
        };
    let dwrite_factory: IDWriteFactory =
        match unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) } {
            Ok(f) => f,
            Err(e) => {
                logger::log_error(&format!("Editor DWrite factory error: {e}"));
                return;
            }
        };

    let (wx, wy, ww, dark) = {
        let st = state.borrow();
        (
            st.settings.x,
            st.settings.y,
            st.settings.width,
            st.is_dark_mode,
        )
    };
    let ew = 480;
    let eh = 560;
    let ex = wx + (ww - ew) / 2;
    let ey = (wy + 40).max(40);

    let bg_color_ref = if dark { 0x00241E1C } else { 0x00F8F5F3 };
    let edit_bg_brush =
        unsafe { CreateSolidBrush(windows::Win32::Foundation::COLORREF(bg_color_ref)) };
    let edit_font =
        unsafe { CreateFontW(-15, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, w!("Segoe UI")) };

    let ctrl = Box::new(EditorController {
        state: Rc::clone(&state),
        d2d_factory,
        dwrite_factory,
        rt: None,
        add_edit: HWND::default(),
        inline_edit: None,
        inline_mode: None,
        orig_add_proc: 0,
        orig_inline_proc: 0,
        edit_font,
        edit_bg_brush,
        new_priority: Priority::None,
        selected_task_id: None,
        scroll_y: 0.0,
        hits: Vec::new(),
        task_tops: Vec::new(),
        drag_from_idx: None,
        drag_start_y: 0.0,
        drag_cur_y: 0.0,
        dragging: false,
        new_prio_rect: D2D_RECT_F::default(),
        add_btn_rect: D2D_RECT_F::default(),
        undo_btn_rect: D2D_RECT_F::default(),
        redo_btn_rect: D2D_RECT_F::default(),
    });
    let ptr = Box::into_raw(ctrl);

    let Ok(hwnd) = (unsafe {
        CreateWindowExW(
            Default::default(),
            class_name,
            w!("GlassDo — Edit Tasks"),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_THICKFRAME,
            ex,
            ey,
            ew,
            eh,
            None,
            HMENU::default(),
            hinstance,
            Some(ptr as *const _),
        )
    }) else {
        unsafe { drop(Box::from_raw(ptr)) };
        return;
    };

    unsafe {
        let dark_val = BOOL(if dark { 1 } else { 0 });
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark_val as *const _ as *const _,
            std::mem::size_of::<BOOL>() as u32,
        );
    }

    state.borrow_mut().editor_hwnd = hwnd;

    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let ctrl_ref = &*ptr;
        if !ctrl_ref.add_edit.0.is_null() {
            let _ = SetFocus(ctrl_ref.add_edit);
        }
    }
}

impl EditorController {
    fn notify_widget(&self) {
        let widget = self.state.borrow().widget_hwnd;
        if !widget.0.is_null() {
            unsafe {
                let _ = InvalidateRect(widget, None, false);
            }
        }
    }

    fn layout_add_edit(&self, hwnd: HWND) {
        if self.add_edit.0.is_null() {
            return;
        }
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(hwnd, &mut rc);
        }
        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
        let scale = dpi / 96.0;
        let x = (16.0 * scale) as i32;
        let y = (14.0 * scale) as i32;
        let w = ((rc.right - rc.left) - (136.0 * scale) as i32).max(120);
        let h = (28.0 * scale) as i32;
        unsafe {
            let _ = MoveWindow(self.add_edit, x, y, w, h, true);
        }
    }

    fn ensure_rt(&mut self, hwnd: HWND) {
        if self.rt.is_some() {
            return;
        }
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(hwnd, &mut rc);
        }
        let size = D2D_SIZE_U {
            width: (rc.right - rc.left).max(1) as u32,
            height: (rc.bottom - rc.top).max(1) as u32,
        };
        let props = D2D1_RENDER_TARGET_PROPERTIES::default();
        let hwnd_props = D2D1_HWND_RENDER_TARGET_PROPERTIES {
            hwnd,
            pixelSize: size,
            presentOptions: D2D1_PRESENT_OPTIONS_NONE,
        };
        if let Ok(rt) = unsafe { self.d2d_factory.CreateHwndRenderTarget(&props, &hwnd_props) } {
            let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
            unsafe { rt.SetDpi(dpi, dpi) };
            self.rt = Some(rt);
        }
    }

    fn create_fmt(&self, size: f32, bold: bool) -> windows::core::Result<IDWriteTextFormat> {
        let w = if bold {
            DWRITE_FONT_WEIGHT_SEMI_BOLD
        } else {
            DWRITE_FONT_WEIGHT_NORMAL
        };
        let fam: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
        let loc: Vec<u16> = "en-US\0".encode_utf16().collect();
        let fmt = unsafe {
            self.dwrite_factory.CreateTextFormat(
                PCWSTR(fam.as_ptr()),
                None,
                w,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                PCWSTR(loc.as_ptr()),
            )?
        };
        unsafe {
            let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
        }
        Ok(fmt)
    }

    fn render(&mut self, hwnd: HWND) {
        self.ensure_rt(hwnd);
        let Some(rt_hwnd) = self.rt.clone() else {
            return;
        };
        let Ok(rt) = rt_hwnd.cast::<ID2D1RenderTarget>() else {
            return;
        };

        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(hwnd, &mut rc);
        }
        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
        let scale = dpi / 96.0;
        let dip_w = (rc.right - rc.left) as f32 / scale;
        let dip_h = (rc.bottom - rc.top) as f32 / scale;

        let (dark, tasks, can_undo, can_redo, accent_rgb) = {
            let st = self.state.borrow();
            (
                st.is_dark_mode,
                st.store.tasks().to_vec(),
                st.store.can_undo(),
                st.store.can_redo(),
                st.settings.accent_rgb(),
            )
        };

        self.hits.clear();
        self.task_tops.clear();

        let bg = if dark {
            D2D1_COLOR_F {
                r: 0.11,
                g: 0.12,
                b: 0.14,
                a: 1.0,
            }
        } else {
            D2D1_COLOR_F {
                r: 0.95,
                g: 0.96,
                b: 0.98,
                a: 1.0,
            }
        };
        let card = if dark {
            D2D1_COLOR_F {
                r: 0.16,
                g: 0.17,
                b: 0.20,
                a: 1.0,
            }
        } else {
            D2D1_COLOR_F {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            }
        };
        let fg = if dark {
            D2D1_COLOR_F {
                r: 0.95,
                g: 0.96,
                b: 0.98,
                a: 1.0,
            }
        } else {
            D2D1_COLOR_F {
                r: 0.10,
                g: 0.12,
                b: 0.15,
                a: 1.0,
            }
        };
        let muted = if dark {
            D2D1_COLOR_F {
                r: 0.65,
                g: 0.68,
                b: 0.74,
                a: 1.0,
            }
        } else {
            D2D1_COLOR_F {
                r: 0.42,
                g: 0.45,
                b: 0.52,
                a: 1.0,
            }
        };
        let accent = D2D1_COLOR_F {
            r: accent_rgb.0 as f32 / 255.0,
            g: accent_rgb.1 as f32 / 255.0,
            b: accent_rgb.2 as f32 / 255.0,
            a: 1.0,
        };

        unsafe {
            rt.BeginDraw();
            rt.Clear(Some(&bg));

            let card_br = rt.CreateSolidColorBrush(&card, None).unwrap();
            let fg_br = rt.CreateSolidColorBrush(&fg, None).unwrap();
            let muted_br = rt.CreateSolidColorBrush(&muted, None).unwrap();
            let accent_br = rt.CreateSolidColorBrush(&accent, None).unwrap();
            let sel_br = rt
                .CreateSolidColorBrush(
                    &D2D1_COLOR_F {
                        r: accent.r,
                        g: accent.g,
                        b: accent.b,
                        a: 0.18,
                    },
                    None,
                )
                .unwrap();

            // Top bar controls next to add_edit
            self.new_prio_rect = D2D_RECT_F {
                left: dip_w - 110.0,
                top: 14.0,
                right: dip_w - 76.0,
                bottom: 42.0,
            };
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: self.new_prio_rect,
                    radiusX: 6.0,
                    radiusY: 6.0,
                },
                &card_br,
            );
            let prio_col = priority_color(self.new_priority, fg);
            if let Ok(pbr) = rt.CreateSolidColorBrush(&prio_col, None) {
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: D2D_POINT_2F {
                            x: (self.new_prio_rect.left + self.new_prio_rect.right) * 0.5,
                            y: 28.0,
                        },
                        radiusX: 5.5,
                        radiusY: 5.5,
                    },
                    &pbr,
                );
            }

            self.add_btn_rect = D2D_RECT_F {
                left: dip_w - 68.0,
                top: 14.0,
                right: dip_w - 16.0,
                bottom: 42.0,
            };
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: self.add_btn_rect,
                    radiusX: 6.0,
                    radiusY: 6.0,
                },
                &accent_br,
            );
            if let Ok(fmt) = self.create_fmt(13.0, true) {
                let w_add: Vec<u16> = "Add".encode_utf16().collect();
                let white_br = rt
                    .CreateSolidColorBrush(
                        &D2D1_COLOR_F {
                            r: 1.0,
                            g: 1.0,
                            b: 1.0,
                            a: 1.0,
                        },
                        None,
                    )
                    .unwrap();
                rt.DrawText(
                    &w_add,
                    &fmt,
                    &D2D_RECT_F {
                        left: self.add_btn_rect.left + 13.0,
                        top: 19.0,
                        right: self.add_btn_rect.right,
                        bottom: 40.0,
                    },
                    &white_br,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }

            // Footer bar (Undo / Redo / Hints)
            let footer_y = dip_h - 36.0;
            self.undo_btn_rect = D2D_RECT_F {
                left: 16.0,
                top: footer_y,
                right: 76.0,
                bottom: dip_h - 10.0,
            };
            self.redo_btn_rect = D2D_RECT_F {
                left: 84.0,
                top: footer_y,
                right: 144.0,
                bottom: dip_h - 10.0,
            };
            if let Ok(fmt) = self.create_fmt(12.0, false) {
                let u_txt: Vec<u16> = "Undo".encode_utf16().collect();
                let r_txt: Vec<u16> = "Redo".encode_utf16().collect();
                let h_txt: Vec<u16> = "Drag to reorder • F2 edit • Del remove • Esc close"
                    .encode_utf16()
                    .collect();
                rt.DrawText(
                    &u_txt,
                    &fmt,
                    &D2D_RECT_F {
                        left: 26.0,
                        top: footer_y + 4.0,
                        right: 76.0,
                        bottom: dip_h - 10.0,
                    },
                    if can_undo { &fg_br } else { &muted_br },
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
                rt.DrawText(
                    &r_txt,
                    &fmt,
                    &D2D_RECT_F {
                        left: 94.0,
                        top: footer_y + 4.0,
                        right: 144.0,
                        bottom: dip_h - 10.0,
                    },
                    if can_redo { &fg_br } else { &muted_br },
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
                rt.DrawText(
                    &h_txt,
                    &fmt,
                    &D2D_RECT_F {
                        left: 158.0,
                        top: footer_y + 4.0,
                        right: dip_w - 14.0,
                        bottom: dip_h - 10.0,
                    },
                    &muted_br,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }

            // Task list clipped between INPUT_BAR_H and footer_y
            rt.PushAxisAlignedClip(
                &D2D_RECT_F {
                    left: 0.0,
                    top: INPUT_BAR_H,
                    right: dip_w,
                    bottom: footer_y - 4.0,
                },
                windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );

            let fmt_task = self.create_fmt(13.5, false).ok();
            let fmt_sub = self.create_fmt(12.0, false).ok();
            let mut y = INPUT_BAR_H + 6.0 - self.scroll_y;

            for (idx, task) in tasks.iter().enumerate() {
                let row_top = y;
                let row_rect = D2D_RECT_F {
                    left: 14.0,
                    top: y,
                    right: dip_w - 14.0,
                    bottom: y + ROW_H - 4.0,
                };
                let is_sel = self.selected_task_id == Some(task.id);
                rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: row_rect,
                        radiusX: 8.0,
                        radiusY: 8.0,
                    },
                    if is_sel { &sel_br } else { &card_br },
                );

                // Select hit zone
                self.hits.push(HitZone {
                    rect: row_rect,
                    action: HitAction::SelectTask(idx, task.id),
                });

                // Check circle
                let chk_cx = 36.0;
                let chk_cy = y + (ROW_H - 4.0) * 0.5;
                let chk_ell = D2D1_ELLIPSE {
                    point: D2D_POINT_2F {
                        x: chk_cx,
                        y: chk_cy,
                    },
                    radiusX: 6.5,
                    radiusY: 6.5,
                };
                if task.completed {
                    rt.FillEllipse(&chk_ell, &accent_br);
                } else {
                    rt.DrawEllipse(&chk_ell, &muted_br, 1.5, None);
                }
                self.hits.push(HitZone {
                    rect: D2D_RECT_F {
                        left: 22.0,
                        top: y,
                        right: 48.0,
                        bottom: y + ROW_H - 4.0,
                    },
                    action: HitAction::ToggleTask(task.id),
                });

                // Priority dot
                let p_cx = 58.0;
                let p_col = priority_color(task.priority, muted);
                if let Ok(pbr) = rt.CreateSolidColorBrush(&p_col, None) {
                    rt.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: D2D_POINT_2F { x: p_cx, y: chk_cy },
                            radiusX: 4.0,
                            radiusY: 4.0,
                        },
                        &pbr,
                    );
                }
                self.hits.push(HitZone {
                    rect: D2D_RECT_F {
                        left: 48.0,
                        top: y,
                        right: 68.0,
                        bottom: y + ROW_H - 4.0,
                    },
                    action: HitAction::CyclePriority(task.id),
                });

                // Title
                if let Some(ref fmt) = fmt_task {
                    let wt: Vec<u16> = task.title.encode_utf16().collect();
                    if let Ok(tl) = self.dwrite_factory.CreateTextLayout(
                        &wt,
                        fmt,
                        (dip_w - 150.0).max(60.0),
                        ROW_H,
                    ) {
                        if task.completed {
                            let _ = tl.SetStrikethrough(
                                true,
                                DWRITE_TEXT_RANGE {
                                    startPosition: 0,
                                    length: wt.len() as u32,
                                },
                            );
                        }
                        rt.DrawTextLayout(
                            D2D_POINT_2F {
                                x: 74.0,
                                y: y + 8.0,
                            },
                            &tl,
                            if task.completed { &muted_br } else { &fg_br },
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        );
                    }
                }

                // +Sub button
                let sub_btn = D2D_RECT_F {
                    left: dip_w - 72.0,
                    top: y + 4.0,
                    right: dip_w - 44.0,
                    bottom: y + ROW_H - 8.0,
                };
                if let Some(ref fmt) = fmt_sub {
                    let s_lbl: Vec<u16> = "+Sub".encode_utf16().collect();
                    rt.DrawText(
                        &s_lbl,
                        fmt,
                        &D2D_RECT_F {
                            left: sub_btn.left,
                            top: y + 9.0,
                            right: sub_btn.right,
                            bottom: sub_btn.bottom,
                        },
                        &muted_br,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                }
                self.hits.push(HitZone {
                    rect: sub_btn,
                    action: HitAction::AddSubtask(task.id),
                });

                // Delete button
                let del_btn = D2D_RECT_F {
                    left: dip_w - 40.0,
                    top: y + 4.0,
                    right: dip_w - 16.0,
                    bottom: y + ROW_H - 8.0,
                };
                if let Some(ref fmt) = fmt_task {
                    let x_lbl: Vec<u16> = "×".encode_utf16().collect();
                    rt.DrawText(
                        &x_lbl,
                        fmt,
                        &D2D_RECT_F {
                            left: del_btn.left + 6.0,
                            top: y + 7.0,
                            right: del_btn.right,
                            bottom: del_btn.bottom,
                        },
                        &muted_br,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                        DWRITE_MEASURING_MODE_NATURAL,
                    );
                }
                self.hits.push(HitZone {
                    rect: del_btn,
                    action: HitAction::DeleteTask(task.id),
                });

                y += ROW_H;

                for sub in &task.subtasks {
                    let s_cy = y + (SUB_H - 2.0) * 0.5;
                    let s_ell = D2D1_ELLIPSE {
                        point: D2D_POINT_2F { x: 54.0, y: s_cy },
                        radiusX: 4.5,
                        radiusY: 4.5,
                    };
                    if sub.completed {
                        rt.FillEllipse(&s_ell, &accent_br);
                    } else {
                        rt.DrawEllipse(&s_ell, &muted_br, 1.2, None);
                    }
                    self.hits.push(HitZone {
                        rect: D2D_RECT_F {
                            left: 44.0,
                            top: y,
                            right: 66.0,
                            bottom: y + SUB_H,
                        },
                        action: HitAction::ToggleSubtask(task.id, sub.id),
                    });

                    if let Some(ref fmt) = fmt_sub {
                        let ws: Vec<u16> = sub.title.encode_utf16().collect();
                        if let Ok(tl) = self.dwrite_factory.CreateTextLayout(
                            &ws,
                            fmt,
                            (dip_w - 130.0).max(50.0),
                            SUB_H,
                        ) {
                            if sub.completed {
                                let _ = tl.SetStrikethrough(
                                    true,
                                    DWRITE_TEXT_RANGE {
                                        startPosition: 0,
                                        length: ws.len() as u32,
                                    },
                                );
                            }
                            rt.DrawTextLayout(
                                D2D_POINT_2F {
                                    x: 68.0,
                                    y: y + 5.0,
                                },
                                &tl,
                                &muted_br,
                                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            );
                        }
                        let s_del = D2D_RECT_F {
                            left: dip_w - 40.0,
                            top: y,
                            right: dip_w - 16.0,
                            bottom: y + SUB_H,
                        };
                        let x_lbl: Vec<u16> = "×".encode_utf16().collect();
                        rt.DrawText(
                            &x_lbl,
                            fmt,
                            &D2D_RECT_F {
                                left: s_del.left + 6.0,
                                top: y + 5.0,
                                right: s_del.right,
                                bottom: s_del.bottom,
                            },
                            &muted_br,
                            D2D1_DRAW_TEXT_OPTIONS_CLIP,
                            DWRITE_MEASURING_MODE_NATURAL,
                        );
                        self.hits.push(HitZone {
                            rect: s_del,
                            action: HitAction::DeleteSubtask(task.id, sub.id),
                        });
                    }
                    y += SUB_H;
                }

                self.task_tops.push((idx, row_top, y));
            }

            if self.dragging {
                rt.DrawLine(
                    D2D_POINT_2F {
                        x: 16.0,
                        y: self.drag_cur_y,
                    },
                    D2D_POINT_2F {
                        x: dip_w - 16.0,
                        y: self.drag_cur_y,
                    },
                    &accent_br,
                    2.5,
                    None,
                );
            }

            rt.PopAxisAlignedClip();
            if rt.EndDraw(None, None).is_err() {
                self.rt = None;
            }
        }
    }

    fn commit_add_edit(&mut self, hwnd: HWND) {
        let text = read_hwnd_text(self.add_edit);
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            let mut st = self.state.borrow_mut();
            let id = st
                .store
                .add_task(trimmed.to_string(), self.new_priority, None);
            st.save_tasks();
            self.selected_task_id = Some(id);
            drop(st);
            unsafe {
                let _ = SetWindowTextW(self.add_edit, w!(""));
            }
            self.notify_widget();
            unsafe {
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
    }

    fn start_inline_edit(&mut self, hwnd: HWND, mode: InlineMode, initial: &str, y_dip: f32) {
        self.cancel_inline_edit();
        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
        let scale = dpi / 96.0;
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(hwnd, &mut rc);
        }
        let x = (70.0 * scale) as i32;
        let y = (y_dip * scale) as i32;
        let w = ((rc.right - rc.left) - (146.0 * scale) as i32).max(100);
        let h = (26.0 * scale) as i32;

        let Ok(hinst) = (unsafe { GetModuleHandleW(None) }) else {
            return;
        };
        let Ok(edit) = (unsafe {
            CreateWindowExW(
                WS_EX_CLIENTEDGE,
                w!("EDIT"),
                w!(""),
                WS_CHILD
                    | WS_VISIBLE
                    | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                x,
                y,
                w,
                h,
                hwnd,
                HMENU::default(),
                hinst,
                None,
            )
        }) else {
            return;
        };
        unsafe {
            SendMessageW(
                edit,
                WM_SETFONT,
                WPARAM(self.edit_font.0 as usize),
                LPARAM(1),
            );
            let winit: Vec<u16> = initial.encode_utf16().chain(std::iter::once(0)).collect();
            let _ = SetWindowTextW(edit, PCWSTR(winit.as_ptr()));
            let orig = SetWindowLongPtrW(
                edit,
                GWLP_WNDPROC,
                inline_edit_subclass as *const () as isize,
            );
            self.orig_inline_proc = orig;
            SetWindowLongPtrW(edit, GWLP_USERDATA, self as *mut _ as isize);
            let _ = SetFocus(edit);
        }
        self.inline_edit = Some(edit);
        self.inline_mode = Some(mode);
    }

    fn commit_inline_edit(&mut self, hwnd: HWND) {
        let Some(edit) = self.inline_edit else {
            return;
        };
        let Some(mode) = self.inline_mode else {
            return;
        };
        let text = read_hwnd_text(edit);
        self.cancel_inline_edit();
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            let mut st = self.state.borrow_mut();
            let changed = match mode {
                InlineMode::EditTask(id) => {
                    let (prio, due) = st
                        .store
                        .tasks()
                        .iter()
                        .find(|t| t.id == id)
                        .map(|t| (t.priority, t.due_date.clone()))
                        .unwrap_or((Priority::None, None));
                    st.store.update_task(id, trimmed.to_string(), prio, due)
                }
                InlineMode::AddSubtask(parent_id) => st
                    .store
                    .add_subtask(parent_id, trimmed.to_string())
                    .is_some(),
            };
            if changed {
                st.save_tasks();
            }
            drop(st);
            self.notify_widget();
            unsafe {
                let _ = InvalidateRect(hwnd, None, false);
            }
        }
    }

    fn cancel_inline_edit(&mut self) {
        if let Some(edit) = self.inline_edit.take() {
            unsafe {
                let _ = DestroyWindow(edit);
            }
        }
        self.inline_mode = None;
    }
}

fn priority_color(p: Priority, fallback: D2D1_COLOR_F) -> D2D1_COLOR_F {
    match p {
        Priority::High => D2D1_COLOR_F {
            r: 1.0,
            g: 0.27,
            b: 0.23,
            a: 1.0,
        },
        Priority::Medium => D2D1_COLOR_F {
            r: 1.0,
            g: 0.62,
            b: 0.04,
            a: 1.0,
        },
        Priority::Low => D2D1_COLOR_F {
            r: 0.19,
            g: 0.82,
            b: 0.35,
            a: 1.0,
        },
        Priority::None => D2D1_COLOR_F {
            r: fallback.r,
            g: fallback.g,
            b: fallback.b,
            a: 0.45,
        },
    }
}

fn next_priority(p: Priority) -> Priority {
    match p {
        Priority::None => Priority::Low,
        Priority::Low => Priority::Medium,
        Priority::Medium => Priority::High,
        Priority::High => Priority::None,
    }
}

fn read_hwnd_text(hwnd: HWND) -> String {
    let len = unsafe { GetWindowTextLengthW(hwnd) };
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; (len + 1) as usize];
    let copied = unsafe { GetWindowTextW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..copied.max(0) as usize])
}

fn in_rect(x: f32, y: f32, r: &D2D_RECT_F) -> bool {
    x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
}

unsafe extern "system" fn add_edit_subclass(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut EditorController;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let ctrl = &mut *ptr;
    let parent = windows::Win32::UI::WindowsAndMessaging::GetParent(hwnd).unwrap_or_default();

    if msg == WM_KEYDOWN {
        let vk = wparam.0 as u16;
        let ctrl_down = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
        if vk == VK_RETURN.0 {
            ctrl.commit_add_edit(parent);
            return LRESULT(0);
        }
        if vk == VK_ESCAPE.0 {
            let _ = DestroyWindow(parent);
            return LRESULT(0);
        }
        if ctrl_down && vk == b'Z' as u16 {
            let mut st = ctrl.state.borrow_mut();
            if st.store.undo() {
                st.save_tasks();
            }
            drop(st);
            ctrl.notify_widget();
            let _ = InvalidateRect(parent, None, false);
            return LRESULT(0);
        }
        if ctrl_down && vk == b'Y' as u16 {
            let mut st = ctrl.state.borrow_mut();
            if st.store.redo() {
                st.save_tasks();
            }
            drop(st);
            ctrl.notify_widget();
            let _ = InvalidateRect(parent, None, false);
            return LRESULT(0);
        }
    } else if msg == WM_CHAR
        && (wparam.0 == VK_RETURN.0 as usize || wparam.0 == VK_ESCAPE.0 as usize)
    {
        return LRESULT(0);
    }

    let orig: windows::Win32::UI::WindowsAndMessaging::WNDPROC =
        std::mem::transmute(ctrl.orig_add_proc);
    CallWindowProcW(orig, hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn inline_edit_subclass(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut EditorController;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let ctrl = &mut *ptr;
    let parent = windows::Win32::UI::WindowsAndMessaging::GetParent(hwnd).unwrap_or_default();
    let orig_proc = ctrl.orig_inline_proc;

    if msg == WM_KEYDOWN {
        let vk = wparam.0 as u16;
        if vk == VK_RETURN.0 {
            ctrl.commit_inline_edit(parent);
            return LRESULT(0);
        }
        if vk == VK_ESCAPE.0 {
            ctrl.cancel_inline_edit();
            let _ = InvalidateRect(parent, None, false);
            return LRESULT(0);
        }
    } else if msg == WM_CHAR
        && (wparam.0 == VK_RETURN.0 as usize || wparam.0 == VK_ESCAPE.0 as usize)
    {
        return LRESULT(0);
    }

    let orig: windows::Win32::UI::WindowsAndMessaging::WNDPROC = std::mem::transmute(orig_proc);
    CallWindowProcW(orig, hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn editor_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CREATE {
        let cs = &*(lparam.0 as *const CREATESTRUCTW);
        let ptr = cs.lpCreateParams as *mut EditorController;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);
        let ctrl = &mut *ptr;
        if let Ok(hinst) = GetModuleHandleW(None) {
            if let Ok(edit) = CreateWindowExW(
                WS_EX_CLIENTEDGE,
                w!("EDIT"),
                w!(""),
                WS_CHILD
                    | WS_VISIBLE
                    | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                16,
                14,
                320,
                28,
                hwnd,
                HMENU::default(),
                hinst,
                None,
            ) {
                SendMessageW(
                    edit,
                    WM_SETFONT,
                    WPARAM(ctrl.edit_font.0 as usize),
                    LPARAM(1),
                );
                let orig =
                    SetWindowLongPtrW(edit, GWLP_WNDPROC, add_edit_subclass as *const () as isize);
                ctrl.orig_add_proc = orig;
                SetWindowLongPtrW(edit, GWLP_USERDATA, ptr as isize);
                ctrl.add_edit = edit;
                ctrl.layout_add_edit(hwnd);
            }
        }
        return LRESULT(0);
    }

    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut EditorController;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let ctrl = &mut *ptr;

    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_CTLCOLOREDIT => {
            let hdc = windows::Win32::Graphics::Gdi::HDC(wparam.0 as *mut _);
            let dark = ctrl.state.borrow().is_dark_mode;
            if dark {
                SetTextColor(hdc, windows::Win32::Foundation::COLORREF(0x00F4F4F4));
                SetBkColor(hdc, windows::Win32::Foundation::COLORREF(0x00241E1C));
            } else {
                SetTextColor(hdc, windows::Win32::Foundation::COLORREF(0x00181818));
                SetBkColor(hdc, windows::Win32::Foundation::COLORREF(0x00FFFFFF));
            }
            LRESULT(ctrl.edit_bg_brush.0 as isize)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            ctrl.render(hwnd);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_SIZE => {
            ctrl.layout_add_edit(hwnd);
            let w = (lparam.0 & 0xFFFF) as u32;
            let h = ((lparam.0 >> 16) & 0xFFFF) as u32;
            if let Some(ref rt) = ctrl.rt {
                let _ = rt.Resize(&D2D_SIZE_U {
                    width: w.max(1),
                    height: h.max(1),
                });
            }
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let dpi = (wparam.0 & 0xFFFF) as f32;
            if let Some(ref rt) = ctrl.rt {
                rt.SetDpi(dpi, dpi);
            }
            ctrl.layout_add_edit(hwnd);
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as i16) as f32 / 120.0;
            ctrl.scroll_y = (ctrl.scroll_y - delta * 36.0).max(0.0);
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let dpi = GetDpiForWindow(hwnd).max(96) as f32;
            let scale = dpi / 96.0;
            let x = ((lparam.0 & 0xFFFF) as i16 as f32) / scale;
            let y = (((lparam.0 >> 16) & 0xFFFF) as i16 as f32) / scale;

            if in_rect(x, y, &ctrl.new_prio_rect) {
                ctrl.new_priority = next_priority(ctrl.new_priority);
                let _ = InvalidateRect(hwnd, None, false);
                return LRESULT(0);
            }
            if in_rect(x, y, &ctrl.add_btn_rect) {
                ctrl.commit_add_edit(hwnd);
                return LRESULT(0);
            }
            if in_rect(x, y, &ctrl.undo_btn_rect) {
                let mut st = ctrl.state.borrow_mut();
                if st.store.undo() {
                    st.save_tasks();
                }
                drop(st);
                ctrl.notify_widget();
                let _ = InvalidateRect(hwnd, None, false);
                return LRESULT(0);
            }
            if in_rect(x, y, &ctrl.redo_btn_rect) {
                let mut st = ctrl.state.borrow_mut();
                if st.store.redo() {
                    st.save_tasks();
                }
                drop(st);
                ctrl.notify_widget();
                let _ = InvalidateRect(hwnd, None, false);
                return LRESULT(0);
            }

            // Specific button hits take precedence over row selection
            let hits = ctrl.hits.clone();
            for h in hits.iter().rev() {
                if !in_rect(x, y, &h.rect) {
                    continue;
                }
                match h.action {
                    HitAction::ToggleTask(id) => {
                        let mut st = ctrl.state.borrow_mut();
                        if st.store.toggle_task(id) {
                            st.save_tasks();
                        }
                        drop(st);
                        ctrl.notify_widget();
                        let _ = InvalidateRect(hwnd, None, false);
                        return LRESULT(0);
                    }
                    HitAction::ToggleSubtask(pid, sid) => {
                        let mut st = ctrl.state.borrow_mut();
                        if st.store.toggle_subtask(pid, sid) {
                            st.save_tasks();
                        }
                        drop(st);
                        ctrl.notify_widget();
                        let _ = InvalidateRect(hwnd, None, false);
                        return LRESULT(0);
                    }
                    HitAction::CyclePriority(id) => {
                        let mut st = ctrl.state.borrow_mut();
                        if let Some(t) = st.store.tasks().iter().find(|t| t.id == id).cloned() {
                            st.store.update_task(
                                id,
                                t.title,
                                next_priority(t.priority),
                                t.due_date,
                            );
                            st.save_tasks();
                        }
                        drop(st);
                        ctrl.notify_widget();
                        let _ = InvalidateRect(hwnd, None, false);
                        return LRESULT(0);
                    }
                    HitAction::AddSubtask(pid) => {
                        let top_opt = ctrl
                            .task_tops
                            .iter()
                            .zip(ctrl.state.borrow().store.tasks().iter())
                            .find(|(_, t)| t.id == pid)
                            .map(|(pos, _)| pos.1);
                        if let Some(top) = top_opt {
                            ctrl.start_inline_edit(
                                hwnd,
                                InlineMode::AddSubtask(pid),
                                "",
                                top + 5.0,
                            );
                        }
                        return LRESULT(0);
                    }
                    HitAction::DeleteTask(id) => {
                        let mut st = ctrl.state.borrow_mut();
                        if st.store.delete_task(id) {
                            st.save_tasks();
                        }
                        drop(st);
                        ctrl.notify_widget();
                        let _ = InvalidateRect(hwnd, None, false);
                        return LRESULT(0);
                    }
                    HitAction::DeleteSubtask(pid, sid) => {
                        let mut st = ctrl.state.borrow_mut();
                        if st.store.delete_subtask(pid, sid) {
                            st.save_tasks();
                        }
                        drop(st);
                        ctrl.notify_widget();
                        let _ = InvalidateRect(hwnd, None, false);
                        return LRESULT(0);
                    }
                    HitAction::SelectTask(idx, id) => {
                        ctrl.selected_task_id = Some(id);
                        ctrl.drag_from_idx = Some(idx);
                        ctrl.drag_start_y = y;
                        ctrl.drag_cur_y = y;
                        ctrl.dragging = false;
                        SetCapture(hwnd);
                        let _ = InvalidateRect(hwnd, None, false);
                        return LRESULT(0);
                    }
                }
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if let Some(_from) = ctrl.drag_from_idx {
                let dpi = GetDpiForWindow(hwnd).max(96) as f32;
                let y = (((lparam.0 >> 16) & 0xFFFF) as i16 as f32) / (dpi / 96.0);
                ctrl.drag_cur_y = y;
                if (y - ctrl.drag_start_y).abs() > 6.0 {
                    ctrl.dragging = true;
                }
                if ctrl.dragging {
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if let Some(from) = ctrl.drag_from_idx.take() {
                let _ = ReleaseCapture();
                if ctrl.dragging {
                    ctrl.dragging = false;
                    let mut to = from;
                    for (idx, top, bot) in &ctrl.task_tops {
                        let mid = (*top + *bot) * 0.5;
                        if ctrl.drag_cur_y < mid {
                            to = *idx;
                            break;
                        }
                        to = *idx;
                    }
                    let mut st = ctrl.state.borrow_mut();
                    if st.store.move_task(from, to) {
                        st.save_tasks();
                    }
                    drop(st);
                    ctrl.notify_widget();
                }
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            if let Some(sel_id) = ctrl.selected_task_id {
                let info = ctrl
                    .task_tops
                    .iter()
                    .zip(ctrl.state.borrow().store.tasks().iter())
                    .find(|(_, t)| t.id == sel_id)
                    .map(|((_, top, _), t)| (*top, t.title.clone()));
                if let Some((top, title)) = info {
                    ctrl.start_inline_edit(hwnd, InlineMode::EditTask(sel_id), &title, top + 5.0);
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            let ctrl_down = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
            let alt_down = (GetKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0;
            if vk == VK_ESCAPE.0 {
                if ctrl.inline_edit.is_some() {
                    ctrl.cancel_inline_edit();
                } else {
                    let _ = DestroyWindow(hwnd);
                }
                return LRESULT(0);
            }
            if ctrl_down && vk == b'Z' as u16 {
                let mut st = ctrl.state.borrow_mut();
                if st.store.undo() {
                    st.save_tasks();
                }
                drop(st);
                ctrl.notify_widget();
                let _ = InvalidateRect(hwnd, None, false);
                return LRESULT(0);
            }
            if ctrl_down && vk == b'Y' as u16 {
                let mut st = ctrl.state.borrow_mut();
                if st.store.redo() {
                    st.save_tasks();
                }
                drop(st);
                ctrl.notify_widget();
                let _ = InvalidateRect(hwnd, None, false);
                return LRESULT(0);
            }
            if let Some(sel_id) = ctrl.selected_task_id {
                if vk == VK_DELETE.0 {
                    let mut st = ctrl.state.borrow_mut();
                    if st.store.delete_task(sel_id) {
                        st.save_tasks();
                    }
                    drop(st);
                    ctrl.notify_widget();
                    let _ = InvalidateRect(hwnd, None, false);
                    return LRESULT(0);
                }
                if vk == VK_SPACE.0 {
                    let mut st = ctrl.state.borrow_mut();
                    if st.store.toggle_task(sel_id) {
                        st.save_tasks();
                    }
                    drop(st);
                    ctrl.notify_widget();
                    let _ = InvalidateRect(hwnd, None, false);
                    return LRESULT(0);
                }
                if vk == VK_F2.0 {
                    let info = ctrl
                        .task_tops
                        .iter()
                        .zip(ctrl.state.borrow().store.tasks().iter())
                        .find(|(_, t)| t.id == sel_id)
                        .map(|((_, top, _), t)| (*top, t.title.clone()));
                    if let Some((top, title)) = info {
                        ctrl.start_inline_edit(
                            hwnd,
                            InlineMode::EditTask(sel_id),
                            &title,
                            top + 5.0,
                        );
                    }
                    return LRESULT(0);
                }
                if alt_down && (vk == VK_UP.0 || vk == VK_DOWN.0) {
                    let mut st = ctrl.state.borrow_mut();
                    if let Some(idx) = st.store.tasks().iter().position(|t| t.id == sel_id) {
                        let target = if vk == VK_UP.0 {
                            idx.saturating_sub(1)
                        } else {
                            (idx + 1).min(st.store.tasks().len().saturating_sub(1))
                        };
                        if st.store.move_task(idx, target) {
                            st.save_tasks();
                        }
                    }
                    drop(st);
                    ctrl.notify_widget();
                    let _ = InvalidateRect(hwnd, None, false);
                    return LRESULT(0);
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            ctrl.cancel_inline_edit();
            ctrl.rt = None;
            if !ctrl.edit_font.0.is_null() {
                let _ = DeleteObject(ctrl.edit_font);
            }
            if !ctrl.edit_bg_brush.0.is_null() {
                let _ = DeleteObject(ctrl.edit_bg_brush);
            }
            ctrl.state.borrow_mut().editor_hwnd = HWND::default();
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(ptr));
            let _ = windows::Win32::System::Threading::SetProcessWorkingSetSize(
                windows::Win32::System::Threading::GetCurrentProcess(),
                usize::MAX,
                usize::MAX,
            );
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

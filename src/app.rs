use crate::gdi::{
    create_app_icon, create_ui_font, draw_text, GpCanvas, MemCanvas, UiBrush, UiFont,
};
use crate::layout::{scale, AppLayout, HitTarget, Rect};
use crate::model::{FilterView, Horizon, ThemeMode, TodoStore};
use crate::storage::{load_state, resolve_data_path, save_state};
use crate::theme::{Color, Theme};
use std::path::PathBuf;
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, EndPaint, GetDC, IntersectClipRect, InvalidateRect, MonitorFromRect,
    ReleaseDC, RestoreDC, SaveDC, ScreenToClient, SetBkColor, SetTextColor, DT_CENTER, DT_LEFT,
    DT_RIGHT, HDC, MONITOR_DEFAULTTONULL, PAINTSTRUCT, SRCCOPY,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_CONTROL, VK_ESCAPE,
    VK_MENU, VK_RETURN, VK_TAB,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow,
    DispatchMessageW, FindWindowW, GetClientRect, GetMessageW, GetSystemMetrics, GetWindowLongPtrW,
    GetWindowRect, GetWindowTextLengthW, GetWindowTextW, LoadCursorW, MoveWindow, PostMessageW,
    PostQuitMessage, RegisterClassExW, SendMessageW, SetCursor, SetForegroundWindow,
    SetWindowLongPtrW, SetWindowTextW, ShowWindow, TranslateMessage, CS_DBLCLKS, CS_HREDRAW,
    CS_VREDRAW, ES_AUTOHSCROLL, GWLP_USERDATA, GWLP_WNDPROC, HICON, IDC_ARROW, IDC_HAND, MSG,
    SM_CXSCREEN, SM_CYSCREEN, SW_HIDE, SW_RESTORE, SW_SHOW, WM_CHAR, WM_CLOSE, WM_CREATE,
    WM_CTLCOLOREDIT, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND, WM_KEYDOWN, WM_KILLFOCUS,
    WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT,
    WM_SETFONT, WM_SETFOCUS, WM_SIZE, WNDCLASSEXW, WNDPROC, WS_CHILD, WS_CLIPCHILDREN,
    WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};

const EM_SETSEL: u32 = 0x00B1;
const WM_MOUSELEAVE: u32 = 0x02A3;

const ID_EDIT_TITLE: usize = 101;
const ID_EDIT_WHEN: usize = 102;
const ID_EDIT_INLINE: usize = 103;

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn get_edit_text(hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len + 1) as usize];
        let copied = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        String::from_utf16_lossy(&buf[..copied.max(0) as usize])
    }
}

fn set_edit_text(hwnd: HWND, text: &str) {
    let w = to_wide(text);
    unsafe {
        SetWindowTextW(hwnd, w.as_ptr());
    }
}

fn is_ctrl_down() -> bool {
    unsafe { (GetKeyState(VK_CONTROL as i32) as u16 & 0x8000) != 0 }
}

fn is_alt_down() -> bool {
    unsafe { (GetKeyState(VK_MENU as i32) as u16 & 0x8000) != 0 }
}

struct DragState {
    task_id: u64,
    start_x: i32,
    start_y: i32,
    cur_x: i32,
    cur_y: i32,
    active: bool,
}

struct Fonts {
    dpi: i32,
    title: UiFont,
    section: UiFont,
    body: UiFont,
    body_strike: UiFont,
    small: UiFont,
    pill: UiFont,
}

impl Fonts {
    fn new(dpi: i32) -> Self {
        let s = |d: i32| scale(d, dpi);
        Self {
            dpi,
            title: create_ui_font(s(22), 700, false),
            section: create_ui_font(s(14), 600, false),
            body: create_ui_font(s(15), 400, false),
            body_strike: create_ui_font(s(15), 400, true),
            small: create_ui_font(s(12), 400, false),
            pill: create_ui_font(s(12), 600, false),
        }
    }
}

struct AppController {
    hwnd: HWND,
    data_path: PathBuf,
    store: TodoStore,
    theme: Theme,
    dpi: i32,
    fonts: Fonts,
    brush_input: UiBrush,
    brush_surface: UiBrush,

    edit_title: HWND,
    edit_when: HWND,
    edit_inline: HWND,
    orig_proc_title: WNDPROC,
    orig_proc_when: WNDPROC,
    orig_proc_inline: WNDPROC,

    editing_task_id: Option<u64>,
    inline_cancelling: bool,

    scroll_short: i32,
    scroll_medium: i32,
    hover_target: Option<HitTarget>,
    tracking_mouse: bool,
    drag: Option<DragState>,

    layout: AppLayout,
}

impl AppController {
    fn new(hwnd: HWND, data_path: PathBuf, store: TodoStore, dpi: i32) -> Self {
        let theme = Theme::from_mode(store.state.theme);
        let fonts = Fonts::new(dpi);
        let brush_input = UiBrush::new(theme.input_bg);
        let brush_surface = UiBrush::new(theme.surface);
        let layout = AppLayout::compute(860, 620, dpi, &store, 0, 0);

        Self {
            hwnd,
            data_path,
            store,
            theme,
            dpi,
            fonts,
            brush_input,
            brush_surface,
            edit_title: std::ptr::null_mut(),
            edit_when: std::ptr::null_mut(),
            edit_inline: std::ptr::null_mut(),
            orig_proc_title: None,
            orig_proc_when: None,
            orig_proc_inline: None,
            editing_task_id: None,
            inline_cancelling: false,
            scroll_short: 0,
            scroll_medium: 0,
            hover_target: None,
            tracking_mouse: false,
            drag: None,
            layout,
        }
    }

    fn save(&self) {
        let _ = save_state(&self.data_path, &self.store.state);
    }

    fn refresh_theme(&mut self) {
        self.theme = Theme::from_mode(self.store.state.theme);
        self.brush_input = UiBrush::new(self.theme.input_bg);
        self.brush_surface = UiBrush::new(self.theme.surface);
        apply_dwm_dark_mode(self.hwnd, self.theme.mode == ThemeMode::Dark);
        unsafe {
            InvalidateRect(self.edit_title, std::ptr::null(), 1);
            InvalidateRect(self.edit_when, std::ptr::null(), 1);
            InvalidateRect(self.edit_inline, std::ptr::null(), 1);
        }
    }

    fn recompute_layout(&mut self) {
        let mut rc: RECT = unsafe { std::mem::zeroed() };
        unsafe {
            GetClientRect(self.hwnd, &mut rc);
        }
        let w = (rc.right - rc.left).max(320);
        let h = (rc.bottom - rc.top).max(240);

        if self.fonts.dpi != self.dpi {
            self.fonts = Fonts::new(self.dpi);
            unsafe {
                SendMessageW(self.edit_title, WM_SETFONT, self.fonts.body.0 as usize, 1);
                SendMessageW(self.edit_when, WM_SETFONT, self.fonts.small.0 as usize, 1);
                SendMessageW(self.edit_inline, WM_SETFONT, self.fonts.body.0 as usize, 1);
            }
        }

        // First pass to know max_scroll, then clamp and recompute if clamped
        let layout = AppLayout::compute(
            w,
            h,
            self.dpi,
            &self.store,
            self.scroll_short,
            self.scroll_medium,
        );
        let mut clamped = false;
        for col in &layout.columns {
            if layout.two_columns {
                match col.horizon {
                    Horizon::Short => {
                        let c = self.scroll_short.clamp(0, col.max_scroll);
                        if c != self.scroll_short {
                            self.scroll_short = c;
                            clamped = true;
                        }
                    }
                    Horizon::Medium => {
                        let c = self.scroll_medium.clamp(0, col.max_scroll);
                        if c != self.scroll_medium {
                            self.scroll_medium = c;
                            clamped = true;
                        }
                    }
                }
            } else {
                let s_ref = match self.store.state.active_view {
                    FilterView::Medium => &mut self.scroll_medium,
                    _ => &mut self.scroll_short,
                };
                let c = (*s_ref).clamp(0, col.max_scroll);
                if c != *s_ref {
                    *s_ref = c;
                    clamped = true;
                }
            }
        }

        self.layout = if clamped {
            AppLayout::compute(
                w,
                h,
                self.dpi,
                &self.store,
                self.scroll_short,
                self.scroll_medium,
            )
        } else {
            layout
        };

        // Position child EDIT controls
        unsafe {
            let tr = self.layout.edit_title_rect;
            MoveWindow(self.edit_title, tr.x, tr.y, tr.w, tr.h, 1);
            let wr = self.layout.edit_when_rect;
            MoveWindow(self.edit_when, wr.x, wr.y, wr.w, wr.h, 1);

            if let Some(tid) = self.editing_task_id {
                if let Some(row) = self.layout.rows.iter().find(|r| r.task_id == tid) {
                    let ir = row.text_rect;
                    let pad_y = scale(4, self.dpi);
                    MoveWindow(
                        self.edit_inline,
                        ir.x,
                        ir.y + pad_y,
                        ir.w.max(60),
                        (ir.h - pad_y * 2).max(20),
                        1,
                    );
                } else {
                    self.cancel_inline_edit();
                }
            }
        }
    }

    fn invalidate(&self) {
        unsafe {
            InvalidateRect(self.hwnd, std::ptr::null(), 0);
        }
    }

    fn submit_composer(&mut self) {
        let title = get_edit_text(self.edit_title);
        let when = get_edit_text(self.edit_when);
        if self.store.add_task(&title, &when, self.store.state.add_horizon).is_some() {
            set_edit_text(self.edit_title, "");
            set_edit_text(self.edit_when, "");
            // Ensure user sees the newly added task if filtered to the other horizon
            match (self.store.state.active_view, self.store.state.add_horizon) {
                (FilterView::Short, Horizon::Medium) | (FilterView::Medium, Horizon::Short) => {
                    self.store.state.active_view = FilterView::Both;
                }
                _ => {}
            }
            match self.store.state.add_horizon {
                Horizon::Short => self.scroll_short = 0,
                Horizon::Medium => self.scroll_medium = 0,
            }
            self.save();
            self.recompute_layout();
            self.invalidate();
        }
        unsafe {
            SetFocus(self.edit_title);
        }
    }

    fn begin_inline_edit(&mut self, task_id: u64) {
        let Some(task) = self.store.find_task(task_id).cloned() else {
            return;
        };
        let Some(row) = self.layout.rows.iter().find(|r| r.task_id == task_id).cloned() else {
            return;
        };
        let initial = if task.when_label.is_empty() {
            task.title
        } else if task.when_label.contains(char::is_whitespace) {
            format!("{} @\"{}\"", task.title, task.when_label)
        } else {
            format!("{} @{}", task.title, task.when_label)
        };

        self.editing_task_id = Some(task_id);
        self.inline_cancelling = false;
        set_edit_text(self.edit_inline, &initial);
        unsafe {
            let ir = row.text_rect;
            let pad_y = scale(4, self.dpi);
            MoveWindow(
                self.edit_inline,
                ir.x,
                ir.y + pad_y,
                ir.w.max(60),
                (ir.h - pad_y * 2).max(20),
                1,
            );
            ShowWindow(self.edit_inline, SW_SHOW);
            SetFocus(self.edit_inline);
            SendMessageW(self.edit_inline, EM_SETSEL, 0, -1isize);
        }
        self.invalidate();
    }

    fn commit_inline_edit(&mut self) {
        let Some(tid) = self.editing_task_id.take() else {
            return;
        };
        let raw = get_edit_text(self.edit_inline);
        unsafe {
            ShowWindow(self.edit_inline, SW_HIDE);
            SetFocus(self.edit_title);
        }
        if self.store.edit_task(tid, &raw, "") {
            self.save();
            self.recompute_layout();
        }
        self.invalidate();
    }

    fn cancel_inline_edit(&mut self) {
        if self.editing_task_id.is_some() {
            self.inline_cancelling = true;
            self.editing_task_id = None;
            unsafe {
                ShowWindow(self.edit_inline, SW_HIDE);
                SetFocus(self.edit_title);
            }
            self.inline_cancelling = false;
            self.invalidate();
        }
    }

    fn handle_global_shortcut(&mut self, vk: u32) -> bool {
        let ctrl = is_ctrl_down();
        let alt = is_alt_down();

        if ctrl && !alt && vk <= 255 {
            match vk as u8 {
                b'1' => {
                    self.store.state.add_horizon = Horizon::Short;
                    self.save();
                    self.invalidate();
                    return true;
                }
                b'2' => {
                    self.store.state.add_horizon = Horizon::Medium;
                    self.save();
                    self.invalidate();
                    return true;
                }
                b'T' => {
                    self.store.state.theme = self.store.state.theme.toggled();
                    self.refresh_theme();
                    self.save();
                    self.invalidate();
                    return true;
                }
                b'H' => {
                    self.store.state.show_completed = !self.store.state.show_completed;
                    self.save();
                    self.recompute_layout();
                    self.invalidate();
                    return true;
                }
                b'Q' => {
                    unsafe {
                        PostMessageW(self.hwnd, WM_CLOSE, 0, 0);
                    }
                    return true;
                }
                b'N' | b'L' => {
                    unsafe {
                        SetFocus(self.edit_title);
                    }
                    return true;
                }
                b'Z' => {
                    if self.store.undo() {
                        self.save();
                        self.recompute_layout();
                        self.invalidate();
                    }
                    return true;
                }
                _ => {}
            }
        }

        if alt && !ctrl && vk <= 255 {
            let new_view = match vk as u8 {
                b'1' => Some(FilterView::Both),
                b'2' => Some(FilterView::Short),
                b'3' => Some(FilterView::Medium),
                _ => None,
            };
            if let Some(v) = new_view {
                self.store.state.active_view = v;
                if v == FilterView::Short {
                    self.store.state.add_horizon = Horizon::Short;
                } else if v == FilterView::Medium {
                    self.store.state.add_horizon = Horizon::Medium;
                }
                self.save();
                self.recompute_layout();
                self.invalidate();
                return true;
            }
        }

        false
    }

    fn compute_drop_slot(&self, px: i32, py: i32) -> Option<(Horizon, usize, i32, Rect)> {
        if !self.layout.body_rect.contains(px, py) {
            return None;
        }

        let target_horizon = if self.layout.two_columns {
            self.layout
                .columns
                .iter()
                .find(|c| c.bounds.contains(px, py))
                .map(|c| c.horizon)
                .unwrap_or(Horizon::Short)
        } else {
            // Find closest section header above py
            let mut chosen = self
                .layout
                .section_headers
                .first()
                .map(|s| s.horizon)
                .unwrap_or(Horizon::Short);
            for sh in &self.layout.section_headers {
                if py >= sh.rect.y {
                    chosen = sh.horizon;
                }
            }
            chosen
        };

        let col_bounds = self
            .layout
            .columns
            .iter()
            .find(|c| c.horizon == target_horizon || !self.layout.two_columns)
            .map(|c| c.bounds)
            .unwrap_or(self.layout.body_rect);

        let pending_rows: Vec<&crate::layout::TaskRowLayout> = self
            .layout
            .rows
            .iter()
            .filter(|r| !r.done && r.horizon == target_horizon)
            .collect();

        if pending_rows.is_empty() {
            let y = self
                .layout
                .section_headers
                .iter()
                .find(|s| s.horizon == target_horizon)
                .map(|s| s.rect.bottom() + scale(6, self.dpi))
                .unwrap_or(col_bounds.y + scale(36, self.dpi));
            return Some((target_horizon, 0, y, col_bounds));
        }

        for (idx, r) in pending_rows.iter().enumerate() {
            let mid_y = r.row_rect.y + r.row_rect.h / 2;
            if py < mid_y {
                return Some((target_horizon, idx, r.row_rect.y - scale(3, self.dpi), col_bounds));
            }
        }

        let last = pending_rows.last().unwrap();
        Some((
            target_horizon,
            pending_rows.len(),
            last.row_rect.bottom() + scale(3, self.dpi),
            col_bounds,
        ))
    }

    fn paint(&self, hdc: HDC) {
        let w = self.layout.client_w;
        let h = self.layout.client_h;
        let mem = MemCanvas::new(hdc, w, h);
        let Some(gp) = GpCanvas::from_hdc(mem.hdc) else {
            return;
        };
        let t = self.theme;
        let s = |d: i32| scale(d, self.dpi);

        // Background
        gp.fill_rounded_rect(0.0, 0.0, w as f32, h as f32, 0.0, t.bg);

        // Header
        draw_text(
            mem.hdc,
            self.fonts.title.0,
            "Plazo",
            self.layout.title_rect.x,
            self.layout.title_rect.y,
            self.layout.title_rect.right(),
            self.layout.title_rect.bottom(),
            t.text,
            DT_LEFT,
        );

        // Pending count pill
        let pending_total = self.store.pending_count();
        let pill_label = if pending_total == 1 {
            "1 pendiente".to_string()
        } else {
            format!("{} pendientes", pending_total)
        };
        let cp = self.layout.count_pill_rect;
        gp.fill_rounded_rect(
            cp.x as f32,
            cp.y as f32,
            cp.w as f32,
            cp.h as f32,
            s(12) as f32,
            t.surface,
        );
        draw_text(
            mem.hdc,
            self.fonts.small.0,
            &pill_label,
            cp.x + s(6),
            cp.y,
            cp.right() - s(6),
            cp.bottom(),
            t.text_muted,
            DT_CENTER,
        );

        // Segmented view tabs
        let seg_x = self.layout.tab_both_rect.x - s(3);
        let seg_y = self.layout.tab_both_rect.y - s(3);
        let seg_w = self.layout.tab_medium_rect.right() - self.layout.tab_both_rect.x + s(6);
        let seg_h = self.layout.tab_both_rect.h + s(6);
        gp.fill_and_stroke_rounded_rect(
            seg_x as f32,
            seg_y as f32,
            seg_w as f32,
            seg_h as f32,
            s(8) as f32,
            t.surface,
            t.border,
            1.0,
        );

        for (view, rect, label) in [
            (FilterView::Both, self.layout.tab_both_rect, "Todo"),
            (FilterView::Short, self.layout.tab_short_rect, "Corto"),
            (FilterView::Medium, self.layout.tab_medium_rect, "Mediano"),
        ] {
            let active = self.store.state.active_view == view;
            let hovered = self.hover_target == Some(HitTarget::ViewTab(view));
            if active {
                gp.fill_rounded_rect(
                    rect.x as f32,
                    rect.y as f32,
                    rect.w as f32,
                    rect.h as f32,
                    s(6) as f32,
                    t.surface_hover,
                );
            } else if hovered {
                gp.fill_rounded_rect(
                    rect.x as f32,
                    rect.y as f32,
                    rect.w as f32,
                    rect.h as f32,
                    s(6) as f32,
                    Color::rgba(t.surface_hover.r, t.surface_hover.g, t.surface_hover.b, 140),
                );
            }
            let text_col = if active { t.text } else { t.text_muted };
            draw_text(
                mem.hdc,
                if active { self.fonts.pill.0 } else { self.fonts.small.0 },
                label,
                rect.x,
                rect.y,
                rect.right(),
                rect.bottom(),
                text_col,
                DT_CENTER,
            );
        }

        // Show completed toggle pill
        let sc = self.layout.show_completed_rect;
        let sc_hovered = self.hover_target == Some(HitTarget::ToggleCompleted);
        let sc_bg = if self.store.state.show_completed {
            t.surface_hover
        } else if sc_hovered {
            t.surface_hover
        } else {
            t.surface
        };
        gp.fill_and_stroke_rounded_rect(
            sc.x as f32,
            sc.y as f32,
            sc.w as f32,
            sc.h as f32,
            s(8) as f32,
            sc_bg,
            t.border,
            1.0,
        );
        draw_text(
            mem.hdc,
            self.fonts.small.0,
            "Hechas",
            sc.x,
            sc.y,
            sc.right(),
            sc.bottom(),
            if self.store.state.show_completed {
                t.text
            } else {
                t.text_muted
            },
            DT_CENTER,
        );

        // Theme toggle button
        let tb = self.layout.theme_btn_rect;
        let tb_hovered = self.hover_target == Some(HitTarget::ToggleTheme);
        gp.fill_and_stroke_rounded_rect(
            tb.x as f32,
            tb.y as f32,
            tb.w as f32,
            tb.h as f32,
            s(8) as f32,
            if tb_hovered { t.surface_hover } else { t.surface },
            t.border,
            1.0,
        );
        let tcx = (tb.x + tb.w / 2) as f32;
        let tcy = (tb.y + tb.h / 2) as f32;
        match t.mode {
            ThemeMode::Dark => gp.draw_sun_icon(tcx, tcy, s(8) as f32, t.short_accent, 1.6),
            ThemeMode::Light => gp.draw_moon_icon(tcx, tcy, s(8) as f32, t.text_muted, 1.6),
        }

        // Composer card
        let comp = self.layout.composer_rect;
        let focused_hwnd = unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus() };
        let composer_focused = focused_hwnd == self.edit_title || focused_hwnd == self.edit_when;
        gp.fill_and_stroke_rounded_rect(
            comp.x as f32,
            comp.y as f32,
            comp.w as f32,
            comp.h as f32,
            s(12) as f32,
            t.input_bg,
            if composer_focused { t.border_focus } else { t.border },
            if composer_focused { 1.5 } else { 1.0 },
        );

        // Vertical divider between title and when inputs
        gp.fill_rounded_rect(
            self.layout.divider_x as f32,
            (comp.y + s(12)) as f32,
            1.0,
            (comp.h - s(24)) as f32,
            0.0,
            t.border,
        );

        // Horizon selector inside composer
        let cs = self.layout.comp_short_rect;
        let cm = self.layout.comp_medium_rect;
        gp.fill_and_stroke_rounded_rect(
            (cs.x - s(2)) as f32,
            (cs.y - s(2)) as f32,
            (cm.right() - cs.x + s(4)) as f32,
            (cs.h + s(4)) as f32,
            s(8) as f32,
            t.bg,
            t.border,
            1.0,
        );

        for (h, rect, accent, bg_pill, txt_pill) in [
            (
                Horizon::Short,
                cs,
                t.short_accent,
                t.short_pill_bg,
                t.short_pill_text,
            ),
            (
                Horizon::Medium,
                cm,
                t.medium_accent,
                t.medium_pill_bg,
                t.medium_pill_text,
            ),
        ] {
            let active = self.store.state.add_horizon == h;
            let hovered = self.hover_target == Some(HitTarget::ComposerHorizon(h));
            if active {
                gp.fill_and_stroke_rounded_rect(
                    rect.x as f32,
                    rect.y as f32,
                    rect.w as f32,
                    rect.h as f32,
                    s(6) as f32,
                    bg_pill,
                    accent,
                    1.0,
                );
            } else if hovered {
                gp.fill_rounded_rect(
                    rect.x as f32,
                    rect.y as f32,
                    rect.w as f32,
                    rect.h as f32,
                    s(6) as f32,
                    t.surface_hover,
                );
            }
            draw_text(
                mem.hdc,
                if active { self.fonts.pill.0 } else { self.fonts.small.0 },
                h.short_label(),
                rect.x,
                rect.y,
                rect.right(),
                rect.bottom(),
                if active { txt_pill } else { t.text_muted },
                DT_CENTER,
            );
        }

        // Add button
        let ab = self.layout.add_btn_rect;
        let ab_hovered = self.hover_target == Some(HitTarget::AddButton);
        let accent = match self.store.state.add_horizon {
            Horizon::Short => t.short_accent,
            Horizon::Medium => t.medium_accent,
        };
        let ab_bg = if ab_hovered {
            Color::rgb(
                accent.r.saturating_add(16),
                accent.g.saturating_add(16),
                accent.b.saturating_add(16),
            )
        } else {
            accent
        };
        gp.fill_rounded_rect(
            ab.x as f32,
            ab.y as f32,
            ab.w as f32,
            ab.h as f32,
            s(8) as f32,
            ab_bg,
        );
        let btn_text_color = Color::rgb(0x11, 0x14, 0x18);
        gp.draw_plus_icon(
            (ab.x + s(17)) as f32,
            (ab.y + ab.h / 2) as f32,
            s(5) as f32,
            btn_text_color,
            1.8,
        );
        draw_text(
            mem.hdc,
            self.fonts.pill.0,
            "Agregar",
            ab.x + s(24),
            ab.y,
            ab.right() - s(6),
            ab.bottom(),
            btn_text_color,
            DT_CENTER,
        );

        // Body area (clipped so scrolling never bleeds over header/composer/footer)
        let saved_dc = unsafe { SaveDC(mem.hdc) };
        unsafe {
            let b = self.layout.body_rect;
            IntersectClipRect(mem.hdc, b.x - s(2), b.y, b.right() + s(2), b.bottom());
        }

        // Column divider in 2-column mode
        if self.layout.two_columns && self.layout.columns.len() == 2 {
            let mid_x = (self.layout.columns[0].bounds.right() + self.layout.columns[1].bounds.x) / 2;
            gp.fill_rounded_rect(
                mid_x as f32,
                self.layout.body_rect.y as f32,
                1.0,
                self.layout.body_rect.h as f32,
                0.0,
                t.border,
            );
        }

        // Section headers
        for sh in &self.layout.section_headers {
            let dot_col = match sh.horizon {
                Horizon::Short => t.short_accent,
                Horizon::Medium => t.medium_accent,
            };
            let dot_r = s(4) as f32;
            gp.fill_circle(
                (sh.rect.x + s(6)) as f32,
                (sh.rect.y + sh.rect.h / 2) as f32,
                dot_r,
                dot_col,
            );
            draw_text(
                mem.hdc,
                self.fonts.section.0,
                sh.horizon.label(),
                sh.rect.x + s(18),
                sh.rect.y,
                sh.rect.right() - s(44),
                sh.rect.bottom(),
                t.text,
                DT_LEFT,
            );
            let cnt_str = format!("{}", sh.pending_count);
            draw_text(
                mem.hdc,
                self.fonts.small.0,
                &cnt_str,
                sh.rect.right() - s(40),
                sh.rect.y,
                sh.rect.right() - s(4),
                sh.rect.bottom(),
                t.text_muted,
                DT_RIGHT,
            );

            if sh.pending_count == 0 {
                let empty_msg = match sh.horizon {
                    Horizon::Short => "Sin tareas a corto plazo. Ej: Sacar a Mora @Hoy",
                    Horizon::Medium => "Sin tareas a mediano plazo. Ej: Libros para enero @Enero",
                };
                let ey = sh.rect.bottom() + s(8);
                gp.stroke_rounded_rect(
                    sh.rect.x as f32,
                    ey as f32,
                    sh.rect.w as f32,
                    s(46) as f32,
                    s(10) as f32,
                    t.border,
                    1.0,
                );
                draw_text(
                    mem.hdc,
                    self.fonts.small.0,
                    empty_msg,
                    sh.rect.x + s(12),
                    ey,
                    sh.rect.right() - s(12),
                    ey + s(46),
                    t.text_muted,
                    DT_CENTER,
                );
            }
        }

        // Completed section headers
        for ch in &self.layout.completed_headers {
            let lbl = format!("Completadas ({})", ch.count);
            draw_text(
                mem.hdc,
                self.fonts.small.0,
                &lbl,
                ch.rect.x + s(4),
                ch.rect.y,
                ch.clear_rect.x - s(8),
                ch.rect.bottom(),
                t.text_muted,
                DT_LEFT,
            );
            let clear_hovered =
                self.hover_target == Some(HitTarget::ClearCompleted(Some(ch.horizon)));
            if clear_hovered {
                gp.fill_rounded_rect(
                    ch.clear_rect.x as f32,
                    ch.clear_rect.y as f32,
                    ch.clear_rect.w as f32,
                    ch.clear_rect.h as f32,
                    s(6) as f32,
                    t.surface_hover,
                );
            }
            draw_text(
                mem.hdc,
                self.fonts.small.0,
                "Limpiar",
                ch.clear_rect.x,
                ch.clear_rect.y,
                ch.clear_rect.right(),
                ch.clear_rect.bottom(),
                if clear_hovered { t.danger } else { t.text_muted },
                DT_CENTER,
            );
        }

        // Task rows
        let dragging_id = self
            .drag
            .as_ref()
            .and_then(|d| if d.active { Some(d.task_id) } else { None });

        for r in &self.layout.rows {
            // Skip rows completely outside body_rect
            if r.row_rect.bottom() < self.layout.body_rect.y
                || r.row_rect.y > self.layout.body_rect.bottom()
            {
                continue;
            }
            let Some(task) = self.store.find_task(r.task_id) else {
                continue;
            };

            let is_dragged_source = dragging_id == Some(r.task_id);
            let is_hovered = match self.hover_target {
                Some(HitTarget::TaskCheckbox(id))
                | Some(HitTarget::TaskSwap(id))
                | Some(HitTarget::TaskEdit(id))
                | Some(HitTarget::TaskDelete(id))
                | Some(HitTarget::TaskBody(id)) => id == r.task_id,
                _ => false,
            };

            let row_bg = if is_dragged_source {
                t.bg
            } else if is_hovered {
                t.surface_hover
            } else if r.done {
                Color::rgba(t.surface.r, t.surface.g, t.surface.b, 140)
            } else {
                t.surface
            };
            let row_border = if is_dragged_source {
                t.border_focus
            } else if is_hovered {
                t.border_focus
            } else {
                t.border
            };

            gp.fill_and_stroke_rounded_rect(
                r.row_rect.x as f32,
                r.row_rect.y as f32,
                r.row_rect.w as f32,
                r.row_rect.h as f32,
                s(10) as f32,
                row_bg,
                row_border,
                1.0,
            );

            // Checkbox
            let cb = r.checkbox_rect;
            let cb_cx = (cb.x + cb.w / 2) as f32;
            let cb_cy = (cb.y + cb.h / 2) as f32;
            let cb_rad = (cb.w / 2 - s(2)) as f32;
            let cb_hovered = self.hover_target == Some(HitTarget::TaskCheckbox(r.task_id));
            if r.done {
                gp.fill_circle(cb_cx, cb_cy, cb_rad, t.done_green);
                gp.draw_checkmark(cb_cx, cb_cy, cb_rad * 1.15, Color::rgb(255, 255, 255), 2.0);
            } else {
                let ring_col = if cb_hovered {
                    match r.horizon {
                        Horizon::Short => t.short_accent,
                        Horizon::Medium => t.medium_accent,
                    }
                } else {
                    t.text_muted
                };
                gp.stroke_circle(cb_cx, cb_cy, cb_rad, ring_col, 1.6);
            }

            // Task title (skip if inline editor is active on this row)
            if self.editing_task_id != Some(r.task_id) {
                let (font, col) = if r.done {
                    (self.fonts.body_strike.0, t.text_done)
                } else {
                    (self.fonts.body.0, t.text)
                };
                draw_text(
                    mem.hdc,
                    font,
                    &task.title,
                    r.text_rect.x,
                    r.text_rect.y,
                    r.text_rect.right(),
                    r.text_rect.bottom(),
                    col,
                    DT_LEFT,
                );
            }

            // When pill
            if let Some(wr) = r.when_rect {
                let (pill_bg, pill_txt) = if r.done {
                    (t.surface, t.text_done)
                } else {
                    match r.horizon {
                        Horizon::Short => (t.short_pill_bg, t.short_pill_text),
                        Horizon::Medium => (t.medium_pill_bg, t.medium_pill_text),
                    }
                };
                gp.fill_rounded_rect(
                    wr.x as f32,
                    wr.y as f32,
                    wr.w as f32,
                    wr.h as f32,
                    s(11) as f32,
                    pill_bg,
                );
                draw_text(
                    mem.hdc,
                    self.fonts.pill.0,
                    &task.when_label,
                    wr.x + s(6),
                    wr.y,
                    wr.right() - s(6),
                    wr.bottom(),
                    pill_txt,
                    DT_CENTER,
                );
            }

            // Action icons (subtle at rest, crisp on hover)
            let swap_hov = self.hover_target == Some(HitTarget::TaskSwap(r.task_id));
            let edit_hov = self.hover_target == Some(HitTarget::TaskEdit(r.task_id));
            let del_hov = self.hover_target == Some(HitTarget::TaskDelete(r.task_id));

            if is_hovered || swap_hov || edit_hov || del_hov {
                let swap_col = if swap_hov { t.text } else { t.text_muted };
                let edit_col = if edit_hov { t.text } else { t.text_muted };
                let del_col = if del_hov { t.danger } else { t.text_muted };

                if swap_hov {
                    gp.fill_rounded_rect(
                        r.swap_rect.x as f32,
                        r.swap_rect.y as f32,
                        r.swap_rect.w as f32,
                        r.swap_rect.h as f32,
                        s(6) as f32,
                        t.surface,
                    );
                }
                if edit_hov {
                    gp.fill_rounded_rect(
                        r.edit_rect.x as f32,
                        r.edit_rect.y as f32,
                        r.edit_rect.w as f32,
                        r.edit_rect.h as f32,
                        s(6) as f32,
                        t.surface,
                    );
                }
                if del_hov {
                    gp.fill_rounded_rect(
                        r.delete_rect.x as f32,
                        r.delete_rect.y as f32,
                        r.delete_rect.w as f32,
                        r.delete_rect.h as f32,
                        s(6) as f32,
                        t.surface,
                    );
                }

                gp.draw_swap_icon(
                    (r.swap_rect.x + r.swap_rect.w / 2) as f32,
                    (r.swap_rect.y + r.swap_rect.h / 2) as f32,
                    s(5) as f32,
                    swap_col,
                    1.4,
                );
                gp.draw_edit_icon(
                    (r.edit_rect.x + r.edit_rect.w / 2) as f32,
                    (r.edit_rect.y + r.edit_rect.h / 2) as f32,
                    s(5) as f32,
                    edit_col,
                    1.4,
                );
                gp.draw_close_icon(
                    (r.delete_rect.x + r.delete_rect.w / 2) as f32,
                    (r.delete_rect.y + r.delete_rect.h / 2) as f32,
                    s(4) as f32,
                    del_col,
                    1.5,
                );
            }
        }

        // Drag insertion indicator + floating ghost
        if let Some(drag) = &self.drag {
            if drag.active {
                if let Some((target_h, _, line_y, col_bounds)) =
                    self.compute_drop_slot(drag.cur_x, drag.cur_y)
                {
                    let line_col = match target_h {
                        Horizon::Short => t.short_accent,
                        Horizon::Medium => t.medium_accent,
                    };
                    gp.fill_rounded_rect(
                        col_bounds.x as f32,
                        line_y as f32,
                        col_bounds.w as f32,
                        2.5,
                        1.0,
                        line_col,
                    );
                }
                if let Some(task) = self.store.find_task(drag.task_id) {
                    let gw = s(220);
                    let gh = s(36);
                    let gx = drag.cur_x - gw / 2;
                    let gy = drag.cur_y - gh / 2;
                    gp.fill_and_stroke_rounded_rect(
                        gx as f32,
                        gy as f32,
                        gw as f32,
                        gh as f32,
                        s(8) as f32,
                        Color::rgba(t.surface_hover.r, t.surface_hover.g, t.surface_hover.b, 235),
                        t.border_focus,
                        1.2,
                    );
                    draw_text(
                        mem.hdc,
                        self.fonts.body.0,
                        &task.title,
                        gx + s(12),
                        gy,
                        gx + gw - s(12),
                        gy + gh,
                        t.text,
                        DT_LEFT,
                    );
                }
            }
        }

        unsafe {
            RestoreDC(mem.hdc, saved_dc);
        }

        // Footer
        let footer_text = self.store.status_toast.as_deref().unwrap_or(
            "Enter: agregar  ·  Doble clic: editar  ·  Arrastrar: mover/reordenar  ·  Ctrl+1/2: plazo  ·  Ctrl+Z: deshacer  ·  Esc: cerrar",
        );
        draw_text(
            mem.hdc,
            self.fonts.small.0,
            footer_text,
            self.layout.footer_rect.x,
            self.layout.footer_rect.y,
            self.layout.footer_rect.right(),
            self.layout.footer_rect.bottom(),
            t.text_muted,
            DT_LEFT,
        );

        unsafe {
            BitBlt(hdc, 0, 0, w, h, mem.hdc, 0, 0, SRCCOPY);
        }
    }
}

fn apply_dwm_dark_mode(hwnd: HWND, dark: bool) {
    let val: i32 = if dark { 1 } else { 0 };
    unsafe {
        let r = DwmSetWindowAttribute(
            hwnd,
            20, // DWMWA_USE_IMMERSIVE_DARK_MODE
            (&val as *const i32).cast(),
            std::mem::size_of::<i32>() as u32,
        );
        if r != 0 {
            let _ = DwmSetWindowAttribute(
                hwnd,
                19,
                (&val as *const i32).cast(),
                std::mem::size_of::<i32>() as u32,
            );
        }
    }
}

unsafe fn get_ctrl<'a>(hwnd: HWND) -> Option<&'a mut AppController> {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppController;
    if ptr.is_null() {
        None
    } else {
        Some(&mut *ptr)
    }
}

unsafe extern "system" fn edit_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let parent = windows_sys::Win32::UI::WindowsAndMessaging::GetParent(hwnd);
    let Some(ctrl) = get_ctrl(parent) else {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    };

    let orig = if hwnd == ctrl.edit_title {
        ctrl.orig_proc_title
    } else if hwnd == ctrl.edit_when {
        ctrl.orig_proc_when
    } else {
        ctrl.orig_proc_inline
    };

    match msg {
        WM_KEYDOWN => {
            let vk = wparam as u32;
            if vk == VK_RETURN as u32 {
                if hwnd == ctrl.edit_inline {
                    ctrl.commit_inline_edit();
                } else {
                    ctrl.submit_composer();
                }
                return 0;
            }
            if vk == VK_TAB as u32 && hwnd != ctrl.edit_inline {
                if hwnd == ctrl.edit_title {
                    SetFocus(ctrl.edit_when);
                } else {
                    SetFocus(ctrl.edit_title);
                }
                return 0;
            }
            if vk == VK_ESCAPE as u32 {
                if hwnd == ctrl.edit_inline {
                    ctrl.cancel_inline_edit();
                } else {
                    let cur = get_edit_text(hwnd);
                    if !cur.is_empty() {
                        set_edit_text(hwnd, "");
                        InvalidateRect(hwnd, std::ptr::null(), 1);
                    } else {
                        PostMessageW(parent, WM_CLOSE, 0, 0);
                    }
                }
                return 0;
            }
            if vk == b'Z' as u32 && is_ctrl_down() && !is_alt_down() {
                if hwnd != ctrl.edit_inline && get_edit_text(hwnd).is_empty() {
                    if ctrl.store.undo() {
                        ctrl.save();
                        ctrl.recompute_layout();
                        ctrl.invalidate();
                    }
                    return 0;
                }
            } else if ctrl.handle_global_shortcut(vk) {
                return 0;
            }
        }
        WM_CHAR => {
            let ch = wparam as u32;
            // Suppress beep on Enter, Tab, Esc
            if ch == b'\r' as u32 || ch == b'\n' as u32 || ch == b'\t' as u32 || ch == 27 {
                return 0;
            }
        }
        WM_SETFOCUS => {
            ctrl.invalidate();
        }
        WM_KILLFOCUS => {
            if hwnd == ctrl.edit_inline && !ctrl.inline_cancelling {
                ctrl.commit_inline_edit();
            } else {
                ctrl.invalidate();
            }
        }
        WM_PAINT => {
            let res = CallWindowProcW(orig, hwnd, msg, wparam, lparam);
            if hwnd != ctrl.edit_inline && GetWindowTextLengthW(hwnd) == 0 {
                let hdc = GetDC(hwnd);
                if !hdc.is_null() {
                    let mut rc: RECT = std::mem::zeroed();
                    GetClientRect(hwnd, &mut rc);
                    let (font, placeholder) = if hwnd == ctrl.edit_title {
                        (ctrl.fonts.body.0, "Agregar tarea... (ej: Sacar a Mora)")
                    } else {
                        (ctrl.fonts.small.0, "Cuándo (Hoy, Enero)")
                    };
                    draw_text(
                        hdc,
                        font,
                        placeholder,
                        rc.left + 1,
                        rc.top,
                        rc.right,
                        rc.bottom,
                        ctrl.theme.text_muted,
                        DT_LEFT,
                    );
                    ReleaseDC(hwnd, hdc);
                }
            }
            return res;
        }
        _ => {}
    }

    CallWindowProcW(orig, hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CREATE => {
            let cs = &*(lparam as *const windows_sys::Win32::UI::WindowsAndMessaging::CREATESTRUCTW);
            let ctrl_ptr = cs.lpCreateParams as *mut AppController;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, ctrl_ptr as isize);
            let ctrl = &mut *ctrl_ptr;
            ctrl.hwnd = hwnd;

            let hinst = GetModuleHandleW(std::ptr::null());
            let edit_cls = to_wide("EDIT");
            let empty = to_wide("");

            ctrl.edit_title = CreateWindowExW(
                0,
                edit_cls.as_ptr(),
                empty.as_ptr(),
                WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL as u32,
                0,
                0,
                100,
                22,
                hwnd,
                ID_EDIT_TITLE as _,
                hinst,
                std::ptr::null(),
            );
            ctrl.edit_when = CreateWindowExW(
                0,
                edit_cls.as_ptr(),
                empty.as_ptr(),
                WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL as u32,
                0,
                0,
                100,
                22,
                hwnd,
                ID_EDIT_WHEN as _,
                hinst,
                std::ptr::null(),
            );
            ctrl.edit_inline = CreateWindowExW(
                0,
                edit_cls.as_ptr(),
                empty.as_ptr(),
                WS_CHILD | ES_AUTOHSCROLL as u32,
                0,
                0,
                100,
                22,
                hwnd,
                ID_EDIT_INLINE as _,
                hinst,
                std::ptr::null(),
            );

            SendMessageW(ctrl.edit_title, WM_SETFONT, ctrl.fonts.body.0 as usize, 1);
            SendMessageW(ctrl.edit_when, WM_SETFONT, ctrl.fonts.small.0 as usize, 1);
            SendMessageW(ctrl.edit_inline, WM_SETFONT, ctrl.fonts.body.0 as usize, 1);

            let orig_t = SetWindowLongPtrW(
                ctrl.edit_title,
                GWLP_WNDPROC,
                edit_subclass_proc as *const () as isize,
            );
            let orig_w = SetWindowLongPtrW(
                ctrl.edit_when,
                GWLP_WNDPROC,
                edit_subclass_proc as *const () as isize,
            );
            let orig_i = SetWindowLongPtrW(
                ctrl.edit_inline,
                GWLP_WNDPROC,
                edit_subclass_proc as *const () as isize,
            );
            ctrl.orig_proc_title = std::mem::transmute::<isize, WNDPROC>(orig_t);
            ctrl.orig_proc_when = std::mem::transmute::<isize, WNDPROC>(orig_w);
            ctrl.orig_proc_inline = std::mem::transmute::<isize, WNDPROC>(orig_i);

            apply_dwm_dark_mode(hwnd, ctrl.theme.mode == ThemeMode::Dark);
            ctrl.recompute_layout();
            0
        }
        WM_ERASEBKGND => 1,
        WM_SIZE => {
            if let Some(ctrl) = get_ctrl(hwnd) {
                ctrl.recompute_layout();
                ctrl.invalidate();
            }
            0
        }
        WM_DPICHANGED => {
            if let Some(ctrl) = get_ctrl(hwnd) {
                let new_dpi = (wparam & 0xFFFF) as i32;
                if new_dpi > 0 {
                    ctrl.dpi = new_dpi;
                }
                let suggested = &*(lparam as *const RECT);
                windows_sys::Win32::UI::WindowsAndMessaging::SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    suggested.left,
                    suggested.top,
                    suggested.right - suggested.left,
                    suggested.bottom - suggested.top,
                    windows_sys::Win32::UI::WindowsAndMessaging::SWP_NOZORDER
                        | windows_sys::Win32::UI::WindowsAndMessaging::SWP_NOACTIVATE,
                );
                ctrl.recompute_layout();
                ctrl.invalidate();
            }
            0
        }
        WM_CTLCOLOREDIT => {
            if let Some(ctrl) = get_ctrl(hwnd) {
                let hdc = wparam as HDC;
                let child = lparam as HWND;
                SetTextColor(hdc, ctrl.theme.text.to_colorref());
                if child == ctrl.edit_inline {
                    SetBkColor(hdc, ctrl.theme.surface.to_colorref());
                    return ctrl.brush_surface.0 as isize;
                } else {
                    SetBkColor(hdc, ctrl.theme.input_bg.to_colorref());
                    return ctrl.brush_input.0 as isize;
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            if let Some(ctrl) = get_ctrl(hwnd) {
                ctrl.paint(hdc);
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_MOUSEMOVE => {
            if let Some(ctrl) = get_ctrl(hwnd) {
                if !ctrl.tracking_mouse {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut tme);
                    ctrl.tracking_mouse = true;
                }
                let px = (lparam & 0xFFFF) as i16 as i32;
                let py = ((lparam >> 16) & 0xFFFF) as i16 as i32;

                if let Some(drag) = &mut ctrl.drag {
                    drag.cur_x = px;
                    drag.cur_y = py;
                    let dx = px - drag.start_x;
                    let dy = py - drag.start_y;
                    if !drag.active && (dx * dx + dy * dy) > 36 {
                        drag.active = true;
                    }
                    if drag.active {
                        ctrl.invalidate();
                    }
                    return 0;
                }

                let new_hover = ctrl.layout.hit_test(px, py);
                if new_hover != ctrl.hover_target {
                    ctrl.hover_target = new_hover;
                    ctrl.invalidate();
                }

                let use_hand = matches!(
                    new_hover,
                    Some(HitTarget::ViewTab(_))
                        | Some(HitTarget::ToggleCompleted)
                        | Some(HitTarget::ToggleTheme)
                        | Some(HitTarget::ComposerHorizon(_))
                        | Some(HitTarget::AddButton)
                        | Some(HitTarget::ClearCompleted(_))
                        | Some(HitTarget::TaskCheckbox(_))
                        | Some(HitTarget::TaskSwap(_))
                        | Some(HitTarget::TaskEdit(_))
                        | Some(HitTarget::TaskDelete(_))
                );
                let cur = LoadCursorW(
                    std::ptr::null_mut(),
                    if use_hand { IDC_HAND } else { IDC_ARROW },
                );
                SetCursor(cur);
            }
            0
        }
        WM_MOUSELEAVE => {
            if let Some(ctrl) = get_ctrl(hwnd) {
                ctrl.tracking_mouse = false;
                if ctrl.hover_target.is_some() {
                    ctrl.hover_target = None;
                    ctrl.invalidate();
                }
            }
            0
        }
        WM_LBUTTONDOWN => {
            if let Some(ctrl) = get_ctrl(hwnd) {
                if ctrl.editing_task_id.is_some() {
                    ctrl.commit_inline_edit();
                }
                let px = (lparam & 0xFFFF) as i16 as i32;
                let py = ((lparam >> 16) & 0xFFFF) as i16 as i32;
                match ctrl.layout.hit_test(px, py) {
                    Some(HitTarget::ViewTab(v)) => {
                        ctrl.store.state.active_view = v;
                        if v == FilterView::Short {
                            ctrl.store.state.add_horizon = Horizon::Short;
                        } else if v == FilterView::Medium {
                            ctrl.store.state.add_horizon = Horizon::Medium;
                        }
                        ctrl.save();
                        ctrl.recompute_layout();
                        ctrl.invalidate();
                    }
                    Some(HitTarget::ToggleCompleted) => {
                        ctrl.store.state.show_completed = !ctrl.store.state.show_completed;
                        ctrl.save();
                        ctrl.recompute_layout();
                        ctrl.invalidate();
                    }
                    Some(HitTarget::ToggleTheme) => {
                        ctrl.store.state.theme = ctrl.store.state.theme.toggled();
                        ctrl.refresh_theme();
                        ctrl.save();
                        ctrl.invalidate();
                    }
                    Some(HitTarget::ComposerHorizon(h)) => {
                        ctrl.store.state.add_horizon = h;
                        ctrl.save();
                        ctrl.invalidate();
                    }
                    Some(HitTarget::AddButton) => {
                        ctrl.submit_composer();
                    }
                    Some(HitTarget::ClearCompleted(h)) => {
                        if ctrl.store.clear_completed(h) > 0 {
                            ctrl.save();
                            ctrl.recompute_layout();
                            ctrl.invalidate();
                        }
                    }
                    Some(HitTarget::TaskCheckbox(id)) => {
                        if ctrl.store.toggle_done(id) {
                            ctrl.save();
                            ctrl.recompute_layout();
                            ctrl.invalidate();
                        }
                    }
                    Some(HitTarget::TaskSwap(id)) => {
                        if ctrl.store.toggle_horizon(id) {
                            ctrl.save();
                            ctrl.recompute_layout();
                            ctrl.invalidate();
                        }
                    }
                    Some(HitTarget::TaskEdit(id)) => {
                        ctrl.begin_inline_edit(id);
                    }
                    Some(HitTarget::TaskDelete(id)) => {
                        if ctrl.store.delete_task(id) {
                            ctrl.save();
                            ctrl.recompute_layout();
                            ctrl.invalidate();
                        }
                    }
                    Some(HitTarget::TaskBody(id)) => {
                        if ctrl.store.find_task(id).map(|t| !t.done).unwrap_or(false) {
                            ctrl.drag = Some(DragState {
                                task_id: id,
                                start_x: px,
                                start_y: py,
                                cur_x: px,
                                cur_y: py,
                                active: false,
                            });
                            windows_sys::Win32::UI::Input::KeyboardAndMouse::SetCapture(hwnd);
                        }
                    }
                    _ => {}
                }
            }
            0
        }
        WM_LBUTTONUP => {
            if let Some(ctrl) = get_ctrl(hwnd) {
                if let Some(drag) = ctrl.drag.take() {
                    windows_sys::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture();
                    if drag.active {
                        if let Some((target_h, target_idx, _, _)) =
                            ctrl.compute_drop_slot(drag.cur_x, drag.cur_y)
                        {
                            if ctrl.store.reorder_task(drag.task_id, target_h, target_idx) {
                                ctrl.save();
                                ctrl.recompute_layout();
                            }
                        }
                        ctrl.invalidate();
                    }
                }
            }
            0
        }
        WM_LBUTTONDBLCLK => {
            if let Some(ctrl) = get_ctrl(hwnd) {
                let px = (lparam & 0xFFFF) as i16 as i32;
                let py = ((lparam >> 16) & 0xFFFF) as i16 as i32;
                if let Some(HitTarget::TaskBody(id)) = ctrl.layout.hit_test(px, py) {
                    ctrl.begin_inline_edit(id);
                }
            }
            0
        }
        WM_MOUSEWHEEL => {
            if let Some(ctrl) = get_ctrl(hwnd) {
                let delta = ((wparam >> 16) as i16) as i32;
                let step = -delta * scale(40, ctrl.dpi) / 120;

                let screen_x = (lparam & 0xFFFF) as i16 as i32;
                let screen_y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
                let mut pt = POINT {
                    x: screen_x,
                    y: screen_y,
                };
                ScreenToClient(hwnd, &mut pt);

                if ctrl.layout.two_columns {
                    for col in &ctrl.layout.columns {
                        if col.bounds.contains(pt.x, pt.y) {
                            match col.horizon {
                                Horizon::Short => {
                                    ctrl.scroll_short =
                                        (ctrl.scroll_short + step).clamp(0, col.max_scroll);
                                }
                                Horizon::Medium => {
                                    ctrl.scroll_medium =
                                        (ctrl.scroll_medium + step).clamp(0, col.max_scroll);
                                }
                            }
                        }
                    }
                } else if let Some(col) = ctrl.layout.columns.first() {
                    let s_ref = match ctrl.store.state.active_view {
                        FilterView::Medium => &mut ctrl.scroll_medium,
                        _ => &mut ctrl.scroll_short,
                    };
                    *s_ref = (*s_ref + step).clamp(0, col.max_scroll);
                }
                ctrl.recompute_layout();
                ctrl.invalidate();
            }
            0
        }
        WM_KEYDOWN => {
            if let Some(ctrl) = get_ctrl(hwnd) {
                let vk = wparam as u32;
                if vk == VK_ESCAPE as u32 {
                    if ctrl.editing_task_id.is_some() {
                        ctrl.cancel_inline_edit();
                    } else {
                        PostMessageW(hwnd, WM_CLOSE, 0, 0);
                    }
                    return 0;
                }
                if ctrl.handle_global_shortcut(vk) {
                    return 0;
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_CLOSE => {
            if let Some(ctrl) = get_ctrl(hwnd) {
                let mut wr: RECT = std::mem::zeroed();
                if GetWindowRect(hwnd, &mut wr) != 0 {
                    let w = wr.right - wr.left;
                    let h = wr.bottom - wr.top;
                    if w >= 360 && h >= 280 {
                        ctrl.store.state.window_rect = Some([wr.left, wr.top, w, h]);
                    }
                }
                ctrl.save();
            }
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppController;
            if !ptr.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                drop(Box::from_raw(ptr));
            }
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn run() {
    let class_name = to_wide("PlazoTodoWindowClass");
    let mutex_name = to_wide("Local\\PlazoTodoSingleInstance");

    let mutex = unsafe { CreateMutexW(std::ptr::null(), 1, mutex_name.as_ptr()) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe {
            let existing = FindWindowW(class_name.as_ptr(), std::ptr::null());
            if !existing.is_null() {
                ShowWindow(existing, SW_RESTORE);
                SetForegroundWindow(existing);
            }
            if !mutex.is_null() {
                CloseHandle(mutex);
            }
        }
        return;
    }

    let data_path = resolve_data_path();
    let state = load_state(&data_path);
    let store = TodoStore::new(state);

    let hinst = unsafe { GetModuleHandleW(std::ptr::null()) };
    let icon_big: HICON = create_app_icon(32);
    let icon_small: HICON = create_app_icon(16);

    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS,
        lpfnWndProc: Some(wnd_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: hinst,
        hIcon: icon_big,
        hCursor: unsafe { LoadCursorW(std::ptr::null_mut(), IDC_ARROW) },
        hbrBackground: std::ptr::null_mut(),
        lpszMenuName: std::ptr::null(),
        lpszClassName: class_name.as_ptr(),
        hIconSm: icon_small,
    };

    if unsafe { RegisterClassExW(&wc) } == 0 {
        unsafe {
            if !icon_big.is_null() {
                DestroyIcon(icon_big);
            }
            if !icon_small.is_null() {
                DestroyIcon(icon_small);
            }
            if !mutex.is_null() {
                CloseHandle(mutex);
            }
        }
        return;
    }

    let default_w = 880;
    let default_h = 620;
    let (mut win_x, mut win_y, mut win_w, mut win_h) = unsafe {
        let sw = GetSystemMetrics(SM_CXSCREEN);
        let sh = GetSystemMetrics(SM_CYSCREEN);
        ((sw - default_w) / 2, (sh - default_h) / 2, default_w, default_h)
    };

    if let Some([rx, ry, rw, rh]) = store.state.window_rect {
        if rw >= 400 && rh >= 320 {
            let r = RECT {
                left: rx,
                top: ry,
                right: rx + rw,
                bottom: ry + rh,
            };
            if unsafe { MonitorFromRect(&r, MONITOR_DEFAULTTONULL) } != std::ptr::null_mut() {
                win_x = rx;
                win_y = ry;
                win_w = rw;
                win_h = rh;
            }
        }
    }

    let ctrl_box = Box::new(AppController::new(
        std::ptr::null_mut(),
        data_path,
        store,
        96,
    ));
    let ctrl_ptr = Box::into_raw(ctrl_box);

    let title = to_wide("Plazo — Corto y mediano plazo");
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            win_x,
            win_y,
            win_w,
            win_h,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            ctrl_ptr.cast(),
        )
    };

    if hwnd.is_null() {
        unsafe {
            drop(Box::from_raw(ctrl_ptr));
            if !icon_big.is_null() {
                DestroyIcon(icon_big);
            }
            if !icon_small.is_null() {
                DestroyIcon(icon_small);
            }
            if !mutex.is_null() {
                CloseHandle(mutex);
            }
        }
        return;
    }

    unsafe {
        let dpi = GetDpiForWindow(hwnd) as i32;
        if dpi > 0 {
            if let Some(ctrl) = get_ctrl(hwnd) {
                ctrl.dpi = dpi;
                ctrl.recompute_layout();
            }
        }
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
        if let Some(ctrl) = get_ctrl(hwnd) {
            SetFocus(ctrl.edit_title);
        }
    }

    let mut msg: MSG = unsafe { std::mem::zeroed() };
    unsafe {
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if !icon_big.is_null() {
            DestroyIcon(icon_big);
        }
        if !icon_small.is_null() {
            DestroyIcon(icon_small);
        }
        if !mutex.is_null() {
            CloseHandle(mutex);
        }
    }
}

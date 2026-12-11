use crate::anim::{ease_out_cubic, AnimEngine};
use crate::gdi::{
    create_app_icon, create_ui_font, draw_text, draw_wrapped_text, measure_wrapped_text_height,
    GpCanvas, MemCanvas, UiBrush, UiFont,
};
use crate::layout::{scale, AppLayout, HitTarget, SectionKind};
use crate::model::{parse_smart_input, FilterView, Horizon, TaskStatus, ThemeMode, TodoStore};
use crate::storage::{load_state, resolve_data_path, save_state};
use crate::theme::{Color, Theme};
use std::path::PathBuf;
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, EndPaint, GetDC, IntersectClipRect, InvalidateRect, MonitorFromRect,
    ReleaseDC, RestoreDC, SaveDC, SetBkColor, SetTextColor, DT_CENTER, DT_LEFT, DT_RIGHT, HDC,
    MONITOR_DEFAULTTONULL, PAINTSTRUCT, SRCCOPY,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyState, SetCapture, SetFocus, ReleaseCapture, TrackMouseEvent, TME_LEAVE,
    TRACKMOUSEEVENT, VK_CONTROL, VK_DELETE, VK_DOWN, VK_ESCAPE, VK_MENU, VK_RETURN, VK_SHIFT,
    VK_SPACE, VK_TAB, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow,
    DispatchMessageW, FindWindowW, GetClientRect, GetMessageW, GetParent, GetSystemMetrics,
    GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW, IsIconic, KillTimer,
    LoadCursorW, MoveWindow, PostMessageW, PostQuitMessage, RegisterClassExW, SendMessageW,
    SetCursor, SetForegroundWindow, SetTimer, SetWindowLongPtrW, SetWindowPos, SetWindowTextW,
    ShowWindow, TranslateMessage, CREATESTRUCTW, CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW,
    ES_AUTOHSCROLL, ES_AUTOVSCROLL, ES_MULTILINE, GWLP_USERDATA, GWLP_WNDPROC, HICON, IDC_ARROW,
    IDC_HAND, MSG, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE, SWP_NOZORDER, SW_HIDE, SW_RESTORE,
    SW_SHOW, WM_CHAR, WM_CLEAR, WM_CLOSE, WM_COMMAND, WM_CREATE, WM_CTLCOLOREDIT, WM_CUT,
    WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND, WM_KEYDOWN, WM_KEYUP, WM_KILLFOCUS,
    WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT,
    WM_PASTE, WM_RBUTTONDOWN, WM_SETFONT, WM_SETFOCUS, WM_SETTEXT, WM_SIZE, WM_TIMER, WNDCLASSEXW,
    WNDPROC, WS_CHILD, WS_CLIPCHILDREN, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};

const ID_EDIT_TITLE: usize = 101;
const ID_EDIT_INLINE: usize = 103;
const TIMER_ANIM: usize = 1;
const EM_SETSEL: u32 = 0x00B1;
const EN_CHANGE: u16 = 0x0300;
const WM_MOUSELEAVE: u32 = 0x02A3;

#[link(name = "user32")]
extern "system" {
    fn HideCaret(hwnd: HWND) -> i32;
    fn ShowCaret(hwnd: HWND) -> i32;
}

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

fn is_shift_down() -> bool {
    unsafe { (GetKeyState(VK_SHIFT as i32) as u16 & 0x8000) != 0 }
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
            title: create_ui_font(s(21), 700, false),
            section: create_ui_font(s(12), 600, false),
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
    edit_inline: HWND,
    orig_proc_title: WNDPROC,
    orig_proc_inline: WNDPROC,

    input_text: String,
    manual_horizon: Option<Horizon>,
    editing_task_id: Option<u64>,
    inline_cancelling: bool,
    selected_task_id: Option<u64>,

    hover_target: Option<HitTarget>,
    tracking_mouse: bool,
    drag: Option<DragState>,

    anim: AnimEngine,
    timer_active: bool,
    layout: AppLayout,
}

impl AppController {
    fn new(hwnd: HWND, data_path: PathBuf, store: TodoStore, dpi: i32) -> Self {
        let theme = Theme::from_mode(store.state.theme);
        let fonts = Fonts::new(dpi);
        let brush_input = UiBrush::new(theme.input_bg);
        let brush_surface = UiBrush::new(theme.surface);
        let anim = AnimEngine::new(&store);
        let body_font = fonts.body.0;
        let strike_font = fonts.body_strike.0;
        let layout = AppLayout::compute(
            560,
            680,
            dpi,
            &store,
            0,
            "Auto · Pronto",
            false,
            &|text, max_w, is_done| {
                measure_wrapped_text_height(if is_done { strike_font } else { body_font }, text, max_w)
            },
        );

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
            edit_inline: std::ptr::null_mut(),
            orig_proc_title: None,
            orig_proc_inline: None,
            input_text: String::new(),
            manual_horizon: None,
            editing_task_id: None,
            inline_cancelling: false,
            selected_task_id: None,
            hover_target: None,
            tracking_mouse: false,
            drag: None,
            anim,
            timer_active: false,
            layout,
        }
    }

    fn save(&self) {
        let _ = save_state(&self.data_path, &self.store.state);
    }

    fn ensure_anim_timer(&mut self) {
        if !self.timer_active && !self.hwnd.is_null() {
            self.anim.reset_clock();
            unsafe {
                SetTimer(self.hwnd, TIMER_ANIM, 16, None);
            }
            self.timer_active = true;
        }
    }

    fn live_chip_info(&self) -> (String, Horizon, bool) {
        let parsed = parse_smart_input(&self.input_text, self.manual_horizon);
        let h = parsed.horizon;
        let is_manual = self.manual_horizon.is_some();
        let label = if !parsed.when_label.is_empty() {
            format!("{} · {}", h.label(), parsed.when_label)
        } else if is_manual {
            h.label().to_string()
        } else {
            format!("Auto · {}", h.label())
        };
        (label, h, is_manual || !parsed.when_label.is_empty())
    }

    fn refresh_theme(&mut self) {
        self.theme = Theme::from_mode(self.store.state.theme);
        self.brush_input = UiBrush::new(self.theme.input_bg);
        self.brush_surface = UiBrush::new(self.theme.surface);
        apply_dwm_dark_mode(self.hwnd, self.theme.mode == ThemeMode::Dark);
        unsafe {
            InvalidateRect(self.edit_title, std::ptr::null(), 1);
            InvalidateRect(self.edit_inline, std::ptr::null(), 1);
        }
    }

    fn recompute_layout(&mut self) {
        let mut rc: RECT = unsafe { std::mem::zeroed() };
        unsafe {
            GetClientRect(self.hwnd, &mut rc);
        }
        let w = (rc.right - rc.left).max(320);
        let h = (rc.bottom - rc.top).max(260);

        if self.fonts.dpi != self.dpi {
            self.fonts = Fonts::new(self.dpi);
            unsafe {
                SendMessageW(self.edit_title, WM_SETFONT, self.fonts.body.0 as usize, 1);
                SendMessageW(self.edit_inline, WM_SETFONT, self.fonts.body.0 as usize, 1);
            }
        }

        let (chip_text, _, _) = self.live_chip_info();
        let has_text = !self.input_text.trim().is_empty();
        let scroll_i = self.anim.scroll_current.round() as i32;
        let body_font = self.fonts.body.0;
        let strike_font = self.fonts.body_strike.0;
        let measure = |text: &str, max_w: i32, is_done: bool| -> i32 {
            measure_wrapped_text_height(if is_done { strike_font } else { body_font }, text, max_w)
        };

        let mut layout = AppLayout::compute(
            w,
            h,
            self.dpi,
            &self.store,
            scroll_i,
            &chip_text,
            has_text,
            &measure,
        );

        let clamped_target = self.anim.scroll_target.clamp(0.0, layout.max_scroll as f32);
        self.anim.scroll_target = clamped_target;
        let clamped_cur = self.anim.scroll_current.clamp(0.0, layout.max_scroll as f32);
        if (clamped_cur - self.anim.scroll_current).abs() > 0.5 {
            self.anim.scroll_current = clamped_cur;
            layout = AppLayout::compute(
                w,
                h,
                self.dpi,
                &self.store,
                clamped_cur.round() as i32,
                &chip_text,
                has_text,
                &measure,
            );
        }

        self.layout = layout;

        unsafe {
            let tr = self.layout.edit_title_rect;
            MoveWindow(self.edit_title, tr.x, tr.y, tr.w, tr.h, 1);

            if let Some(tid) = self.editing_task_id {
                if let Some(row) = self.layout.rows.iter().find(|r| r.task_id == tid) {
                    let ir = row.text_rect;
                    MoveWindow(
                        self.edit_inline,
                        ir.x,
                        ir.y,
                        ir.w.max(60),
                        ir.h.max(22),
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

    fn cycle_manual_horizon(&mut self) {
        self.manual_horizon = match self.manual_horizon {
            None => Some(Horizon::Short),
            Some(Horizon::Short) => Some(Horizon::Medium),
            Some(Horizon::Medium) => None,
        };
        self.recompute_layout();
        self.ensure_anim_timer();
        self.invalidate();
    }

    fn submit_composer(&mut self, start_doing: bool) {
        let raw = get_edit_text(self.edit_title);
        if let Some(id) = self
            .store
            .add_task_smart(&raw, self.manual_horizon, start_doing)
        {
            self.anim.on_task_added(id, false);
            self.input_text.clear();
            self.manual_horizon = None;
            set_edit_text(self.edit_title, "");
            unsafe {
                InvalidateRect(self.edit_title, std::ptr::null(), 1);
            }

            if !start_doing {
                if let Some(t) = self.store.find_task(id) {
                    match (self.store.state.active_view, t.horizon) {
                        (FilterView::Soon, Horizon::Medium)
                        | (FilterView::Later, Horizon::Short) => {
                            self.store.state.active_view = FilterView::All;
                        }
                        _ => {}
                    }
                }
            }
            self.anim.scroll_target = 0.0;
            self.save();
            self.recompute_layout();
            self.ensure_anim_timer();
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
            MoveWindow(
                self.edit_inline,
                ir.x,
                ir.y,
                ir.w.max(60),
                ir.h.max(22),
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
        if self.store.edit_task_smart(tid, &raw) {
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

    fn move_selection(&mut self, dir: i32) {
        if self.layout.rows.is_empty() {
            self.selected_task_id = None;
            return;
        }
        let ids: Vec<u64> = self.layout.rows.iter().map(|r| r.task_id).collect();
        let next = match self.selected_task_id.and_then(|id| ids.iter().position(|&x| x == id)) {
            Some(pos) => {
                if dir < 0 {
                    if pos == 0 { None } else { Some(ids[pos - 1]) }
                } else {
                    Some(ids[(pos + 1).min(ids.len() - 1)])
                }
            }
            None => {
                if dir > 0 { Some(ids[0]) } else { Some(*ids.last().unwrap()) }
            }
        };
        self.selected_task_id = next;
        self.invalidate();
    }

    fn handle_global_shortcut(&mut self, vk: u32) -> bool {
        let ctrl = is_ctrl_down();
        let alt = is_alt_down();

        if ctrl && !alt && vk <= 255 {
            match vk as u8 {
                b'1' => {
                    self.manual_horizon = Some(Horizon::Short);
                    self.recompute_layout();
                    self.ensure_anim_timer();
                    self.invalidate();
                    return true;
                }
                b'2' => {
                    self.manual_horizon = Some(Horizon::Medium);
                    self.recompute_layout();
                    self.ensure_anim_timer();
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
                    self.ensure_anim_timer();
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
                    self.selected_task_id = None;
                    unsafe {
                        SetFocus(self.edit_title);
                    }
                    return true;
                }
                b'Z' => {
                    if self.store.undo() {
                        self.save();
                        self.recompute_layout();
                        self.ensure_anim_timer();
                        self.invalidate();
                    }
                    return true;
                }
                _ => {}
            }
        }

        if alt && !ctrl && vk <= 255 {
            let new_view = match vk as u8 {
                b'1' => Some(FilterView::All),
                b'2' => Some(FilterView::Soon),
                b'3' => Some(FilterView::Later),
                _ => None,
            };
            if let Some(v) = new_view {
                self.store.state.active_view = v;
                self.save();
                self.recompute_layout();
                self.ensure_anim_timer();
                self.invalidate();
                return true;
            }
        }

        false
    }

    fn compute_drop_slot(&self, px: i32, py: i32) -> Option<(TaskStatus, Horizon, usize, i32)> {
        if !self.layout.body_rect.contains(px, py) {
            return None;
        }

        let mut chosen_section = SectionKind::Short;
        for sh in &self.layout.section_headers {
            if py >= sh.rect.y {
                chosen_section = sh.kind;
            }
        }
        // If no sections exist yet or above first section
        if let Some(first) = self.layout.section_headers.first() {
            if py < first.rect.y {
                chosen_section = first.kind;
            }
        }

        let (target_status, target_horizon) = match chosen_section {
            SectionKind::Doing => (TaskStatus::Doing, Horizon::Short),
            SectionKind::Short => (TaskStatus::Todo, Horizon::Short),
            SectionKind::Medium => (TaskStatus::Todo, Horizon::Medium),
        };

        let bucket_rows: Vec<&crate::layout::TaskRowLayout> = self
            .layout
            .rows
            .iter()
            .filter(|r| {
                r.status == target_status
                    && (target_status == TaskStatus::Doing || r.horizon == target_horizon)
            })
            .collect();

        if bucket_rows.is_empty() {
            return Some((target_status, target_horizon, 0, self.layout.body_rect.y + scale(30, self.dpi)));
        }

        for (idx, r) in bucket_rows.iter().enumerate() {
            let mid = r.row_rect.y + r.row_rect.h / 2;
            if py < mid {
                return Some((target_status, target_horizon, idx, r.row_rect.y - scale(2, self.dpi)));
            }
        }
        let last = bucket_rows.last().unwrap();
        Some((
            target_status,
            target_horizon,
            bucket_rows.len(),
            last.row_rect.bottom() + scale(2, self.dpi),
        ))
    }

    fn hovered_task_id(&self) -> Option<u64> {
        match self.hover_target {
            Some(HitTarget::TaskCheckbox(id))
            | Some(HitTarget::TaskToggleDoing(id))
            | Some(HitTarget::TaskSwapHorizon(id))
            | Some(HitTarget::TaskDelete(id))
            | Some(HitTarget::TaskBody(id)) => Some(id),
            _ => None,
        }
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

        if let Some(cp) = self.layout.count_pill_rect {
            let cnt_str = format!("{}", self.store.active_count());
            gp.fill_rounded_rect(
                cp.x as f32,
                cp.y as f32,
                cp.w as f32,
                cp.h as f32,
                s(11) as f32,
                t.surface,
            );
            draw_text(
                mem.hdc,
                self.fonts.small.0,
                &cnt_str,
                cp.x,
                cp.y,
                cp.right(),
                cp.bottom(),
                t.text_muted,
                DT_CENTER,
            );
        }

        // Animated sliding filter tab pill
        let target_tab = self.layout.tab_rect_for(self.store.state.active_view);
        let tab_x = if self.anim.tab_initialized {
            self.anim.tab_x
        } else {
            target_tab.x as f32
        };
        let tab_w = if self.anim.tab_initialized {
            self.anim.tab_w
        } else {
            target_tab.w as f32
        };
        gp.fill_rounded_rect(
            tab_x,
            target_tab.y as f32,
            tab_w,
            target_tab.h as f32,
            s(8) as f32,
            t.surface_hover,
        );

        for (view, rect, label) in [
            (FilterView::All, self.layout.tab_all_rect, "Todo"),
            (FilterView::Soon, self.layout.tab_soon_rect, "Pronto"),
            (FilterView::Later, self.layout.tab_later_rect, "Más adelante"),
        ] {
            let active = self.store.state.active_view == view;
            let hovered = self.hover_target == Some(HitTarget::ViewTab(view));
            if !active && hovered {
                gp.fill_rounded_rect(
                    rect.x as f32,
                    rect.y as f32,
                    rect.w as f32,
                    rect.h as f32,
                    s(8) as f32,
                    t.surface.with_alpha(150),
                );
            }
            draw_text(
                mem.hdc,
                if active { self.fonts.pill.0 } else { self.fonts.small.0 },
                label,
                rect.x,
                rect.y,
                rect.right(),
                rect.bottom(),
                if active { t.text } else { t.text_muted },
                DT_CENTER,
            );
        }

        // Theme toggle button
        let tb = self.layout.theme_btn_rect;
        let tb_hovered = self.hover_target == Some(HitTarget::ToggleTheme);
        if tb_hovered {
            gp.fill_rounded_rect(
                tb.x as f32,
                tb.y as f32,
                tb.w as f32,
                tb.h as f32,
                s(8) as f32,
                t.surface_hover,
            );
        }
        let tcx = (tb.x + tb.w / 2) as f32;
        let tcy = (tb.y + tb.h / 2) as f32;
        match t.mode {
            ThemeMode::Dark => gp.draw_sun_icon(tcx, tcy, s(8) as f32, t.short_accent, 1.6),
            ThemeMode::Light => gp.draw_moon_icon(tcx, tcy, s(8) as f32, t.text_muted, 1.6),
        }

        // Composer pill
        let comp = self.layout.composer_rect;
        let border_col = t.border.lerp(t.border_focus, self.anim.composer_focus);
        gp.fill_and_stroke_rounded_rect(
            comp.x as f32,
            comp.y as f32,
            comp.w as f32,
            comp.h as f32,
            s(14) as f32,
            t.input_bg,
            border_col,
            1.0 + self.anim.composer_focus * 0.5,
        );

        let plus_col = t.text_muted.lerp(t.text, self.anim.composer_focus * 0.6);
        gp.draw_plus_icon(
            (self.layout.plus_icon_rect.x + self.layout.plus_icon_rect.w / 2) as f32,
            (self.layout.plus_icon_rect.y + self.layout.plus_icon_rect.h / 2) as f32,
            s(5) as f32,
            plus_col,
            1.7,
        );

        // Live smart horizon chip
        let (chip_label, chip_horizon, chip_active) = self.live_chip_info();
        let cc = self.layout.composer_chip_rect;
        let chip_hov = self.hover_target == Some(HitTarget::ComposerChip);
        let (chip_bg, chip_txt, chip_border) = if chip_active || chip_hov {
            match chip_horizon {
                Horizon::Short => (t.short_pill_bg, t.short_pill_text, t.short_accent.with_alpha(130)),
                Horizon::Medium => (t.medium_pill_bg, t.medium_pill_text, t.medium_accent.with_alpha(130)),
            }
        } else {
            (t.surface, t.text_muted, t.border)
        };
        gp.fill_and_stroke_rounded_rect(
            cc.x as f32,
            cc.y as f32,
            cc.w as f32,
            cc.h as f32,
            s(14) as f32,
            chip_bg,
            chip_border,
            1.0,
        );
        draw_text(
            mem.hdc,
            self.fonts.pill.0,
            &chip_label,
            cc.x + s(8),
            cc.y,
            cc.right() - s(8),
            cc.bottom(),
            chip_txt,
            DT_CENTER,
        );

        // Return submit button (when text present)
        if self.layout.add_btn_rect.w > 0 {
            let ab = self.layout.add_btn_rect;
            let ab_hov = self.hover_target == Some(HitTarget::AddButton);
            let accent = match chip_horizon {
                Horizon::Short => t.short_accent,
                Horizon::Medium => t.medium_accent,
            };
            let alpha = (self.anim.submit_vis * 255.0).round().clamp(40.0, 255.0) as u8;
            let btn_bg = if ab_hov {
                accent
            } else {
                accent.with_alpha(alpha)
            };
            gp.fill_rounded_rect(
                ab.x as f32,
                ab.y as f32,
                ab.w as f32,
                ab.h as f32,
                s(10) as f32,
                btn_bg,
            );
            gp.draw_return_icon(
                (ab.x + ab.w / 2) as f32,
                (ab.y + ab.h / 2) as f32,
                s(6) as f32,
                Color::rgb(0x10, 0x13, 0x18),
                1.8,
            );
        }

        // Scrollable task stream (clipped)
        let saved_dc = unsafe { SaveDC(mem.hdc) };
        unsafe {
            let b = self.layout.body_rect;
            IntersectClipRect(mem.hdc, b.x - s(4), b.y, b.right() + s(4), b.bottom());
        }

        // Section headers
        for sh in &self.layout.section_headers {
            if sh.rect.bottom() < self.layout.body_rect.y
                || sh.rect.y > self.layout.body_rect.bottom()
            {
                continue;
            }
            let (dot_col, label) = match sh.kind {
                SectionKind::Doing => (t.doing_accent, "EN CURSO"),
                SectionKind::Short => (t.short_accent, "PRONTO"),
                SectionKind::Medium => (t.medium_accent, "MÁS ADELANTE"),
            };
            gp.fill_circle(
                (sh.rect.x + s(6)) as f32,
                (sh.rect.y + sh.rect.h / 2) as f32,
                s(3) as f32,
                dot_col,
            );
            draw_text(
                mem.hdc,
                self.fonts.section.0,
                label,
                sh.rect.x + s(16),
                sh.rect.y,
                sh.rect.right() - s(36),
                sh.rect.bottom(),
                t.text_muted,
                DT_LEFT,
            );
            let cnt_str = format!("{}", sh.count);
            draw_text(
                mem.hdc,
                self.fonts.small.0,
                &cnt_str,
                sh.rect.right() - s(32),
                sh.rect.y,
                sh.rect.right() - s(4),
                sh.rect.bottom(),
                t.text_muted,
                DT_RIGHT,
            );
        }

        // Empty state
        if let Some(er) = self.layout.empty_rect {
            gp.stroke_rounded_rect(
                er.x as f32,
                er.y as f32,
                er.w as f32,
                er.h as f32,
                s(14) as f32,
                t.border,
                1.0,
            );
            draw_text(
                mem.hdc,
                self.fonts.body.0,
                "Todo despejado. Escribí arriba lo próximo que quieras recordar.",
                er.x + s(16),
                er.y,
                er.right() - s(16),
                er.bottom(),
                t.text_muted,
                DT_CENTER,
            );
        }

        // Completed collapsible header
        if let Some(ch) = &self.layout.completed_header {
            if ch.rect.bottom() >= self.layout.body_rect.y
                && ch.rect.y <= self.layout.body_rect.bottom()
            {
                let hov = self.hover_target == Some(HitTarget::ToggleCompletedSection);
                if hov {
                    gp.fill_rounded_rect(
                        ch.rect.x as f32,
                        ch.rect.y as f32,
                        ch.rect.w as f32,
                        ch.rect.h as f32,
                        s(8) as f32,
                        t.surface_hover.with_alpha(120),
                    );
                }
                gp.draw_chevron(
                    (ch.rect.x + s(10)) as f32,
                    (ch.rect.y + ch.rect.h / 2) as f32,
                    s(5) as f32,
                    self.store.state.show_completed,
                    t.text_muted,
                    1.6,
                );
                let lbl = format!("Completadas ({})", ch.count);
                draw_text(
                    mem.hdc,
                    self.fonts.small.0,
                    &lbl,
                    ch.rect.x + s(22),
                    ch.rect.y,
                    ch.clear_rect.x - s(8),
                    ch.rect.bottom(),
                    t.text_muted,
                    DT_LEFT,
                );
                if self.store.state.show_completed {
                    let clear_hov = self.hover_target == Some(HitTarget::ClearCompleted);
                    if clear_hov {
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
                        if clear_hov { t.danger } else { t.text_muted },
                        DT_CENTER,
                    );
                }
            }
        }

        // Task rows with smooth animations
        let dragging_id = self
            .drag
            .as_ref()
            .and_then(|d| if d.active { Some(d.task_id) } else { None });
        let pulse = 0.5 + 0.5 * self.anim.doing_phase.sin();

        for r in &self.layout.rows {
            if r.row_rect.bottom() < self.layout.body_rect.y
                || r.row_rect.y > self.layout.body_rect.bottom()
            {
                continue;
            }
            let Some(task) = self.store.find_task(r.task_id) else {
                continue;
            };

            let anim = self.anim.task_anim(r.task_id, r.status == TaskStatus::Done);
            let appear_ease = ease_out_cubic(anim.appear);
            let slide_y = ((1.0 - appear_ease) * s(10) as f32).round() as i32;
            let row_y = r.row_rect.y + slide_y;

            let is_dragged = dragging_id == Some(r.task_id);
            let is_selected = self.selected_task_id == Some(r.task_id);
            let is_doing = r.status == TaskStatus::Doing;
            let is_done = r.status == TaskStatus::Done;

            let base_bg = if is_doing {
                t.doing_bg
            } else {
                t.bg
            };
            let hover_bg = if is_doing {
                t.doing_bg.lerp(t.surface_hover, 0.7)
            } else {
                t.surface_hover
            };
            let row_bg = if is_dragged {
                t.bg
            } else {
                base_bg.lerp(hover_bg, anim.hover.max(if is_selected { 0.7 } else { 0.0 }))
            };

            if is_doing {
                let border_col = t
                    .doing_accent
                    .with_alpha((90.0 + pulse * 55.0) as u8);
                gp.fill_and_stroke_rounded_rect(
                    r.row_rect.x as f32,
                    row_y as f32,
                    r.row_rect.w as f32,
                    r.row_rect.h as f32,
                    s(12) as f32,
                    row_bg,
                    border_col,
                    1.2,
                );
                // Left active accent bar
                gp.fill_rounded_rect(
                    (r.row_rect.x + s(2)) as f32,
                    (row_y + s(10)) as f32,
                    s(3) as f32,
                    (r.row_rect.h - s(20)) as f32,
                    1.5,
                    t.doing_accent,
                );
            } else if anim.hover > 0.02 || is_selected || is_dragged {
                let alpha = (anim.hover.max(if is_selected { 0.8 } else { 0.0 }) * 255.0) as u8;
                gp.fill_rounded_rect(
                    r.row_rect.x as f32,
                    row_y as f32,
                    r.row_rect.w as f32,
                    r.row_rect.h as f32,
                    s(12) as f32,
                    row_bg.with_alpha(alpha),
                );
                if is_selected {
                    gp.stroke_rounded_rect(
                        r.row_rect.x as f32,
                        row_y as f32,
                        r.row_rect.w as f32,
                        r.row_rect.h as f32,
                        s(12) as f32,
                        t.border_focus,
                        1.0,
                    );
                }
            }

            // Checkbox
            let cb = r.checkbox_rect;
            let cb_cx = (cb.x + cb.w / 2) as f32;
            let cb_cy = (cb.y + slide_y + cb.h / 2) as f32;
            let pop_scale = 1.0 + (anim.pop * std::f32::consts::PI).sin() * 0.18;
            let cb_rad = (cb.w / 2 - s(2)) as f32 * pop_scale;
            let cb_hov = self.hover_target == Some(HitTarget::TaskCheckbox(r.task_id));

            if is_done || anim.check_t > 0.05 {
                let fill_col = t.surface.lerp(t.done_green, anim.check_t);
                gp.fill_circle(cb_cx, cb_cy, cb_rad, fill_col);
                gp.draw_checkmark_progress(
                    cb_cx,
                    cb_cy,
                    cb_rad * 1.15,
                    Color::rgb(255, 255, 255),
                    2.0,
                    anim.check_t,
                );
            } else if is_doing {
                let halo_r = cb_rad + s(2) as f32 * (0.4 + 0.6 * pulse);
                gp.stroke_circle(
                    cb_cx,
                    cb_cy,
                    halo_r,
                    t.doing_accent.with_alpha((60.0 + pulse * 80.0) as u8),
                    1.3,
                );
                gp.stroke_circle(cb_cx, cb_cy, cb_rad, t.doing_accent, 1.8);
                gp.fill_circle(cb_cx, cb_cy, cb_rad * 0.36, t.doing_accent);
            } else {
                let ring_col = if cb_hov {
                    match r.horizon {
                        Horizon::Short => t.short_accent,
                        Horizon::Medium => t.medium_accent,
                    }
                } else {
                    t.text_muted
                };
                gp.stroke_circle(cb_cx, cb_cy, cb_rad, ring_col, 1.6);
            }

            // Task title (multi-line wrapped, never truncated)
            if self.editing_task_id != Some(r.task_id) {
                let title_col = if is_done {
                    t.text_done
                } else {
                    t.text.with_alpha((appear_ease * 255.0).round() as u8)
                };
                draw_wrapped_text(
                    mem.hdc,
                    if is_done { self.fonts.body_strike.0 } else { self.fonts.body.0 },
                    &task.title,
                    r.text_rect.x,
                    r.text_rect.y + slide_y,
                    r.text_rect.right(),
                    r.text_rect.bottom() + slide_y + scale(8, self.dpi),
                    title_col,
                );
            }

            // When pill
            if let Some(wr) = r.when_rect {
                let (pill_bg, pill_txt) = if is_done {
                    (t.surface, t.text_done)
                } else if is_doing {
                    (t.doing_pill_bg, t.doing_pill_text)
                } else {
                    match r.horizon {
                        Horizon::Short => (t.short_pill_bg, t.short_pill_text),
                        Horizon::Medium => (t.medium_pill_bg, t.medium_pill_text),
                    }
                };
                gp.fill_rounded_rect(
                    wr.x as f32,
                    (wr.y + slide_y) as f32,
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
                    wr.y + slide_y,
                    wr.right() - s(6),
                    wr.bottom() + slide_y,
                    pill_txt,
                    DT_CENTER,
                );
            }

            // Hover action buttons (fade in with anim.hover)
            if anim.hover > 0.05 {
                let a = (anim.hover * 255.0).round() as u8;
                let doing_hov = self.hover_target == Some(HitTarget::TaskToggleDoing(r.task_id));
                let swap_hov = self
                    .hover_target
                    .map(|ht| ht == HitTarget::TaskSwapHorizon(r.task_id))
                    .unwrap_or(false);
                let del_hov = self.hover_target == Some(HitTarget::TaskDelete(r.task_id));

                let d_rect = r.doing_rect;
                if doing_hov {
                    gp.fill_rounded_rect(
                        d_rect.x as f32,
                        (d_rect.y + slide_y) as f32,
                        d_rect.w as f32,
                        d_rect.h as f32,
                        s(7) as f32,
                        t.surface,
                    );
                }
                let d_col = if doing_hov { t.doing_accent } else { t.text_muted.with_alpha(a) };
                if is_doing {
                    gp.draw_pause_icon(
                        (d_rect.x + d_rect.w / 2) as f32,
                        (d_rect.y + slide_y + d_rect.h / 2) as f32,
                        s(5) as f32,
                        d_col,
                        1.6,
                    );
                } else {
                    gp.draw_play_icon(
                        (d_rect.x + d_rect.w / 2) as f32,
                        (d_rect.y + slide_y + d_rect.h / 2) as f32,
                        s(5) as f32,
                        d_col,
                        1.5,
                    );
                }

                if let Some(sw) = r.swap_rect {
                    if swap_hov {
                        gp.fill_rounded_rect(
                            sw.x as f32,
                            (sw.y + slide_y) as f32,
                            sw.w as f32,
                            sw.h as f32,
                            s(7) as f32,
                            t.surface,
                        );
                    }
                    gp.draw_swap_icon(
                        (sw.x + sw.w / 2) as f32,
                        (sw.y + slide_y + sw.h / 2) as f32,
                        s(5) as f32,
                        if swap_hov { t.text } else { t.text_muted.with_alpha(a) },
                        1.4,
                    );
                }

                let del_r = r.delete_rect;
                if del_hov {
                    gp.fill_rounded_rect(
                        del_r.x as f32,
                        (del_r.y + slide_y) as f32,
                        del_r.w as f32,
                        del_r.h as f32,
                        s(7) as f32,
                        t.surface,
                    );
                }
                gp.draw_close_icon(
                    (del_r.x + del_r.w / 2) as f32,
                    (del_r.y + slide_y + del_r.h / 2) as f32,
                    s(4) as f32,
                    if del_hov { t.danger } else { t.text_muted.with_alpha(a) },
                    1.5,
                );
            }
        }

        // Drag insertion line + ghost
        if let Some(drag) = &self.drag {
            if drag.active {
                if let Some((target_status, target_h, _, line_y)) =
                    self.compute_drop_slot(drag.cur_x, drag.cur_y)
                {
                    let line_col = match target_status {
                        TaskStatus::Doing => t.doing_accent,
                        _ => match target_h {
                            Horizon::Short => t.short_accent,
                            Horizon::Medium => t.medium_accent,
                        },
                    };
                    gp.fill_rounded_rect(
                        self.layout.body_rect.x as f32,
                        line_y as f32,
                        self.layout.body_rect.w as f32,
                        2.5,
                        1.0,
                        line_col,
                    );
                }
                if let Some(task) = self.store.find_task(drag.task_id) {
                    let gw = s(230);
                    let gh = s(36);
                    let gx = drag.cur_x - gw / 2;
                    let gy = drag.cur_y - gh / 2;
                    gp.fill_and_stroke_rounded_rect(
                        gx as f32,
                        gy as f32,
                        gw as f32,
                        gh as f32,
                        s(10) as f32,
                        t.surface_hover.with_alpha(235),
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

        // Quiet footer
        let footer_text = self.store.status_toast.as_deref().unwrap_or(
            "Enter: agregar  ·  Shift+Enter: En curso  ·  Tab: plazo  ·  Clic der.: Haciendo  ·  Esc: cerrar",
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
            20,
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

fn draw_placeholder_if_empty(hwnd: HWND, ctrl: &AppController) {
    unsafe {
        if GetWindowTextLengthW(hwnd) != 0 {
            return;
        }
        let hdc = GetDC(hwnd);
        if hdc.is_null() {
            return;
        }
        let mut rc: RECT = std::mem::zeroed();
        GetClientRect(hwnd, &mut rc);
        let focused = GetFocus() == hwnd;
        let col = if focused {
            ctrl.theme.text_muted.with_alpha(180)
        } else {
            ctrl.theme.text_muted
        };
        HideCaret(hwnd);
        draw_text(
            hdc,
            ctrl.fonts.body.0,
            "Nueva tarea... (ej: Sacar a Mora hoy)",
            rc.left + 1,
            rc.top,
            rc.right,
            rc.bottom,
            col,
            DT_LEFT,
        );
        ShowCaret(hwnd);
        ReleaseDC(hwnd, hdc);
    }
}

unsafe extern "system" fn edit_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let parent = GetParent(hwnd);
    let Some(ctrl) = get_ctrl(parent) else {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    };

    let orig = if hwnd == ctrl.edit_title {
        ctrl.orig_proc_title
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
                    ctrl.submit_composer(is_shift_down());
                }
                return 0;
            }
            if vk == VK_TAB as u32 && hwnd == ctrl.edit_title {
                ctrl.cycle_manual_horizon();
                return 0;
            }
            if vk == VK_ESCAPE as u32 {
                if hwnd == ctrl.edit_inline {
                    ctrl.cancel_inline_edit();
                } else if !get_edit_text(hwnd).is_empty() {
                    ctrl.input_text.clear();
                    set_edit_text(hwnd, "");
                    InvalidateRect(hwnd, std::ptr::null(), 1);
                    ctrl.recompute_layout();
                    ctrl.ensure_anim_timer();
                    ctrl.invalidate();
                } else if ctrl.selected_task_id.is_some() {
                    ctrl.selected_task_id = None;
                    ctrl.invalidate();
                } else {
                    PostMessageW(parent, WM_CLOSE, 0, 0);
                }
                return 0;
            }
            if hwnd == ctrl.edit_title && get_edit_text(hwnd).is_empty() {
                if vk == VK_UP as u32 {
                    ctrl.move_selection(-1);
                    return 0;
                }
                if vk == VK_DOWN as u32 {
                    ctrl.move_selection(1);
                    return 0;
                }
                if let Some(sel_id) = ctrl.selected_task_id {
                    if vk == VK_SPACE as u32 {
                        if ctrl.store.toggle_done(sel_id) {
                            let is_done = ctrl
                                .store
                                .find_task(sel_id)
                                .map(|t| t.is_done())
                                .unwrap_or(false);
                            ctrl.anim.on_task_status_changed(sel_id, is_done);
                            ctrl.save();
                            ctrl.recompute_layout();
                            ctrl.ensure_anim_timer();
                            ctrl.invalidate();
                        }
                        return 0;
                    }
                    if vk == VK_DELETE as u32 {
                        if ctrl.store.delete_task(sel_id) {
                            ctrl.selected_task_id = None;
                            ctrl.save();
                            ctrl.recompute_layout();
                            ctrl.ensure_anim_timer();
                            ctrl.invalidate();
                        }
                        return 0;
                    }
                }
            }
            if vk == b'Z' as u32 && is_ctrl_down() && !is_alt_down() {
                if hwnd != ctrl.edit_inline && get_edit_text(hwnd).is_empty() {
                    if ctrl.store.undo() {
                        ctrl.save();
                        ctrl.recompute_layout();
                        ctrl.ensure_anim_timer();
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
            if ch == b'\r' as u32 || ch == b'\n' as u32 || ch == b'\t' as u32 || ch == 27 {
                return 0;
            }
            if hwnd == ctrl.edit_title && ch == b' ' as u32 && ctrl.selected_task_id.is_some() && get_edit_text(hwnd).is_empty() {
                return 0;
            }
            if hwnd == ctrl.edit_title && ctrl.selected_task_id.is_some() {
                ctrl.selected_task_id = None;
            }
        }
        WM_KEYUP | WM_LBUTTONUP | WM_CUT | WM_PASTE | WM_CLEAR | WM_SETTEXT => {
            let res = CallWindowProcW(orig, hwnd, msg, wparam, lparam);
            if hwnd == ctrl.edit_title && GetWindowTextLengthW(hwnd) == 0 {
                InvalidateRect(hwnd, std::ptr::null(), 1);
            }
            return res;
        }
        WM_SETFOCUS => {
            let res = CallWindowProcW(orig, hwnd, msg, wparam, lparam);
            if hwnd == ctrl.edit_title {
                InvalidateRect(hwnd, std::ptr::null(), 1);
                ctrl.ensure_anim_timer();
                ctrl.invalidate();
            }
            return res;
        }
        WM_KILLFOCUS => {
            if hwnd == ctrl.edit_inline && !ctrl.inline_cancelling {
                ctrl.commit_inline_edit();
                return 0;
            }
            let res = CallWindowProcW(orig, hwnd, msg, wparam, lparam);
            if hwnd == ctrl.edit_title {
                InvalidateRect(hwnd, std::ptr::null(), 1);
                ctrl.ensure_anim_timer();
                ctrl.invalidate();
            }
            return res;
        }
        WM_PAINT => {
            let res = CallWindowProcW(orig, hwnd, msg, wparam, lparam);
            if hwnd == ctrl.edit_title {
                draw_placeholder_if_empty(hwnd, ctrl);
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
            let cs = &*(lparam as *const CREATESTRUCTW);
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
            ctrl.edit_inline = CreateWindowExW(
                0,
                edit_cls.as_ptr(),
                empty.as_ptr(),
                WS_CHILD | ES_MULTILINE as u32 | ES_AUTOVSCROLL as u32,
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
            SendMessageW(ctrl.edit_inline, WM_SETFONT, ctrl.fonts.body.0 as usize, 1);

            let orig_t = SetWindowLongPtrW(
                ctrl.edit_title,
                GWLP_WNDPROC,
                edit_subclass_proc as *const () as isize,
            );
            let orig_i = SetWindowLongPtrW(
                ctrl.edit_inline,
                GWLP_WNDPROC,
                edit_subclass_proc as *const () as isize,
            );
            ctrl.orig_proc_title = std::mem::transmute::<isize, WNDPROC>(orig_t);
            ctrl.orig_proc_inline = std::mem::transmute::<isize, WNDPROC>(orig_i);

            apply_dwm_dark_mode(hwnd, ctrl.theme.mode == ThemeMode::Dark);
            ctrl.recompute_layout();
            if !ctrl.store.doing_tasks().is_empty() {
                ctrl.ensure_anim_timer();
            }
            0
        }
        WM_COMMAND => {
            if let Some(ctrl) = get_ctrl(hwnd) {
                let code = ((wparam >> 16) & 0xFFFF) as u16;
                let child = lparam as HWND;
                if child == ctrl.edit_title && code == EN_CHANGE {
                    ctrl.input_text = get_edit_text(ctrl.edit_title);
                    if ctrl.input_text.is_empty() {
                        InvalidateRect(ctrl.edit_title, std::ptr::null(), 1);
                    }
                    ctrl.recompute_layout();
                    ctrl.ensure_anim_timer();
                    ctrl.invalidate();
                    return 0;
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_TIMER => {
            if wparam == TIMER_ANIM {
                if let Some(ctrl) = get_ctrl(hwnd) {
                    let hovered_id = ctrl.hovered_task_id();
                    let comp_focused = GetFocus() == ctrl.edit_title;
                    let has_text = !ctrl.input_text.trim().is_empty();
                    let target_tab = ctrl.layout.tab_rect_for(ctrl.store.state.active_view);
                    let unminimized = IsIconic(hwnd) == 0;

                    let prev_scroll = ctrl.anim.scroll_current.round() as i32;
                    let needs_more = ctrl.anim.tick(
                        &ctrl.store,
                        hovered_id,
                        comp_focused,
                        has_text,
                        target_tab,
                        unminimized,
                    );
                    let new_scroll = ctrl.anim.scroll_current.round() as i32;
                    if new_scroll != prev_scroll {
                        ctrl.recompute_layout();
                    }
                    ctrl.invalidate();
                    if !needs_more {
                        KillTimer(hwnd, TIMER_ANIM);
                        ctrl.timer_active = false;
                    }
                }
                return 0;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_ERASEBKGND => 1,
        WM_SIZE => {
            if let Some(ctrl) = get_ctrl(hwnd) {
                ctrl.recompute_layout();
                ctrl.anim.tab_initialized = false;
                ctrl.ensure_anim_timer();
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
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    suggested.left,
                    suggested.top,
                    suggested.right - suggested.left,
                    suggested.bottom - suggested.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                ctrl.anim.tab_initialized = false;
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
                    ctrl.ensure_anim_timer();
                    ctrl.invalidate();
                }

                let use_hand = matches!(
                    new_hover,
                    Some(HitTarget::ViewTab(_))
                        | Some(HitTarget::ToggleTheme)
                        | Some(HitTarget::ComposerChip)
                        | Some(HitTarget::AddButton)
                        | Some(HitTarget::ToggleCompletedSection)
                        | Some(HitTarget::ClearCompleted)
                        | Some(HitTarget::TaskCheckbox(_))
                        | Some(HitTarget::TaskToggleDoing(_))
                        | Some(HitTarget::TaskSwapHorizon(_))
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
                    ctrl.ensure_anim_timer();
                    ctrl.invalidate();
                }
            }
            0
        }
        WM_RBUTTONDOWN => {
            if let Some(ctrl) = get_ctrl(hwnd) {
                let px = (lparam & 0xFFFF) as i16 as i32;
                let py = ((lparam >> 16) & 0xFFFF) as i16 as i32;
                let target_id = match ctrl.layout.hit_test(px, py) {
                    Some(HitTarget::TaskCheckbox(id))
                    | Some(HitTarget::TaskBody(id))
                    | Some(HitTarget::TaskToggleDoing(id)) => Some(id),
                    _ => None,
                };
                if let Some(id) = target_id {
                    if ctrl.store.toggle_doing(id) {
                        ctrl.anim.on_task_status_changed(id, false);
                        ctrl.save();
                        ctrl.recompute_layout();
                        ctrl.ensure_anim_timer();
                        ctrl.invalidate();
                    }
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
                        ctrl.save();
                        ctrl.recompute_layout();
                        ctrl.ensure_anim_timer();
                        ctrl.invalidate();
                    }
                    Some(HitTarget::ToggleTheme) => {
                        ctrl.store.state.theme = ctrl.store.state.theme.toggled();
                        ctrl.refresh_theme();
                        ctrl.save();
                        ctrl.invalidate();
                    }
                    Some(HitTarget::ComposerChip) => {
                        ctrl.cycle_manual_horizon();
                        SetFocus(ctrl.edit_title);
                    }
                    Some(HitTarget::AddButton) => {
                        ctrl.submit_composer(is_shift_down());
                    }
                    Some(HitTarget::ToggleCompletedSection) => {
                        ctrl.store.state.show_completed = !ctrl.store.state.show_completed;
                        ctrl.save();
                        ctrl.recompute_layout();
                        ctrl.ensure_anim_timer();
                        ctrl.invalidate();
                    }
                    Some(HitTarget::ClearCompleted) => {
                        if ctrl.store.clear_completed() > 0 {
                            ctrl.save();
                            ctrl.recompute_layout();
                            ctrl.ensure_anim_timer();
                            ctrl.invalidate();
                        }
                    }
                    Some(HitTarget::TaskCheckbox(id)) => {
                        if ctrl.store.toggle_done(id) {
                            let is_done = ctrl
                                .store
                                .find_task(id)
                                .map(|t| t.is_done())
                                .unwrap_or(false);
                            ctrl.anim.on_task_status_changed(id, is_done);
                            ctrl.save();
                            ctrl.recompute_layout();
                            ctrl.ensure_anim_timer();
                            ctrl.invalidate();
                        }
                    }
                    Some(HitTarget::TaskToggleDoing(id)) => {
                        if ctrl.store.toggle_doing(id) {
                            ctrl.anim.on_task_status_changed(id, false);
                            ctrl.save();
                            ctrl.recompute_layout();
                            ctrl.ensure_anim_timer();
                            ctrl.invalidate();
                        }
                    }
                    Some(HitTarget::TaskSwapHorizon(id)) => {
                        if ctrl.store.toggle_horizon(id) {
                            ctrl.save();
                            ctrl.recompute_layout();
                            ctrl.ensure_anim_timer();
                            ctrl.invalidate();
                        }
                    }
                    Some(HitTarget::TaskDelete(id)) => {
                        if ctrl.store.delete_task(id) {
                            ctrl.save();
                            ctrl.recompute_layout();
                            ctrl.ensure_anim_timer();
                            ctrl.invalidate();
                        }
                    }
                    Some(HitTarget::TaskBody(id)) => {
                        if ctrl
                            .store
                            .find_task(id)
                            .map(|t| !t.is_done())
                            .unwrap_or(false)
                        {
                            ctrl.drag = Some(DragState {
                                task_id: id,
                                start_x: px,
                                start_y: py,
                                cur_x: px,
                                cur_y: py,
                                active: false,
                            });
                            SetCapture(hwnd);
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
                    ReleaseCapture();
                    if drag.active {
                        if let Some((target_status, target_h, target_idx, _)) =
                            ctrl.compute_drop_slot(drag.cur_x, drag.cur_y)
                        {
                            if ctrl
                                .store
                                .reorder_task(drag.task_id, target_status, target_h, target_idx)
                            {
                                ctrl.save();
                                ctrl.recompute_layout();
                                ctrl.ensure_anim_timer();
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
                let step = -(delta as f32) * scale(48, ctrl.dpi) as f32 / 120.0;
                ctrl.anim.scroll_target =
                    (ctrl.anim.scroll_target + step).clamp(0.0, ctrl.layout.max_scroll as f32);
                ctrl.ensure_anim_timer();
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
                if ctrl.timer_active {
                    KillTimer(hwnd, TIMER_ANIM);
                    ctrl.timer_active = false;
                }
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

    let default_w = 560;
    let default_h = 680;
    let (mut win_x, mut win_y, mut win_w, mut win_h) = unsafe {
        let sw = GetSystemMetrics(SM_CXSCREEN);
        let sh = GetSystemMetrics(SM_CYSCREEN);
        ((sw - default_w) / 2, (sh - default_h) / 2, default_w, default_h)
    };

    if let Some([rx, ry, rw, rh]) = store.state.window_rect {
        if rw >= 360 && rh >= 320 {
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

    let title = to_wide("Plazo");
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

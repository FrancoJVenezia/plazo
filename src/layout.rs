use crate::model::{FilterView, Horizon, Task, TodoStore};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(self) -> i32 {
        self.x + self.w
    }

    pub fn bottom(self) -> i32 {
        self.y + self.h
    }

    pub fn contains(self, px: i32, py: i32) -> bool {
        px >= self.x && px < self.right() && py >= self.y && py < self.bottom()
    }
}

pub fn scale(dip: i32, dpi: i32) -> i32 {
    (dip * dpi + 48) / 96
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitTarget {
    ViewTab(FilterView),
    ToggleCompleted,
    ToggleTheme,
    ComposerHorizon(Horizon),
    AddButton,
    ClearCompleted(Option<Horizon>),
    TaskCheckbox(u64),
    TaskSwap(u64),
    TaskEdit(u64),
    TaskDelete(u64),
    TaskBody(u64),
    ColumnArea(Horizon),
}

#[derive(Debug, Clone)]
pub struct TaskRowLayout {
    pub task_id: u64,
    pub horizon: Horizon,
    pub done: bool,
    pub row_rect: Rect,
    pub checkbox_rect: Rect,
    pub text_rect: Rect,
    pub when_rect: Option<Rect>,
    pub swap_rect: Rect,
    pub edit_rect: Rect,
    pub delete_rect: Rect,
}

#[derive(Debug, Clone)]
pub struct SectionHeaderLayout {
    pub horizon: Horizon,
    pub rect: Rect,
    pub pending_count: usize,
}

#[derive(Debug, Clone)]
pub struct CompletedHeaderLayout {
    pub horizon: Horizon,
    pub rect: Rect,
    pub count: usize,
    pub clear_rect: Rect,
}

#[derive(Debug, Clone)]
pub struct ColumnLayout {
    pub horizon: Horizon,
    pub bounds: Rect,
    pub max_scroll: i32,
}

#[derive(Debug, Clone)]
pub struct AppLayout {
    pub dpi: i32,
    pub client_w: i32,
    pub client_h: i32,
    pub two_columns: bool,

    // Header
    pub title_rect: Rect,
    pub count_pill_rect: Rect,
    pub tab_both_rect: Rect,
    pub tab_short_rect: Rect,
    pub tab_medium_rect: Rect,
    pub show_completed_rect: Rect,
    pub theme_btn_rect: Rect,

    // Composer
    pub composer_rect: Rect,
    pub edit_title_rect: Rect,
    pub divider_x: i32,
    pub edit_when_rect: Rect,
    pub comp_short_rect: Rect,
    pub comp_medium_rect: Rect,
    pub add_btn_rect: Rect,

    // Task area
    pub body_rect: Rect,
    pub columns: Vec<ColumnLayout>,
    pub section_headers: Vec<SectionHeaderLayout>,
    pub rows: Vec<TaskRowLayout>,
    pub completed_headers: Vec<CompletedHeaderLayout>,

    // Footer
    pub footer_rect: Rect,
}

impl AppLayout {
    pub fn compute(
        client_w: i32,
        client_h: i32,
        dpi: i32,
        store: &TodoStore,
        scroll_short: i32,
        scroll_medium: i32,
    ) -> Self {
        let s = |d: i32| scale(d, dpi);
        let pad = s(18);
        let two_columns =
            store.state.active_view == FilterView::Both && client_w >= s(720);

        // Header
        let header_h = s(48);
        let header_rect = Rect::new(pad, s(10), (client_w - pad * 2).max(100), header_h);
        let title_rect = Rect::new(header_rect.x, header_rect.y, s(76), header_h);
        let count_pill_rect = Rect::new(
            title_rect.right() + s(4),
            header_rect.y + s(12),
            s(84),
            s(24),
        );

        // Right controls: theme button + show_completed pill
        let theme_btn_size = s(32);
        let theme_btn_rect = Rect::new(
            header_rect.right() - theme_btn_size,
            header_rect.y + (header_h - theme_btn_size) / 2,
            theme_btn_size,
            theme_btn_size,
        );
        let show_completed_w = s(78);
        let show_completed_rect = Rect::new(
            theme_btn_rect.x - s(8) - show_completed_w,
            header_rect.y + s(9),
            show_completed_w,
            s(30),
        );

        // Segmented view tabs centered if enough space, else left of right controls
        let tab_w = s(68);
        let tabs_total_w = tab_w * 3 + s(8);
        let ideal_tabs_x = (client_w - tabs_total_w) / 2;
        let min_tabs_x = count_pill_rect.right() + s(12);
        let max_tabs_x = show_completed_rect.x - s(12) - tabs_total_w;
        let tabs_x = ideal_tabs_x.min(max_tabs_x).max(min_tabs_x);
        let tabs_y = header_rect.y + s(8);
        let tabs_h = s(32);

        let tab_both_rect = Rect::new(tabs_x + s(3), tabs_y + s(3), tab_w, tabs_h - s(6));
        let tab_short_rect = Rect::new(tab_both_rect.right() + s(1), tabs_y + s(3), tab_w, tabs_h - s(6));
        let tab_medium_rect = Rect::new(tab_short_rect.right() + s(1), tabs_y + s(3), tab_w, tabs_h - s(6));

        // Composer card
        let composer_y = header_rect.bottom() + s(8);
        let composer_h = s(50);
        let composer_rect = Rect::new(pad, composer_y, (client_w - pad * 2).max(200), composer_h);

        let add_btn_w = s(96);
        let add_btn_h = s(34);
        let add_btn_rect = Rect::new(
            composer_rect.right() - s(8) - add_btn_w,
            composer_rect.y + (composer_h - add_btn_h) / 2,
            add_btn_w,
            add_btn_h,
        );

        let comp_pill_w = s(64);
        let comp_pill_h = s(30);
        let comp_medium_rect = Rect::new(
            add_btn_rect.x - s(8) - comp_pill_w - s(3),
            composer_rect.y + (composer_h - comp_pill_h) / 2,
            comp_pill_w,
            comp_pill_h,
        );
        let comp_short_rect = Rect::new(
            comp_medium_rect.x - comp_pill_w,
            comp_medium_rect.y,
            comp_pill_w,
            comp_pill_h,
        );

        let when_w = if client_w >= s(640) { s(142) } else { s(104) };
        let edit_h = s(22);
        let edit_y = composer_rect.y + (composer_h - edit_h) / 2;
        let edit_when_rect = Rect::new(
            comp_short_rect.x - s(14) - when_w,
            edit_y,
            when_w,
            edit_h,
        );
        let divider_x = edit_when_rect.x - s(10);
        let edit_title_rect = Rect::new(
            composer_rect.x + s(14),
            edit_y,
            (divider_x - s(10) - (composer_rect.x + s(14))).max(60),
            edit_h,
        );

        // Footer
        let footer_h = s(28);
        let footer_rect = Rect::new(pad, client_h - footer_h - s(4), client_w - pad * 2, footer_h);

        // Body
        let body_y = composer_rect.bottom() + s(14);
        let body_h = (footer_rect.y - s(6) - body_y).max(60);
        let body_rect = Rect::new(pad, body_y, (client_w - pad * 2).max(100), body_h);

        let mut columns = Vec::new();
        let mut section_headers = Vec::new();
        let mut rows = Vec::new();
        let mut completed_headers = Vec::new();

        if two_columns {
            let col_gap = s(18);
            let col_w = (body_rect.w - col_gap) / 2;
            let left_bounds = Rect::new(body_rect.x, body_rect.y, col_w, body_rect.h);
            let right_bounds = Rect::new(
                body_rect.x + col_w + col_gap,
                body_rect.y,
                body_rect.w - col_w - col_gap,
                body_rect.h,
            );

            let (_ch_s, ms_s) = Self::layout_section_in_column(
                Horizon::Short,
                left_bounds,
                dpi,
                store,
                scroll_short,
                true,
                &mut section_headers,
                &mut rows,
                &mut completed_headers,
            );
            columns.push(ColumnLayout {
                horizon: Horizon::Short,
                bounds: left_bounds,
                max_scroll: ms_s,
            });

            let (_ch_m, ms_m) = Self::layout_section_in_column(
                Horizon::Medium,
                right_bounds,
                dpi,
                store,
                scroll_medium,
                true,
                &mut section_headers,
                &mut rows,
                &mut completed_headers,
            );
            columns.push(ColumnLayout {
                horizon: Horizon::Medium,
                bounds: right_bounds,
                max_scroll: ms_m,
            });
        } else {
            let horizons: Vec<Horizon> = match store.state.active_view {
                FilterView::Both => vec![Horizon::Short, Horizon::Medium],
                FilterView::Short => vec![Horizon::Short],
                FilterView::Medium => vec![Horizon::Medium],
            };
            let scroll = match store.state.active_view {
                FilterView::Medium => scroll_medium,
                _ => scroll_short,
            };

            let mut cur_y = body_rect.y - scroll;
            let start_y = cur_y;
            for (idx, h) in horizons.iter().enumerate() {
                if idx > 0 {
                    cur_y += s(14);
                }
                cur_y = Self::layout_section_stream(
                    *h,
                    body_rect.x,
                    cur_y,
                    body_rect.w,
                    dpi,
                    store,
                    &mut section_headers,
                    &mut rows,
                    &mut completed_headers,
                );
            }
            let content_height = cur_y - start_y;
            let max_scroll = (content_height - body_rect.h).max(0);
            columns.push(ColumnLayout {
                horizon: horizons[0],
                bounds: body_rect,
                max_scroll,
            });
        }

        Self {
            dpi,
            client_w,
            client_h,
            two_columns,
            title_rect,
            count_pill_rect,
            tab_both_rect,
            tab_short_rect,
            tab_medium_rect,
            show_completed_rect,
            theme_btn_rect,
            composer_rect,
            edit_title_rect,
            divider_x,
            edit_when_rect,
            comp_short_rect,
            comp_medium_rect,
            add_btn_rect,
            body_rect,
            columns,
            section_headers,
            rows,
            completed_headers,
            footer_rect,
        }
    }

    fn layout_section_in_column(
        horizon: Horizon,
        bounds: Rect,
        dpi: i32,
        store: &TodoStore,
        scroll: i32,
        _sticky: bool,
        section_headers: &mut Vec<SectionHeaderLayout>,
        rows: &mut Vec<TaskRowLayout>,
        completed_headers: &mut Vec<CompletedHeaderLayout>,
    ) -> (i32, i32) {
        let start_y = bounds.y - scroll;
        let end_y = Self::layout_section_stream(
            horizon,
            bounds.x,
            start_y,
            bounds.w,
            dpi,
            store,
            section_headers,
            rows,
            completed_headers,
        );
        let content_height = end_y - start_y;
        let max_scroll = (content_height - bounds.h).max(0);
        (content_height, max_scroll)
    }

    fn layout_section_stream(
        horizon: Horizon,
        x: i32,
        mut y: i32,
        w: i32,
        dpi: i32,
        store: &TodoStore,
        section_headers: &mut Vec<SectionHeaderLayout>,
        rows: &mut Vec<TaskRowLayout>,
        completed_headers: &mut Vec<CompletedHeaderLayout>,
    ) -> i32 {
        let s = |d: i32| scale(d, dpi);
        let pending = store.pending_tasks(horizon);
        let completed = store.completed_tasks(horizon);

        let sec_h = s(30);
        section_headers.push(SectionHeaderLayout {
            horizon,
            rect: Rect::new(x, y, w, sec_h),
            pending_count: pending.len(),
        });
        y += sec_h + s(6);

        let row_h = s(48);
        let row_gap = s(6);

        if pending.is_empty() {
            // Reserve space for empty state hint
            y += s(54);
        } else {
            for t in &pending {
                rows.push(Self::build_row_layout(t, x, y, w, row_h, dpi));
                y += row_h + row_gap;
            }
        }

        if store.state.show_completed && !completed.is_empty() {
            y += s(8);
            let comp_hdr_h = s(26);
            let clear_w = s(64);
            completed_headers.push(CompletedHeaderLayout {
                horizon,
                rect: Rect::new(x, y, w, comp_hdr_h),
                count: completed.len(),
                clear_rect: Rect::new(x + w - clear_w, y + s(2), clear_w, comp_hdr_h - s(4)),
            });
            y += comp_hdr_h + s(6);

            let done_row_h = s(42);
            for t in &completed {
                rows.push(Self::build_row_layout(t, x, y, w, done_row_h, dpi));
                y += done_row_h + row_gap;
            }
        }

        y
    }

    fn build_row_layout(
        task: &Task,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        dpi: i32,
    ) -> TaskRowLayout {
        let s = |d: i32| scale(d, dpi);
        let row_rect = Rect::new(x, y, w, h);

        let cb_size = s(22);
        let checkbox_rect = Rect::new(
            x + s(12),
            y + (h - cb_size) / 2,
            cb_size,
            cb_size,
        );

        let btn_size = s(24);
        let btn_y = y + (h - btn_size) / 2;
        let delete_rect = Rect::new(x + w - s(10) - btn_size, btn_y, btn_size, btn_size);
        let edit_rect = Rect::new(delete_rect.x - s(2) - btn_size, btn_y, btn_size, btn_size);
        let swap_rect = Rect::new(edit_rect.x - s(2) - btn_size, btn_y, btn_size, btn_size);

        let right_limit = swap_rect.x - s(8);

        let when_rect = if !task.when_label.is_empty() {
            let char_count = task.when_label.chars().count() as i32;
            let pill_w = (s(16) + char_count * s(7)).clamp(s(42), s(124));
            let pill_h = s(22);
            let px = right_limit - pill_w;
            if px > checkbox_rect.right() + s(70) {
                Some(Rect::new(px, y + (h - pill_h) / 2, pill_w, pill_h))
            } else {
                None
            }
        } else {
            None
        };

        let text_left = checkbox_rect.right() + s(10);
        let text_right = when_rect.map(|r| r.x - s(8)).unwrap_or(right_limit);
        let text_rect = Rect::new(text_left, y + s(4), (text_right - text_left).max(20), h - s(8));

        TaskRowLayout {
            task_id: task.id,
            horizon: task.horizon,
            done: task.done,
            row_rect,
            checkbox_rect,
            text_rect,
            when_rect,
            swap_rect,
            edit_rect,
            delete_rect,
        }
    }

    pub fn hit_test(&self, px: i32, py: i32) -> Option<HitTarget> {
        if self.tab_both_rect.contains(px, py) {
            return Some(HitTarget::ViewTab(FilterView::Both));
        }
        if self.tab_short_rect.contains(px, py) {
            return Some(HitTarget::ViewTab(FilterView::Short));
        }
        if self.tab_medium_rect.contains(px, py) {
            return Some(HitTarget::ViewTab(FilterView::Medium));
        }
        if self.show_completed_rect.contains(px, py) {
            return Some(HitTarget::ToggleCompleted);
        }
        if self.theme_btn_rect.contains(px, py) {
            return Some(HitTarget::ToggleTheme);
        }
        if self.comp_short_rect.contains(px, py) {
            return Some(HitTarget::ComposerHorizon(Horizon::Short));
        }
        if self.comp_medium_rect.contains(px, py) {
            return Some(HitTarget::ComposerHorizon(Horizon::Medium));
        }
        if self.add_btn_rect.contains(px, py) {
            return Some(HitTarget::AddButton);
        }

        if self.body_rect.contains(px, py) {
            for ch in &self.completed_headers {
                if ch.clear_rect.contains(px, py) {
                    return Some(HitTarget::ClearCompleted(Some(ch.horizon)));
                }
            }

            for r in &self.rows {
                if r.row_rect.contains(px, py) {
                    // Expand checkbox hit area slightly for effortless clicking
                    let cb_hit = Rect::new(
                        r.row_rect.x,
                        r.row_rect.y,
                        (r.checkbox_rect.right() - r.row_rect.x) + scale(6, self.dpi),
                        r.row_rect.h,
                    );
                    if cb_hit.contains(px, py) {
                        return Some(HitTarget::TaskCheckbox(r.task_id));
                    }
                    if r.delete_rect.contains(px, py) {
                        return Some(HitTarget::TaskDelete(r.task_id));
                    }
                    if r.edit_rect.contains(px, py) {
                        return Some(HitTarget::TaskEdit(r.task_id));
                    }
                    if r.swap_rect.contains(px, py) {
                        return Some(HitTarget::TaskSwap(r.task_id));
                    }
                    return Some(HitTarget::TaskBody(r.task_id));
                }
            }

            for col in &self.columns {
                if col.bounds.contains(px, py) {
                    return Some(HitTarget::ColumnArea(col.horizon));
                }
            }
        }

        None
    }
}

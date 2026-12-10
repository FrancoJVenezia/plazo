use crate::model::{FilterView, Horizon, Task, TaskStatus, TodoStore};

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
pub enum SectionKind {
    Doing,
    Short,
    Medium,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitTarget {
    ViewTab(FilterView),
    ToggleTheme,
    ComposerChip,
    AddButton,
    ToggleCompletedSection,
    ClearCompleted,
    TaskCheckbox(u64),
    TaskToggleDoing(u64),
    TaskSwapHorizon(u64),
    TaskDelete(u64),
    TaskBody(u64),
}

#[derive(Debug, Clone)]
pub struct TaskRowLayout {
    pub task_id: u64,
    pub status: TaskStatus,
    pub horizon: Horizon,
    pub row_rect: Rect,
    pub checkbox_rect: Rect,
    pub text_rect: Rect,
    pub when_rect: Option<Rect>,
    pub doing_rect: Rect,
    pub swap_rect: Option<Rect>,
    pub delete_rect: Rect,
}

#[derive(Debug, Clone)]
pub struct SectionHeaderLayout {
    pub kind: SectionKind,
    pub rect: Rect,
    pub count: usize,
}

#[derive(Debug, Clone)]
pub struct CompletedHeaderLayout {
    pub rect: Rect,
    pub count: usize,
    pub clear_rect: Rect,
}

#[derive(Debug, Clone)]
pub struct AppLayout {
    pub dpi: i32,
    pub client_w: i32,
    pub client_h: i32,

    // Header
    pub title_rect: Rect,
    pub count_pill_rect: Option<Rect>,
    pub tab_all_rect: Rect,
    pub tab_soon_rect: Rect,
    pub tab_later_rect: Rect,
    pub theme_btn_rect: Rect,

    // Composer
    pub composer_rect: Rect,
    pub plus_icon_rect: Rect,
    pub edit_title_rect: Rect,
    pub composer_chip_rect: Rect,
    pub add_btn_rect: Rect,

    // Task stream
    pub body_rect: Rect,
    pub max_scroll: i32,
    pub section_headers: Vec<SectionHeaderLayout>,
    pub rows: Vec<TaskRowLayout>,
    pub completed_header: Option<CompletedHeaderLayout>,
    pub empty_rect: Option<Rect>,

    // Footer
    pub footer_rect: Rect,
}

impl AppLayout {
    pub fn tab_rect_for(&self, view: FilterView) -> Rect {
        match view {
            FilterView::All => self.tab_all_rect,
            FilterView::Soon => self.tab_soon_rect,
            FilterView::Later => self.tab_later_rect,
        }
    }

    pub fn compute(
        client_w: i32,
        client_h: i32,
        dpi: i32,
        store: &TodoStore,
        scroll: i32,
        chip_text: &str,
        has_input_text: bool,
    ) -> Self {
        let s = |d: i32| scale(d, dpi);
        let outer_pad = s(22);
        let max_w = s(700);
        let content_w = (client_w - outer_pad * 2).clamp(s(280), max_w);
        let content_x = (client_w - content_w) / 2;

        // Header (44 DIPs)
        let header_y = s(12);
        let header_h = s(44);
        let title_rect = Rect::new(content_x, header_y, s(64), header_h);

        let active_cnt = store.active_count();
        let count_pill_rect = if active_cnt > 0 {
            Some(Rect::new(
                title_rect.right() + s(4),
                header_y + s(11),
                s(28),
                s(22),
            ))
        } else {
            None
        };

        let theme_btn_size = s(32);
        let theme_btn_rect = Rect::new(
            content_x + content_w - theme_btn_size,
            header_y + (header_h - theme_btn_size) / 2,
            theme_btn_size,
            theme_btn_size,
        );

        let tab_all_w = s(52);
        let tab_soon_w = s(58);
        let tab_later_w = s(98);
        let tab_gap = s(4);
        let tabs_total_w = tab_all_w + tab_soon_w + tab_later_w + tab_gap * 2;
        let tabs_x = (theme_btn_rect.x - s(10) - tabs_total_w).max(
            count_pill_rect.map(|r| r.right()).unwrap_or(title_rect.right()) + s(8),
        );
        let tab_h = s(30);
        let tab_y = header_y + (header_h - tab_h) / 2;

        let tab_all_rect = Rect::new(tabs_x, tab_y, tab_all_w, tab_h);
        let tab_soon_rect = Rect::new(tab_all_rect.right() + tab_gap, tab_y, tab_soon_w, tab_h);
        let tab_later_rect = Rect::new(tab_soon_rect.right() + tab_gap, tab_y, tab_later_w, tab_h);

        // Composer pill (50 DIPs)
        let composer_y = header_y + header_h + s(10);
        let composer_h = s(50);
        let composer_rect = Rect::new(content_x, composer_y, content_w, composer_h);
        let plus_icon_rect = Rect::new(content_x + s(12), composer_y, s(24), composer_h);

        let add_btn_w = if has_input_text { s(32) } else { s(0) };
        let add_btn_h = s(32);
        let add_btn_rect = Rect::new(
            composer_rect.right() - s(9) - add_btn_w,
            composer_y + (composer_h - add_btn_h) / 2,
            add_btn_w,
            add_btn_h,
        );

        let chip_chars = chip_text.chars().count() as i32;
        let chip_w = (s(22) + chip_chars * s(7)).clamp(s(66), s(134));
        let chip_h = s(28);
        let chip_right_anchor = if has_input_text {
            add_btn_rect.x - s(6)
        } else {
            composer_rect.right() - s(10)
        };
        let composer_chip_rect = Rect::new(
            chip_right_anchor - chip_w,
            composer_y + (composer_h - chip_h) / 2,
            chip_w,
            chip_h,
        );

        let edit_h = s(22);
        let edit_y = composer_y + (composer_h - edit_h) / 2;
        let edit_x = plus_icon_rect.right() + s(4);
        let edit_title_rect = Rect::new(
            edit_x,
            edit_y,
            (composer_chip_rect.x - s(10) - edit_x).max(60),
            edit_h,
        );

        // Footer (24 DIPs)
        let footer_h = s(24);
        let footer_rect = Rect::new(
            content_x,
            client_h - footer_h - s(6),
            content_w,
            footer_h,
        );

        // Body stream
        let body_y = composer_rect.bottom() + s(14);
        let body_h = (footer_rect.y - s(6) - body_y).max(60);
        let body_rect = Rect::new(content_x, body_y, content_w, body_h);

        let mut section_headers = Vec::new();
        let mut rows = Vec::new();
        let mut completed_header = None;
        let mut empty_rect = None;

        let mut cur_y = body_y - scroll;
        let start_y = cur_y;

        let doing: Vec<&Task> = match store.state.active_view {
            FilterView::All => store.doing_tasks(),
            FilterView::Soon => store
                .doing_tasks()
                .into_iter()
                .filter(|t| t.horizon == Horizon::Short)
                .collect(),
            FilterView::Later => store
                .doing_tasks()
                .into_iter()
                .filter(|t| t.horizon == Horizon::Medium)
                .collect(),
        };

        let short_todos = match store.state.active_view {
            FilterView::All | FilterView::Soon => store.todo_tasks(Horizon::Short),
            FilterView::Later => Vec::new(),
        };

        let medium_todos = match store.state.active_view {
            FilterView::All | FilterView::Later => store.todo_tasks(Horizon::Medium),
            FilterView::Soon => Vec::new(),
        };

        let done_list = store.done_tasks();

        if !doing.is_empty() {
            let hdr_h = s(24);
            section_headers.push(SectionHeaderLayout {
                kind: SectionKind::Doing,
                rect: Rect::new(content_x, cur_y, content_w, hdr_h),
                count: doing.len(),
            });
            cur_y += hdr_h + s(6);
            let row_h = s(52);
            for t in &doing {
                rows.push(Self::build_row(t, content_x, cur_y, content_w, row_h, dpi));
                cur_y += row_h + s(6);
            }
            cur_y += s(10);
        }

        if !short_todos.is_empty() {
            let hdr_h = s(24);
            section_headers.push(SectionHeaderLayout {
                kind: SectionKind::Short,
                rect: Rect::new(content_x, cur_y, content_w, hdr_h),
                count: short_todos.len(),
            });
            cur_y += hdr_h + s(4);
            let row_h = s(46);
            for t in &short_todos {
                rows.push(Self::build_row(t, content_x, cur_y, content_w, row_h, dpi));
                cur_y += row_h + s(4);
            }
            cur_y += s(10);
        }

        if !medium_todos.is_empty() {
            let hdr_h = s(24);
            section_headers.push(SectionHeaderLayout {
                kind: SectionKind::Medium,
                rect: Rect::new(content_x, cur_y, content_w, hdr_h),
                count: medium_todos.len(),
            });
            cur_y += hdr_h + s(4);
            let row_h = s(46);
            for t in &medium_todos {
                rows.push(Self::build_row(t, content_x, cur_y, content_w, row_h, dpi));
                cur_y += row_h + s(4);
            }
            cur_y += s(10);
        }

        if doing.is_empty() && short_todos.is_empty() && medium_todos.is_empty() {
            let eh = s(84);
            empty_rect = Some(Rect::new(content_x, cur_y + s(12), content_w, eh));
            cur_y += eh + s(20);
        }

        if !done_list.is_empty() {
            cur_y += s(4);
            let ch_h = s(28);
            let clear_w = s(64);
            completed_header = Some(CompletedHeaderLayout {
                rect: Rect::new(content_x, cur_y, content_w, ch_h),
                count: done_list.len(),
                clear_rect: Rect::new(
                    content_x + content_w - clear_w,
                    cur_y + s(2),
                    clear_w,
                    ch_h - s(4),
                ),
            });
            cur_y += ch_h + s(4);

            if store.state.show_completed {
                let done_h = s(42);
                for t in &done_list {
                    rows.push(Self::build_row(t, content_x, cur_y, content_w, done_h, dpi));
                    cur_y += done_h + s(4);
                }
            }
        }

        let total_h = cur_y - start_y;
        let max_scroll = (total_h - body_h).max(0);

        Self {
            dpi,
            client_w,
            client_h,
            title_rect,
            count_pill_rect,
            tab_all_rect,
            tab_soon_rect,
            tab_later_rect,
            theme_btn_rect,
            composer_rect,
            plus_icon_rect,
            edit_title_rect,
            composer_chip_rect,
            add_btn_rect,
            body_rect,
            max_scroll,
            section_headers,
            rows,
            completed_header,
            empty_rect,
            footer_rect,
        }
    }

    fn build_row(task: &Task, x: i32, y: i32, w: i32, h: i32, dpi: i32) -> TaskRowLayout {
        let s = |d: i32| scale(d, dpi);
        let row_rect = Rect::new(x, y, w, h);

        let cb_size = s(22);
        let checkbox_rect = Rect::new(x + s(12), y + (h - cb_size) / 2, cb_size, cb_size);

        let btn_size = s(26);
        let btn_y = y + (h - btn_size) / 2;
        let delete_rect = Rect::new(x + w - s(10) - btn_size, btn_y, btn_size, btn_size);

        let (swap_rect, doing_rect) = if task.status == TaskStatus::Doing {
            (None, Rect::new(delete_rect.x - s(2) - btn_size, btn_y, btn_size, btn_size))
        } else {
            let sw = Rect::new(delete_rect.x - s(2) - btn_size, btn_y, btn_size, btn_size);
            let dg = Rect::new(sw.x - s(2) - btn_size, btn_y, btn_size, btn_size);
            (Some(sw), dg)
        };

        let right_limit = doing_rect.x - s(8);
        let when_rect = if !task.when_label.is_empty() {
            let chars = task.when_label.chars().count() as i32;
            let pill_w = (s(16) + chars * s(7)).clamp(s(42), s(132));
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

        let text_left = checkbox_rect.right() + s(12);
        let text_right = when_rect.map(|r| r.x - s(8)).unwrap_or(right_limit);
        let text_rect = Rect::new(text_left, y + s(4), (text_right - text_left).max(20), h - s(8));

        TaskRowLayout {
            task_id: task.id,
            status: task.status,
            horizon: task.horizon,
            row_rect,
            checkbox_rect,
            text_rect,
            when_rect,
            doing_rect,
            swap_rect,
            delete_rect,
        }
    }

    pub fn hit_test(&self, px: i32, py: i32) -> Option<HitTarget> {
        if self.tab_all_rect.contains(px, py) {
            return Some(HitTarget::ViewTab(FilterView::All));
        }
        if self.tab_soon_rect.contains(px, py) {
            return Some(HitTarget::ViewTab(FilterView::Soon));
        }
        if self.tab_later_rect.contains(px, py) {
            return Some(HitTarget::ViewTab(FilterView::Later));
        }
        if self.theme_btn_rect.contains(px, py) {
            return Some(HitTarget::ToggleTheme);
        }
        if self.composer_chip_rect.contains(px, py) {
            return Some(HitTarget::ComposerChip);
        }
        if self.add_btn_rect.w > 0 && self.add_btn_rect.contains(px, py) {
            return Some(HitTarget::AddButton);
        }

        if self.body_rect.contains(px, py) {
            if let Some(ch) = &self.completed_header {
                if ch.clear_rect.contains(px, py) {
                    return Some(HitTarget::ClearCompleted);
                }
                if ch.rect.contains(px, py) {
                    return Some(HitTarget::ToggleCompletedSection);
                }
            }

            for r in &self.rows {
                if r.row_rect.contains(px, py) {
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
                    if let Some(sw) = r.swap_rect {
                        if sw.contains(px, py) {
                            return Some(HitTarget::TaskSwapHorizon(r.task_id));
                        }
                    }
                    if r.doing_rect.contains(px, py) {
                        return Some(HitTarget::TaskToggleDoing(r.task_id));
                    }
                    return Some(HitTarget::TaskBody(r.task_id));
                }
            }
        }

        None
    }
}

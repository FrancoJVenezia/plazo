use crate::layout::Rect;
use crate::model::{TaskStatus, TodoStore};
use std::collections::HashMap;
use std::time::Instant;

pub fn ease_out_cubic(t: f32) -> f32 {
    let c = t.clamp(0.0, 1.0);
    1.0 - (1.0 - c).powi(3)
}

fn move_towards_exp(cur: f32, target: f32, speed: f32, dt: f32) -> (f32, bool) {
    let diff = target - cur;
    if diff.abs() < 0.002 {
        (target, false)
    } else {
        let factor = 1.0 - (-speed * dt).exp();
        (cur + diff * factor, true)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct TaskAnim {
    pub appear: f32,
    pub hover: f32,
    pub check_t: f32,
    pub pop: f32,
}

impl TaskAnim {
    fn new(is_done: bool, appear: f32) -> Self {
        Self {
            appear,
            hover: 0.0,
            check_t: if is_done { 1.0 } else { 0.0 },
            pop: 0.0,
        }
    }
}

pub struct AnimEngine {
    last_tick: Instant,
    pub scroll_current: f32,
    pub scroll_target: f32,
    pub tab_x: f32,
    pub tab_w: f32,
    pub tab_initialized: bool,
    pub composer_focus: f32,
    pub submit_vis: f32,
    pub doing_phase: f32,
    pub tasks: HashMap<u64, TaskAnim>,
}

impl AnimEngine {
    pub fn new(store: &TodoStore) -> Self {
        let mut tasks = HashMap::new();
        for t in &store.state.tasks {
            tasks.insert(t.id, TaskAnim::new(t.status == TaskStatus::Done, 1.0));
        }
        Self {
            last_tick: Instant::now(),
            scroll_current: 0.0,
            scroll_target: 0.0,
            tab_x: 0.0,
            tab_w: 0.0,
            tab_initialized: false,
            composer_focus: 1.0,
            submit_vis: 0.0,
            doing_phase: 0.0,
            tasks,
        }
    }

    pub fn reset_clock(&mut self) {
        self.last_tick = Instant::now();
    }

    pub fn on_task_added(&mut self, id: u64, is_done: bool) {
        self.tasks.insert(id, TaskAnim::new(is_done, 0.0));
    }

    pub fn on_task_status_changed(&mut self, id: u64, is_done: bool) {
        let entry = self
            .tasks
            .entry(id)
            .or_insert_with(|| TaskAnim::new(is_done, 1.0));
        entry.pop = 1.0;
        if is_done {
            entry.check_t = 0.05;
        }
    }

    pub fn task_anim(&self, id: u64, is_done: bool) -> TaskAnim {
        self.tasks
            .get(&id)
            .copied()
            .unwrap_or_else(|| TaskAnim::new(is_done, 1.0))
    }

    pub fn tick(
        &mut self,
        store: &TodoStore,
        hovered_task_id: Option<u64>,
        composer_focused: bool,
        has_text: bool,
        target_tab: Rect,
        window_active_unminimized: bool,
    ) -> bool {
        let now = Instant::now();
        let dt = (now - self.last_tick).as_secs_f32().clamp(0.001, 0.05);
        self.last_tick = now;

        let mut needs_more = false;

        // Scroll momentum
        let (sc, m) = move_towards_exp(self.scroll_current, self.scroll_target, 18.0, dt);
        self.scroll_current = sc;
        needs_more |= m;

        // Sliding filter tab indicator
        if !self.tab_initialized {
            self.tab_x = target_tab.x as f32;
            self.tab_w = target_tab.w as f32;
            self.tab_initialized = true;
        } else {
            let (tx, mx) = move_towards_exp(self.tab_x, target_tab.x as f32, 20.0, dt);
            let (tw, mw) = move_towards_exp(self.tab_w, target_tab.w as f32, 20.0, dt);
            self.tab_x = tx;
            self.tab_w = tw;
            needs_more |= mx || mw;
        }

        // Composer focus glow & submit button visibility
        let (cf, mc) = move_towards_exp(
            self.composer_focus,
            if composer_focused { 1.0 } else { 0.0 },
            14.0,
            dt,
        );
        self.composer_focus = cf;
        needs_more |= mc;

        let (sv, ms) = move_towards_exp(
            self.submit_vis,
            if has_text { 1.0 } else { 0.0 },
            16.0,
            dt,
        );
        self.submit_vis = sv;
        needs_more |= ms;

        // Prune deleted tasks & ensure all current tasks exist
        self.tasks
            .retain(|id, _| store.state.tasks.iter().any(|t| t.id == *id));

        let mut has_doing = false;
        for t in &store.state.tasks {
            if t.status == TaskStatus::Doing {
                has_doing = true;
            }
            let anim = self
                .tasks
                .entry(t.id)
                .or_insert_with(|| TaskAnim::new(t.status == TaskStatus::Done, 1.0));

            let (ap, ma) = move_towards_exp(anim.appear, 1.0, 12.0, dt);
            anim.appear = ap;
            needs_more |= ma;

            let hov_target = if hovered_task_id == Some(t.id) {
                1.0
            } else {
                0.0
            };
            let (hv, mh) = move_towards_exp(anim.hover, hov_target, 16.0, dt);
            anim.hover = hv;
            needs_more |= mh;

            let chk_target = if t.status == TaskStatus::Done {
                1.0
            } else {
                0.0
            };
            let (ct, mchk) = move_towards_exp(anim.check_t, chk_target, 18.0, dt);
            anim.check_t = ct;
            needs_more |= mchk;

            if anim.pop > 0.002 {
                anim.pop = (anim.pop - dt * 5.0).max(0.0);
                needs_more = true;
            } else {
                anim.pop = 0.0;
            }
        }

        if has_doing && window_active_unminimized {
            self.doing_phase = (self.doing_phase + dt * 2.4) % std::f32::consts::TAU;
            needs_more = true;
        }

        needs_more
    }
}

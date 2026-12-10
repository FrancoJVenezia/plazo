use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_UNDO: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Horizon {
    #[default]
    Short,
    Medium,
}

impl Horizon {
    pub fn label(self) -> &'static str {
        match self {
            Horizon::Short => "Corto plazo",
            Horizon::Medium => "Mediano plazo",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Horizon::Short => "Corto",
            Horizon::Medium => "Mediano",
        }
    }

    pub fn other(self) -> Self {
        match self {
            Horizon::Short => Horizon::Medium,
            Horizon::Medium => Horizon::Short,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum FilterView {
    #[default]
    Both,
    Short,
    Medium,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

impl ThemeMode {
    pub fn toggled(self) -> Self {
        match self {
            ThemeMode::Dark => ThemeMode::Light,
            ThemeMode::Light => ThemeMode::Dark,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    pub id: u64,
    pub title: String,
    pub horizon: Horizon,
    #[serde(default)]
    pub when_label: String,
    pub done: bool,
    pub created_at: u64,
    #[serde(default)]
    pub completed_at: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppState {
    pub next_id: u64,
    pub tasks: Vec<Task>,
    pub active_view: FilterView,
    pub add_horizon: Horizon,
    pub show_completed: bool,
    pub theme: ThemeMode,
    pub window_rect: Option<[i32; 4]>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            next_id: 1,
            tasks: Vec::new(),
            active_view: FilterView::Both,
            add_horizon: Horizon::Short,
            show_completed: true,
            theme: ThemeMode::Dark,
            window_rect: None,
        }
    }
}

pub struct TodoStore {
    pub state: AppState,
    undo_stack: Vec<Vec<Task>>,
    pub status_toast: Option<String>,
}

impl TodoStore {
    pub fn new(state: AppState) -> Self {
        Self {
            state,
            undo_stack: Vec::new(),
            status_toast: None,
        }
    }

    fn now_secs() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }

    fn push_undo(&mut self) {
        if self.undo_stack.len() >= MAX_UNDO {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(self.state.tasks.clone());
    }

    pub fn parse_title_and_when(raw_title: &str, raw_when: &str) -> (String, String) {
        let title_trimmed = raw_title.trim();
        let when_trimmed = raw_when.trim();

        if !when_trimmed.is_empty() {
            return (title_trimmed.to_string(), when_trimmed.to_string());
        }

        // Check for trailing @"quoted tag"
        if let Some(rest) = title_trimmed.strip_suffix('"') {
            if let Some(idx) = rest.rfind("@\"") {
                let before = rest[..idx].trim_end();
                let tag = rest[idx + 2..].trim();
                let is_boundary = idx == 0
                    || rest[..idx]
                        .chars()
                        .last()
                        .map(|c| c.is_whitespace())
                        .unwrap_or(true);
                if is_boundary && !before.is_empty() && !tag.is_empty() {
                    return (before.to_string(), tag.to_string());
                }
            }
        }

        // Check for trailing @Token (Unicode letters/digits/hyphens/underscores/slashes)
        if let Some(last_ws) = title_trimmed.rfind(char::is_whitespace) {
            let candidate = &title_trimmed[last_ws + 1..];
            if let Some(tag) = candidate.strip_prefix('@') {
                if !tag.is_empty() && !tag.contains('@') {
                    let before = title_trimmed[..last_ws].trim_end();
                    if !before.is_empty() {
                        return (before.to_string(), tag.to_string());
                    }
                }
            }
        }

        (title_trimmed.to_string(), String::new())
    }

    pub fn add_task(&mut self, raw_title: &str, raw_when: &str, horizon: Horizon) -> Option<u64> {
        let (title, when_label) = Self::parse_title_and_when(raw_title, raw_when);
        if title.is_empty() {
            return None;
        }
        self.push_undo();
        let id = self.state.next_id;
        self.state.next_id += 1;
        let task = Task {
            id,
            title,
            horizon,
            when_label,
            done: false,
            created_at: Self::now_secs(),
            completed_at: None,
        };
        self.state.tasks.insert(0, task);
        self.status_toast = None;
        Some(id)
    }

    pub fn toggle_done(&mut self, id: u64) -> bool {
        let Some(pos) = self.state.tasks.iter().position(|t| t.id == id) else {
            return false;
        };
        self.push_undo();
        let task = &mut self.state.tasks[pos];
        task.done = !task.done;
        task.completed_at = if task.done { Some(Self::now_secs()) } else { None };
        self.status_toast = None;
        true
    }

    pub fn edit_task(&mut self, id: u64, new_title: &str, new_when: &str) -> bool {
        let (title, when_label) = Self::parse_title_and_when(new_title, new_when);
        if title.is_empty() {
            return false;
        }
        let Some(pos) = self.state.tasks.iter().position(|t| t.id == id) else {
            return false;
        };
        if self.state.tasks[pos].title == title && self.state.tasks[pos].when_label == when_label {
            return false;
        }
        self.push_undo();
        self.state.tasks[pos].title = title;
        self.state.tasks[pos].when_label = when_label;
        self.status_toast = None;
        true
    }

    pub fn move_horizon(&mut self, id: u64, target_horizon: Horizon) -> bool {
        let Some(pos) = self.state.tasks.iter().position(|t| t.id == id) else {
            return false;
        };
        if self.state.tasks[pos].horizon == target_horizon {
            return false;
        }
        self.push_undo();
        self.state.tasks[pos].horizon = target_horizon;
        self.status_toast = Some(format!("Movida a {}", target_horizon.label()));
        true
    }

    pub fn toggle_horizon(&mut self, id: u64) -> bool {
        let Some(pos) = self.state.tasks.iter().position(|t| t.id == id) else {
            return false;
        };
        let target = self.state.tasks[pos].horizon.other();
        self.move_horizon(id, target)
    }

    pub fn delete_task(&mut self, id: u64) -> bool {
        let Some(pos) = self.state.tasks.iter().position(|t| t.id == id) else {
            return false;
        };
        self.push_undo();
        self.state.tasks.remove(pos);
        self.status_toast = Some("Tarea eliminada (Ctrl+Z para deshacer)".to_string());
        true
    }

    pub fn clear_completed(&mut self, horizon_filter: Option<Horizon>) -> usize {
        let count = self
            .state
            .tasks
            .iter()
            .filter(|t| t.done && horizon_filter.map_or(true, |h| t.horizon == h))
            .count();
        if count == 0 {
            return 0;
        }
        self.push_undo();
        self.state
            .tasks
            .retain(|t| !(t.done && horizon_filter.map_or(true, |h| t.horizon == h)));
        self.status_toast = Some(format!("Se limpiaron {} completadas (Ctrl+Z para deshacer)", count));
        count
    }

    pub fn reorder_task(
        &mut self,
        id: u64,
        target_horizon: Horizon,
        target_pending_index: usize,
    ) -> bool {
        let Some(src_pos) = self.state.tasks.iter().position(|t| t.id == id) else {
            return false;
        };

        // Only pending tasks are reordered within pending lists
        if self.state.tasks[src_pos].done {
            return self.move_horizon(id, target_horizon);
        }

        // Compute current pending index if in same horizon
        let same_horizon = self.state.tasks[src_pos].horizon == target_horizon;
        let current_pending_idx = self
            .state
            .tasks
            .iter()
            .filter(|t| !t.done && t.horizon == target_horizon)
            .position(|t| t.id == id);

        if same_horizon {
            if let Some(cur) = current_pending_idx {
                if cur == target_pending_index || cur + 1 == target_pending_index {
                    // Dropping right before or right after itself is a no-op
                    return false;
                }
            }
        }

        self.push_undo();
        let mut task = self.state.tasks.remove(src_pos);
        task.horizon = target_horizon;

        // Find insertion index in `self.state.tasks` corresponding to `target_pending_index`
        let mut seen_pending = 0usize;
        let mut insert_pos = self.state.tasks.len();
        for (i, t) in self.state.tasks.iter().enumerate() {
            if !t.done && t.horizon == target_horizon {
                if seen_pending == target_pending_index {
                    insert_pos = i;
                    break;
                }
                seen_pending += 1;
            }
        }
        // Adjust if moving downwards within same horizon? Since we already removed `task` from `src_pos`,
        // `target_pending_index` was computed BEFORE removal. If same_horizon and cur < target_pending_index,
        // the target slot shifted left by 1 after removal.
        if same_horizon {
            if let Some(cur) = current_pending_idx {
                if cur < target_pending_index {
                    let adjusted = target_pending_index.saturating_sub(1);
                    let mut seen = 0usize;
                    insert_pos = self.state.tasks.len();
                    for (i, t) in self.state.tasks.iter().enumerate() {
                        if !t.done && t.horizon == target_horizon {
                            if seen == adjusted {
                                insert_pos = i;
                                break;
                            }
                            seen += 1;
                        }
                    }
                }
            }
        }

        self.state.tasks.insert(insert_pos, task);
        self.status_toast = None;
        true
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        self.state.tasks = prev;
        self.status_toast = Some("Acción deshecha".to_string());
        true
    }

    pub fn pending_tasks(&self, horizon: Horizon) -> Vec<&Task> {
        self.state
            .tasks
            .iter()
            .filter(|t| !t.done && t.horizon == horizon)
            .collect()
    }

    pub fn completed_tasks(&self, horizon: Horizon) -> Vec<&Task> {
        self.state
            .tasks
            .iter()
            .filter(|t| t.done && t.horizon == horizon)
            .collect()
    }

    pub fn pending_count(&self) -> usize {
        self.state.tasks.iter().filter(|t| !t.done).count()
    }

    #[allow(dead_code)]
    pub fn completed_count(&self) -> usize {
        self.state.tasks.iter().filter(|t| t.done).count()
    }

    pub fn find_task(&self, id: u64) -> Option<&Task> {
        self.state.tasks.iter().find(|t| t.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_title_and_when_extracts_at_tag_with_accents() {
        let (t, w) = TodoStore::parse_title_and_when("Sacar a Mora @Hoy", "");
        assert_eq!(t, "Sacar a Mora");
        assert_eq!(w, "Hoy");

        let (t2, w2) = TodoStore::parse_title_and_when("Leer año nuevo @Mañana", "");
        assert_eq!(t2, "Leer año nuevo");
        assert_eq!(w2, "Mañana");

        let (t3, w3) = TodoStore::parse_title_and_when("Libros para leer @\"En enero\"", "");
        assert_eq!(t3, "Libros para leer");
        assert_eq!(w3, "En enero");

        // Explicit when field overrides @tag parsing
        let (t4, w4) = TodoStore::parse_title_and_when("Escribir a @juan", "Hoy");
        assert_eq!(t4, "Escribir a @juan");
        assert_eq!(w4, "Hoy");
    }

    #[test]
    fn add_toggle_edit_delete_and_undo() {
        let mut store = TodoStore::new(AppState::default());
        let id1 = store.add_task("Sacar a Mora @Hoy", "", Horizon::Short).unwrap();
        let id2 = store.add_task("Leer Dune", "Enero", Horizon::Medium).unwrap();

        assert_eq!(store.pending_count(), 2);
        assert_eq!(store.pending_tasks(Horizon::Short).len(), 1);
        assert_eq!(store.pending_tasks(Horizon::Medium).len(), 1);

        assert!(store.toggle_done(id1));
        assert_eq!(store.pending_count(), 1);
        assert_eq!(store.completed_count(), 1);

        assert!(store.edit_task(id2, "Leer Dune y El Mesías", "Enero 2027"));
        let t2 = store.find_task(id2).unwrap();
        assert_eq!(t2.title, "Leer Dune y El Mesías");
        assert_eq!(t2.when_label, "Enero 2027");

        assert!(store.delete_task(id2));
        assert_eq!(store.pending_count(), 0);

        // Undo delete
        assert!(store.undo());
        assert_eq!(store.pending_count(), 1);
        assert_eq!(store.find_task(id2).unwrap().title, "Leer Dune y El Mesías");

        // Undo edit
        assert!(store.undo());
        assert_eq!(store.find_task(id2).unwrap().title, "Leer Dune");
    }

    #[test]
    fn reorder_within_and_across_horizons() {
        let mut store = TodoStore::new(AppState::default());
        let id1 = store.add_task("T1", "", Horizon::Short).unwrap();
        let id2 = store.add_task("T2", "", Horizon::Short).unwrap();
        let id3 = store.add_task("T3", "", Horizon::Short).unwrap();
        // Insertion order at index 0 -> [T3, T2, T1]
        let order: Vec<u64> = store.pending_tasks(Horizon::Short).iter().map(|t| t.id).collect();
        assert_eq!(order, vec![id3, id2, id1]);

        // Move T3 (index 0) to end (index 3)
        assert!(store.reorder_task(id3, Horizon::Short, 3));
        let order2: Vec<u64> = store.pending_tasks(Horizon::Short).iter().map(|t| t.id).collect();
        assert_eq!(order2, vec![id2, id1, id3]);

        // Drag T1 across to Medium at index 0
        assert!(store.reorder_task(id1, Horizon::Medium, 0));
        assert_eq!(store.pending_tasks(Horizon::Short).len(), 2);
        assert_eq!(store.pending_tasks(Horizon::Medium).len(), 1);
        assert_eq!(store.pending_tasks(Horizon::Medium)[0].id, id1);
    }

    #[test]
    fn clear_completed_and_undo_cap() {
        let mut store = TodoStore::new(AppState::default());
        for i in 0..60 {
            let id = store.add_task(&format!("Task {}", i), "", Horizon::Short).unwrap();
            if i < 3 {
                store.toggle_done(id);
            }
        }
        assert_eq!(store.completed_count(), 3);
        assert_eq!(store.clear_completed(Some(Horizon::Medium)), 0);
        assert_eq!(store.clear_completed(Some(Horizon::Short)), 3);
        assert_eq!(store.completed_count(), 0);
        assert!(store.undo_stack.len() <= MAX_UNDO);
    }
}

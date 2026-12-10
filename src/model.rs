use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_UNDO: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum Horizon {
    #[default]
    Short,
    Medium,
}

impl Horizon {
    pub fn label(self) -> &'static str {
        match self {
            Horizon::Short => "Pronto",
            Horizon::Medium => "Más adelante",
        }
    }

    pub fn other(self) -> Self {
        match self {
            Horizon::Short => Horizon::Medium,
            Horizon::Medium => Horizon::Short,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum TaskStatus {
    #[default]
    Todo,
    Doing,
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum FilterView {
    #[default]
    #[serde(alias = "Both")]
    All,
    #[serde(alias = "Short")]
    Soon,
    #[serde(alias = "Medium")]
    Later,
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
    #[serde(default)]
    pub status: TaskStatus,
    #[serde(default)]
    pub done: bool,
    pub created_at: u64,
    #[serde(default)]
    pub completed_at: Option<u64>,
}

impl Task {
    pub fn is_done(&self) -> bool {
        self.status == TaskStatus::Done
    }

    #[allow(dead_code)]
    pub fn is_doing(&self) -> bool {
        self.status == TaskStatus::Doing
    }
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
            active_view: FilterView::All,
            add_horizon: Horizon::Short,
            show_completed: true,
            theme: ThemeMode::Dark,
            window_rect: None,
        }
    }
}

impl AppState {
    pub fn migrate_legacy(&mut self) {
        for t in &mut self.tasks {
            if t.done && t.status == TaskStatus::Todo {
                t.status = TaskStatus::Done;
            }
            t.done = t.status == TaskStatus::Done;
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedInput {
    pub title: String,
    pub when_label: String,
    pub horizon: Horizon,
}

fn capitalize_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => {
            let mut out = first.to_uppercase().to_string();
            out.push_str(chars.as_str());
            out
        }
        None => String::new(),
    }
}

fn infer_horizon_from_phrase(lower: &str) -> Option<Horizon> {
    const MEDIUM_KWS: &[&str] = &[
        "mes que viene",
        "próximo mes",
        "proximo mes",
        "próximo año",
        "proximo año",
        "proximo ano",
        "próximo ano",
        "más adelante",
        "mas adelante",
        "largo plazo",
        "mediano plazo",
        "algún día",
        "algun dia",
        "este mes",
        "enero",
        "febrero",
        "marzo",
        "abril",
        "mayo",
        "junio",
        "julio",
        "agosto",
        "septiembre",
        "octubre",
        "noviembre",
        "diciembre",
        "verano",
        "invierno",
        "otoño",
        "otono",
        "primavera",
    ];
    for kw in MEDIUM_KWS {
        if contains_word_phrase(lower, kw) {
            return Some(Horizon::Medium);
        }
    }

    const SHORT_KWS: &[&str] = &[
        "pasado mañana",
        "pasado manana",
        "esta tarde",
        "esta noche",
        "esta semana",
        "fin de semana",
        "hoy",
        "ahora",
        "mañana",
        "manana",
        "finde",
        "tarde",
        "noche",
        "lunes",
        "martes",
        "miércoles",
        "miercoles",
        "jueves",
        "viernes",
        "sábado",
        "sabado",
        "domingo",
    ];
    for kw in SHORT_KWS {
        if contains_word_phrase(lower, kw) {
            return Some(Horizon::Short);
        }
    }

    None
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn contains_word_phrase(haystack: &str, needle: &str) -> bool {
    let mut start = 0;
    while let Some(pos) = haystack[start..].find(needle) {
        let abs = start + pos;
        let left_ok = abs == 0
            || !haystack[..abs]
                .chars()
                .last()
                .map(is_word_char)
                .unwrap_or(false);
        let right_idx = abs + needle.len();
        let right_ok = right_idx == haystack.len()
            || !haystack[right_idx..]
                .chars()
                .next()
                .map(is_word_char)
                .unwrap_or(false);
        if left_ok && right_ok {
            return true;
        }
        start = abs + needle.chars().next().map(|c| c.len_utf8()).unwrap_or(1);
    }
    false
}

pub fn parse_smart_input(raw: &str, manual_override: Option<Horizon>) -> ParsedInput {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return ParsedInput {
            title: String::new(),
            when_label: String::new(),
            horizon: manual_override.unwrap_or(Horizon::Short),
        };
    }

    // 1. Check trailing @"quoted tag"
    if let Some(rest) = trimmed.strip_suffix('"') {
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
                let inferred = infer_horizon_from_phrase(&tag.to_lowercase());
                return ParsedInput {
                    title: before.to_string(),
                    when_label: tag.to_string(),
                    horizon: manual_override.or(inferred).unwrap_or(Horizon::Short),
                };
            }
        }
    }

    // 2. Check trailing @Token
    if let Some(last_ws) = trimmed.rfind(char::is_whitespace) {
        let candidate = &trimmed[last_ws + 1..];
        if let Some(tag) = candidate.strip_prefix('@') {
            if !tag.is_empty() && !tag.contains('@') {
                let before = trimmed[..last_ws].trim_end();
                if !before.is_empty() {
                    let inferred = infer_horizon_from_phrase(&tag.to_lowercase());
                    return ParsedInput {
                        title: before.to_string(),
                        when_label: tag.to_string(),
                        horizon: manual_override.or(inferred).unwrap_or(Horizon::Short),
                    };
                }
            }
        }
    }

    // 3. Natural Spanish trailing time phrase extraction (ordered longest-first)
    const TRAILING_CUES: &[(&str, &str, Horizon)] = &[
        ("fin de semana", "Finde", Horizon::Short),
        ("pasado mañana", "Pasado mañana", Horizon::Short),
        ("pasado manana", "Pasado mañana", Horizon::Short),
        ("mes que viene", "Mes que viene", Horizon::Medium),
        ("próximo mes", "Próximo mes", Horizon::Medium),
        ("proximo mes", "Próximo mes", Horizon::Medium),
        ("próximo año", "Próximo año", Horizon::Medium),
        ("proximo año", "Próximo año", Horizon::Medium),
        ("proximo ano", "Próximo año", Horizon::Medium),
        ("más adelante", "Más adelante", Horizon::Medium),
        ("mas adelante", "Más adelante", Horizon::Medium),
        ("largo plazo", "Largo plazo", Horizon::Medium),
        ("mediano plazo", "Mediano plazo", Horizon::Medium),
        ("esta semana", "Esta semana", Horizon::Short),
        ("esta tarde", "Esta tarde", Horizon::Short),
        ("esta noche", "Esta noche", Horizon::Short),
        ("algún día", "Algún día", Horizon::Medium),
        ("algun dia", "Algún día", Horizon::Medium),
        ("este mes", "Este mes", Horizon::Medium),
        ("septiembre", "Septiembre", Horizon::Medium),
        ("noviembre", "Noviembre", Horizon::Medium),
        ("diciembre", "Diciembre", Horizon::Medium),
        ("primavera", "Primavera", Horizon::Medium),
        ("miércoles", "Miércoles", Horizon::Short),
        ("miercoles", "Miércoles", Horizon::Short),
        ("febrero", "Febrero", Horizon::Medium),
        ("octubre", "Octubre", Horizon::Medium),
        ("invierno", "Invierno", Horizon::Medium),
        ("viernes", "Viernes", Horizon::Short),
        ("sábado", "Sábado", Horizon::Short),
        ("sabado", "Sábado", Horizon::Short),
        ("domingo", "Domingo", Horizon::Short),
        ("mañana", "Mañana", Horizon::Short),
        ("manana", "Mañana", Horizon::Short),
        ("verano", "Verano", Horizon::Medium),
        ("martes", "Martes", Horizon::Short),
        ("jueves", "Jueves", Horizon::Short),
        ("agosto", "Agosto", Horizon::Medium),
        ("enero", "Enero", Horizon::Medium),
        ("marzo", "Marzo", Horizon::Medium),
        ("abril", "Abril", Horizon::Medium),
        ("junio", "Junio", Horizon::Medium),
        ("julio", "Julio", Horizon::Medium),
        ("otoño", "Otoño", Horizon::Medium),
        ("otono", "Otoño", Horizon::Medium),
        ("lunes", "Lunes", Horizon::Short),
        ("finde", "Finde", Horizon::Short),
        ("ahora", "Ahora", Horizon::Short),
        ("noche", "Noche", Horizon::Short),
        ("tarde", "Tarde", Horizon::Short),
        ("mayo", "Mayo", Horizon::Medium),
        ("hoy", "Hoy", Horizon::Short),
    ];

    let lower = trimmed.to_lowercase();
    for &(cue, nice_label, cue_horizon) in TRAILING_CUES {
        if lower.ends_with(cue) {
            let prefix_len = lower.len() - cue.len();
            if prefix_len > 0 && trimmed.is_char_boundary(prefix_len) {
                let before_raw = &trimmed[..prefix_len];
                let boundary_ok = before_raw
                    .chars()
                    .last()
                    .map(|c| c.is_whitespace() || c == ',')
                    .unwrap_or(false);
                if boundary_ok {
                    let mut clean_before = before_raw.trim_end_matches(|c: char| c.is_whitespace() || c == ',');
                    // Strip trailing connector ("en", "para", "el") if followed by enough title
                    for conn in [" para", " en", " el"] {
                        if clean_before.to_lowercase().ends_with(conn) {
                            let cut = clean_before.len() - conn.len();
                            if clean_before.is_char_boundary(cut) && clean_before[..cut].trim().chars().count() >= 2 {
                                clean_before = clean_before[..cut].trim_end();
                                break;
                            }
                        }
                    }
                    if clean_before.chars().count() >= 2 {
                        return ParsedInput {
                            title: clean_before.to_string(),
                            when_label: nice_label.to_string(),
                            horizon: manual_override.unwrap_or(cue_horizon),
                        };
                    }
                }
            }
        }
    }

    // 4. Non-trailing keyword inference (keeps full title intact)
    let inferred = infer_horizon_from_phrase(&lower);
    ParsedInput {
        title: capitalize_first(trimmed),
        when_label: String::new(),
        horizon: manual_override.or(inferred).unwrap_or(Horizon::Short),
    }
}

pub struct TodoStore {
    pub state: AppState,
    undo_stack: Vec<Vec<Task>>,
    pub status_toast: Option<String>,
}

impl TodoStore {
    pub fn new(mut state: AppState) -> Self {
        state.migrate_legacy();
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

    pub fn add_task_smart(
        &mut self,
        raw: &str,
        manual_override: Option<Horizon>,
        start_doing: bool,
    ) -> Option<u64> {
        let parsed = parse_smart_input(raw, manual_override);
        if parsed.title.is_empty() {
            return None;
        }
        self.push_undo();
        let id = self.state.next_id;
        self.state.next_id += 1;
        let status = if start_doing {
            TaskStatus::Doing
        } else {
            TaskStatus::Todo
        };
        let task = Task {
            id,
            title: parsed.title,
            horizon: parsed.horizon,
            when_label: parsed.when_label,
            status,
            done: false,
            created_at: Self::now_secs(),
            completed_at: None,
        };
        self.state.tasks.insert(0, task);
        self.status_toast = if start_doing {
            Some("Agregada a En curso".to_string())
        } else {
            None
        };
        Some(id)
    }

    pub fn toggle_done(&mut self, id: u64) -> bool {
        let Some(pos) = self.state.tasks.iter().position(|t| t.id == id) else {
            return false;
        };
        self.push_undo();
        let task = &mut self.state.tasks[pos];
        if task.status == TaskStatus::Done {
            task.status = TaskStatus::Todo;
            task.done = false;
            task.completed_at = None;
        } else {
            task.status = TaskStatus::Done;
            task.done = true;
            task.completed_at = Some(Self::now_secs());
        }
        self.status_toast = None;
        true
    }

    pub fn toggle_doing(&mut self, id: u64) -> bool {
        let Some(pos) = self.state.tasks.iter().position(|t| t.id == id) else {
            return false;
        };
        self.push_undo();
        let task = &mut self.state.tasks[pos];
        if task.status == TaskStatus::Doing {
            task.status = TaskStatus::Todo;
            task.done = false;
            task.completed_at = None;
            self.status_toast = None;
        } else {
            task.status = TaskStatus::Doing;
            task.done = false;
            task.completed_at = None;
            self.status_toast = Some("En curso".to_string());
        }
        true
    }

    pub fn edit_task_smart(&mut self, id: u64, raw: &str) -> bool {
        let Some(pos) = self.state.tasks.iter().position(|t| t.id == id) else {
            return false;
        };
        let cur_horizon = self.state.tasks[pos].horizon;
        let parsed = parse_smart_input(raw, Some(cur_horizon));
        if parsed.title.is_empty() {
            return false;
        }
        if self.state.tasks[pos].title == parsed.title
            && self.state.tasks[pos].when_label == parsed.when_label
        {
            return false;
        }
        self.push_undo();
        self.state.tasks[pos].title = parsed.title;
        self.state.tasks[pos].when_label = parsed.when_label;
        self.status_toast = None;
        true
    }

    pub fn toggle_horizon(&mut self, id: u64) -> bool {
        let Some(pos) = self.state.tasks.iter().position(|t| t.id == id) else {
            return false;
        };
        self.push_undo();
        let target = self.state.tasks[pos].horizon.other();
        self.state.tasks[pos].horizon = target;
        if self.state.tasks[pos].status == TaskStatus::Doing {
            self.state.tasks[pos].status = TaskStatus::Todo;
        }
        self.status_toast = Some(format!("Movida a {}", target.label()));
        true
    }

    pub fn delete_task(&mut self, id: u64) -> bool {
        let Some(pos) = self.state.tasks.iter().position(|t| t.id == id) else {
            return false;
        };
        self.push_undo();
        self.state.tasks.remove(pos);
        self.status_toast = Some("Eliminada · Ctrl+Z para deshacer".to_string());
        true
    }

    pub fn clear_completed(&mut self) -> usize {
        let count = self
            .state
            .tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Done)
            .count();
        if count == 0 {
            return 0;
        }
        self.push_undo();
        self.state
            .tasks
            .retain(|t| t.status != TaskStatus::Done);
        self.status_toast = Some(format!("{} completadas limpiadas · Ctrl+Z", count));
        count
    }

    pub fn reorder_task(
        &mut self,
        id: u64,
        target_status: TaskStatus,
        target_horizon: Horizon,
        target_index: usize,
    ) -> bool {
        let Some(src_pos) = self.state.tasks.iter().position(|t| t.id == id) else {
            return false;
        };

        let same_bucket = self.state.tasks[src_pos].status == target_status
            && (target_status == TaskStatus::Doing
                || self.state.tasks[src_pos].horizon == target_horizon);

        let cur_idx = self
            .state
            .tasks
            .iter()
            .filter(|t| {
                t.status == target_status
                    && (target_status == TaskStatus::Doing || t.horizon == target_horizon)
            })
            .position(|t| t.id == id);

        if same_bucket {
            if let Some(cur) = cur_idx {
                if cur == target_index || cur + 1 == target_index {
                    return false;
                }
            }
        }

        self.push_undo();
        let mut task = self.state.tasks.remove(src_pos);
        task.status = target_status;
        task.done = target_status == TaskStatus::Done;
        if target_status != TaskStatus::Doing {
            task.horizon = target_horizon;
        }

        let effective_idx = if same_bucket {
            if let Some(cur) = cur_idx {
                if cur < target_index {
                    target_index.saturating_sub(1)
                } else {
                    target_index
                }
            } else {
                target_index
            }
        } else {
            target_index
        };

        let mut seen = 0usize;
        let mut insert_pos = self.state.tasks.len();
        for (i, t) in self.state.tasks.iter().enumerate() {
            let in_bucket = t.status == target_status
                && (target_status == TaskStatus::Doing || t.horizon == target_horizon);
            if in_bucket {
                if seen == effective_idx {
                    insert_pos = i;
                    break;
                }
                seen += 1;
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

    pub fn doing_tasks(&self) -> Vec<&Task> {
        self.state
            .tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Doing)
            .collect()
    }

    pub fn todo_tasks(&self, horizon: Horizon) -> Vec<&Task> {
        self.state
            .tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Todo && t.horizon == horizon)
            .collect()
    }

    pub fn done_tasks(&self) -> Vec<&Task> {
        self.state
            .tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Done)
            .collect()
    }

    pub fn active_count(&self) -> usize {
        self.state
            .tasks
            .iter()
            .filter(|t| t.status != TaskStatus::Done)
            .count()
    }

    #[allow(dead_code)]
    pub fn done_count(&self) -> usize {
        self.state
            .tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Done)
            .count()
    }

    pub fn find_task(&self, id: u64) -> Option<&Task> {
        self.state.tasks.iter().find(|t| t.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smart_spanish_capture_detects_horizons_and_strips_cues() {
        let p1 = parse_smart_input("Sacar a Mora hoy", None);
        assert_eq!(p1.title, "Sacar a Mora");
        assert_eq!(p1.when_label, "Hoy");
        assert_eq!(p1.horizon, Horizon::Short);

        let p2 = parse_smart_input("Libros para leer en enero", None);
        assert_eq!(p2.title, "Libros para leer");
        assert_eq!(p2.when_label, "Enero");
        assert_eq!(p2.horizon, Horizon::Medium);

        let p3 = parse_smart_input("Ordenar escritorio @\"Fin de semana\"", None);
        assert_eq!(p3.title, "Ordenar escritorio");
        assert_eq!(p3.when_label, "Fin de semana");
        assert_eq!(p3.horizon, Horizon::Short);

        // Manual override wins over inferred horizon
        let p4 = parse_smart_input("Sacar a Mora hoy", Some(Horizon::Medium));
        assert_eq!(p4.horizon, Horizon::Medium);
    }

    #[test]
    fn doing_todo_done_transitions_and_undo() {
        let mut store = TodoStore::new(AppState::default());
        let id1 = store.add_task_smart("Sacar a Mora hoy", None, false).unwrap();
        let id2 = store.add_task_smart("Leer Dune en enero", None, true).unwrap();

        assert_eq!(store.doing_tasks().len(), 1);
        assert_eq!(store.doing_tasks()[0].id, id2);
        assert_eq!(store.todo_tasks(Horizon::Short).len(), 1);

        assert!(store.toggle_doing(id1));
        assert_eq!(store.doing_tasks().len(), 2);

        assert!(store.toggle_done(id1));
        assert_eq!(store.doing_tasks().len(), 1);
        assert_eq!(store.done_count(), 1);

        assert!(store.undo());
        assert_eq!(store.doing_tasks().len(), 2);
        assert_eq!(store.done_count(), 0);
    }

    #[test]
    fn legacy_done_bool_migrates_to_status_done() {
        let legacy = AppState {
            tasks: vec![Task {
                id: 1,
                title: "Vieja tarea".to_string(),
                horizon: Horizon::Short,
                when_label: String::new(),
                status: TaskStatus::Todo,
                done: true,
                created_at: 0,
                completed_at: None,
            }],
            ..AppState::default()
        };
        let store = TodoStore::new(legacy);
        assert_eq!(store.done_count(), 1);
        assert_eq!(store.active_count(), 0);
        assert_eq!(store.find_task(1).unwrap().status, TaskStatus::Done);
    }

    #[test]
    fn reorder_between_todo_and_doing() {
        let mut store = TodoStore::new(AppState::default());
        let id1 = store.add_task_smart("T1", Some(Horizon::Short), false).unwrap();
        let id2 = store.add_task_smart("T2", Some(Horizon::Short), false).unwrap();

        assert!(store.reorder_task(id1, TaskStatus::Doing, Horizon::Short, 0));
        assert_eq!(store.doing_tasks().len(), 1);
        assert_eq!(store.doing_tasks()[0].id, id1);
        assert_eq!(store.todo_tasks(Horizon::Short).len(), 1);
        assert_eq!(store.todo_tasks(Horizon::Short)[0].id, id2);
    }
}

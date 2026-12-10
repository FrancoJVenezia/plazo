use crate::model::AppState;
use crate::theme::detect_system_theme;
use std::fs::{self, File};
use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use windows_sys::Win32::Storage::FileSystem::{
    MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
};

pub fn resolve_data_path() -> PathBuf {
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(dir) = exe_path.parent() {
            let portable = dir.join("tasks.json");
            if portable.exists() {
                return portable;
            }
        }
    }

    if let Ok(appdata) = std::env::var("APPDATA") {
        let dir = PathBuf::from(appdata).join("Plazo");
        let _ = fs::create_dir_all(&dir);
        return dir.join("tasks.json");
    }

    PathBuf::from("tasks.json")
}

pub fn load_state(path: &Path) -> AppState {
    let mut state = match fs::read_to_string(path) {
        Ok(contents) => match serde_json::from_str::<AppState>(&contents) {
            Ok(s) => s,
            Err(_) => AppState {
                theme: detect_system_theme(),
                ..AppState::default()
            },
        },
        Err(_) => AppState {
            theme: detect_system_theme(),
            ..AppState::default()
        },
    };
    state.migrate_legacy();
    state
}

pub fn save_state(path: &Path, state: &AppState) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("create_dir_all failed: {}", e))?;
        }
    }

    let tmp_path = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(state).map_err(|e| format!("serialize failed: {}", e))?;

    {
        let mut file = File::create(&tmp_path).map_err(|e| format!("create tmp failed: {}", e))?;
        file.write_all(json.as_bytes())
            .map_err(|e| format!("write tmp failed: {}", e))?;
        file.sync_all().map_err(|e| format!("sync tmp failed: {}", e))?;
    }

    let src_w: Vec<u16> = tmp_path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let dst_w: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let ok = unsafe {
        MoveFileExW(
            src_w.as_ptr(),
            dst_w.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };

    if ok == 0 {
        let err = std::io::Error::last_os_error();
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("MoveFileExW failed: {}", err));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::TodoStore;

    #[test]
    fn round_trip_save_and_load_atomic() {
        let dir = std::env::temp_dir().join("plazo_storage_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tasks.json");

        let mut store = TodoStore::new(AppState::default());
        store.add_task_smart("Sacar a Mora hoy", None, false);
        store.add_task_smart("Leer libros en enero", None, false);

        save_state(&path, &store.state).unwrap();
        assert!(path.exists());
        assert!(!path.with_extension("json.tmp").exists());

        // Overwrite with updated state
        store.add_task_smart("Comprar café", None, false);
        save_state(&path, &store.state).unwrap();

        let loaded = load_state(&path);
        assert_eq!(loaded.tasks.len(), 3);
        assert_eq!(loaded.tasks[0].title, "Comprar café");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn fallback_on_invalid_json() {
        let dir = std::env::temp_dir().join("plazo_storage_bad_json");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tasks.json");
        fs::write(&path, "{ not valid json !!!").unwrap();

        let loaded = load_state(&path);
        assert!(loaded.tasks.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }
}

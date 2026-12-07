use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{de::DeserializeOwned, Serialize};

use super::settings::{Settings, CURRENT_SETTINGS_SCHEMA_VERSION};
use super::task::{TaskDocument, CURRENT_TASKS_SCHEMA_VERSION};
use crate::platform::logger;

pub fn data_dir() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        PathBuf::from(appdata).join("GlassDo")
    } else {
        PathBuf::from(".").join("GlassDoData")
    }
}

pub fn tasks_path(dir: &Path) -> PathBuf {
    dir.join("tasks.json")
}

pub fn settings_path(dir: &Path) -> PathBuf {
    dir.join("settings.json")
}

/// Atomically writes JSON to `path` via a sibling `.tmp` file, keeping a rolling `.bak`.
pub fn atomic_write_json<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let json = serde_json::to_string_pretty(value)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;

    let tmp_path = path.with_extension("json.tmp");
    let bak_path = path.with_extension("json.bak");

    {
        let mut f = fs::File::create(&tmp_path)?;
        f.write_all(json.as_bytes())?;
        f.sync_all()?;
    }

    if path.exists() {
        let _ = fs::copy(path, &bak_path);
    }

    if fs::rename(&tmp_path, path).is_err() {
        let _ = fs::remove_file(path);
        fs::rename(&tmp_path, path)?;
    }
    Ok(())
}

/// Loads JSON from `path`, falling back to `.bak` if the primary file is corrupted.
pub fn load_json_with_recovery<T: DeserializeOwned + Default + Serialize>(path: &Path) -> T {
    if path.exists() {
        match fs::read_to_string(path) {
            Ok(raw) => match serde_json::from_str::<T>(&raw) {
                Ok(parsed) => return parsed,
                Err(e) => {
                    logger::log_error(&format!("Failed to parse {}: {e}", path.display()));
                }
            },
            Err(e) => {
                logger::log_error(&format!("Failed to read {}: {e}", path.display()));
            }
        }

        let bak_path = path.with_extension("json.bak");
        if bak_path.exists() {
            if let Ok(raw_bak) = fs::read_to_string(&bak_path) {
                if let Ok(parsed) = serde_json::from_str::<T>(&raw_bak) {
                    logger::log_warn(&format!("Recovered {} from .bak", path.display()));
                    let _ = atomic_write_json(path, &parsed);
                    return parsed;
                }
            }
        }
    }

    let default_val = T::default();
    let _ = atomic_write_json(path, &default_val);
    default_val
}

pub fn migrate_tasks_doc(mut doc: TaskDocument) -> TaskDocument {
    if doc.schema_version == 0 {
        doc.schema_version = CURRENT_TASKS_SCHEMA_VERSION;
    }
    doc
}

pub fn migrate_settings(mut settings: Settings) -> Settings {
    if settings.schema_version == 0 {
        settings.schema_version = CURRENT_SETTINGS_SCHEMA_VERSION;
    }
    settings.clamp();
    settings
}

pub fn load_tasks(dir: &Path) -> TaskDocument {
    let path = tasks_path(dir);
    let doc: TaskDocument = load_json_with_recovery(&path);
    migrate_tasks_doc(doc)
}

pub fn save_tasks(dir: &Path, doc: &TaskDocument) {
    let path = tasks_path(dir);
    if let Err(e) = atomic_write_json(&path, doc) {
        logger::log_error(&format!("Failed to save tasks.json: {e}"));
    }
}

pub fn load_settings(dir: &Path) -> Settings {
    let path = settings_path(dir);
    let s: Settings = load_json_with_recovery(&path);
    migrate_settings(s)
}

pub fn save_settings(dir: &Path, settings: &Settings) {
    let path = settings_path(dir);
    if let Err(e) = atomic_write_json(&path, settings) {
        logger::log_error(&format!("Failed to save settings.json: {e}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::task::Priority;

    fn temp_dir(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("glassdo_test_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn atomic_save_and_corrupt_recovery() {
        let dir = temp_dir("recovery");
        let mut doc = TaskDocument::default();
        doc.tasks.clear();
        doc.tasks.push(crate::model::task::TaskItem {
            id: 42,
            title: "Persisted".into(),
            completed: false,
            priority: Priority::Medium,
            due_date: None,
            subtasks: vec![],
        });

        save_tasks(&dir, &doc);
        // Save a second time so .bak is created
        doc.tasks[0].completed = true;
        save_tasks(&dir, &doc);

        // Corrupt primary tasks.json
        fs::write(tasks_path(&dir), "{ not valid json !!!").unwrap();

        let recovered = load_tasks(&dir);
        assert_eq!(recovered.tasks.len(), 1);
        assert_eq!(recovered.tasks[0].id, 42);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn schema_migration_sets_version() {
        let doc = TaskDocument {
            schema_version: 0,
            next_id: 1,
            tasks: vec![],
        };
        let migrated = migrate_tasks_doc(doc);
        assert_eq!(migrated.schema_version, CURRENT_TASKS_SCHEMA_VERSION);
    }
}

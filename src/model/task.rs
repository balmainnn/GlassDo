use serde::{Deserialize, Serialize};

pub const CURRENT_TASKS_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    #[default]
    None,
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubTask {
    pub id: u64,
    pub title: String,
    pub completed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskItem {
    pub id: u64,
    pub title: String,
    pub completed: bool,
    #[serde(default)]
    pub priority: Priority,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_date: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subtasks: Vec<SubTask>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskDocument {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub next_id: u64,
    #[serde(default)]
    pub tasks: Vec<TaskItem>,
}

fn default_schema_version() -> u32 {
    CURRENT_TASKS_SCHEMA_VERSION
}

impl Default for TaskDocument {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_TASKS_SCHEMA_VERSION,
            next_id: 5,
            tasks: vec![
                TaskItem {
                    id: 1,
                    title: "Double-click widget or press Ctrl+Alt+T to edit".to_string(),
                    completed: false,
                    priority: Priority::High,
                    due_date: None,
                    subtasks: vec![],
                },
                TaskItem {
                    id: 2,
                    title: "Click any bullet point to mark it done".to_string(),
                    completed: false,
                    priority: Priority::Medium,
                    due_date: None,
                    subtasks: vec![],
                },
                TaskItem {
                    id: 3,
                    title: "Drag to reposition on your desktop wallpaper".to_string(),
                    completed: false,
                    priority: Priority::None,
                    due_date: None,
                    subtasks: vec![],
                },
                TaskItem {
                    id: 4,
                    title: "Welcome to GlassDo".to_string(),
                    completed: true,
                    priority: Priority::Low,
                    due_date: None,
                    subtasks: vec![],
                },
            ],
        }
    }
}

#[derive(Debug, Clone)]
pub struct TaskStore {
    pub doc: TaskDocument,
    undo_stack: Vec<Vec<TaskItem>>,
    redo_stack: Vec<Vec<TaskItem>>,
}

impl TaskStore {
    pub fn from_document(mut doc: TaskDocument) -> Self {
        let max_id = doc
            .tasks
            .iter()
            .flat_map(|t| std::iter::once(t.id).chain(t.subtasks.iter().map(|s| s.id)))
            .max()
            .unwrap_or(0);
        if doc.next_id <= max_id {
            doc.next_id = max_id + 1;
        }
        Self {
            doc,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    pub fn tasks(&self) -> &[TaskItem] {
        &self.doc.tasks
    }

    pub fn counts(&self) -> (usize, usize) {
        let total = self.doc.tasks.len();
        let done = self.doc.tasks.iter().filter(|t| t.completed).count();
        (done, total)
    }

    fn push_undo(&mut self) {
        const MAX_UNDO: usize = 64;
        if self.undo_stack.len() >= MAX_UNDO {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(self.doc.tasks.clone());
        self.redo_stack.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(self.doc.tasks.clone());
            self.doc.tasks = prev;
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.doc.tasks.clone());
            self.doc.tasks = next;
            true
        } else {
            false
        }
    }

    pub fn alloc_id(&mut self) -> u64 {
        let id = self.doc.next_id.max(1);
        self.doc.next_id = id + 1;
        id
    }

    pub fn add_task(&mut self, title: String, priority: Priority, due_date: Option<String>) -> u64 {
        let trimmed = title.trim().to_string();
        if trimmed.is_empty() {
            return 0;
        }
        self.push_undo();
        let id = self.alloc_id();
        self.doc.tasks.push(TaskItem {
            id,
            title: trimmed,
            completed: false,
            priority,
            due_date: due_date.filter(|s| !s.trim().is_empty()),
            subtasks: Vec::new(),
        });
        id
    }

    pub fn add_subtask(&mut self, parent_id: u64, title: String) -> Option<u64> {
        let trimmed = title.trim().to_string();
        if trimmed.is_empty() {
            return None;
        }
        if !self.doc.tasks.iter().any(|t| t.id == parent_id) {
            return None;
        }
        self.push_undo();
        let sub_id = self.alloc_id();
        if let Some(task) = self.doc.tasks.iter_mut().find(|t| t.id == parent_id) {
            task.subtasks.push(SubTask {
                id: sub_id,
                title: trimmed,
                completed: false,
            });
            return Some(sub_id);
        }
        None
    }

    pub fn toggle_task(&mut self, id: u64) -> bool {
        if let Some(idx) = self.doc.tasks.iter().position(|t| t.id == id) {
            self.push_undo();
            self.doc.tasks[idx].completed = !self.doc.tasks[idx].completed;
            true
        } else {
            false
        }
    }

    pub fn toggle_subtask(&mut self, parent_id: u64, sub_id: u64) -> bool {
        let exists = self
            .doc
            .tasks
            .iter()
            .find(|t| t.id == parent_id)
            .is_some_and(|t| t.subtasks.iter().any(|s| s.id == sub_id));
        if !exists {
            return false;
        }
        self.push_undo();
        if let Some(task) = self.doc.tasks.iter_mut().find(|t| t.id == parent_id) {
            if let Some(sub) = task.subtasks.iter_mut().find(|s| s.id == sub_id) {
                sub.completed = !sub.completed;
                return true;
            }
        }
        false
    }

    pub fn update_task(
        &mut self,
        id: u64,
        title: String,
        priority: Priority,
        due_date: Option<String>,
    ) -> bool {
        let trimmed = title.trim().to_string();
        if trimmed.is_empty() {
            return false;
        }
        if !self.doc.tasks.iter().any(|t| t.id == id) {
            return false;
        }
        self.push_undo();
        if let Some(task) = self.doc.tasks.iter_mut().find(|t| t.id == id) {
            task.title = trimmed;
            task.priority = priority;
            task.due_date = due_date.filter(|s| !s.trim().is_empty());
            return true;
        }
        false
    }

    pub fn delete_task(&mut self, id: u64) -> bool {
        if let Some(idx) = self.doc.tasks.iter().position(|t| t.id == id) {
            self.push_undo();
            self.doc.tasks.remove(idx);
            true
        } else {
            false
        }
    }

    pub fn delete_subtask(&mut self, parent_id: u64, sub_id: u64) -> bool {
        let exists = self
            .doc
            .tasks
            .iter()
            .find(|t| t.id == parent_id)
            .is_some_and(|t| t.subtasks.iter().any(|s| s.id == sub_id));
        if !exists {
            return false;
        }
        self.push_undo();
        if let Some(task) = self.doc.tasks.iter_mut().find(|t| t.id == parent_id) {
            task.subtasks.retain(|s| s.id != sub_id);
            return true;
        }
        false
    }

    pub fn move_task(&mut self, from_idx: usize, to_idx: usize) -> bool {
        let len = self.doc.tasks.len();
        if from_idx >= len || to_idx >= len || from_idx == to_idx {
            return false;
        }
        self.push_undo();
        let item = self.doc.tasks.remove(from_idx);
        self.doc.tasks.insert(to_idx, item);
        true
    }

    pub fn replace_from_external(&mut self, doc: TaskDocument) {
        *self = Self::from_document(doc);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_toggle_reorder_undo_redo() {
        let mut store = TaskStore::from_document(TaskDocument {
            schema_version: 1,
            next_id: 1,
            tasks: vec![],
        });

        let id1 = store.add_task("First".to_string(), Priority::High, None);
        let id2 = store.add_task(
            "Second".to_string(),
            Priority::Low,
            Some("2026-12-31".into()),
        );
        assert_eq!(store.tasks().len(), 2);
        assert_eq!(store.counts(), (0, 2));

        assert!(store.toggle_task(id1));
        assert_eq!(store.counts(), (1, 2));

        assert!(store.move_task(0, 1));
        assert_eq!(store.tasks()[0].id, id2);
        assert_eq!(store.tasks()[1].id, id1);

        // Undo reorder
        assert!(store.undo());
        assert_eq!(store.tasks()[0].id, id1);

        // Undo toggle
        assert!(store.undo());
        assert_eq!(store.counts(), (0, 2));

        // Redo toggle
        assert!(store.redo());
        assert_eq!(store.counts(), (1, 2));
    }

    #[test]
    fn subtasks_and_delete() {
        let mut store = TaskStore::from_document(TaskDocument {
            schema_version: 1,
            next_id: 1,
            tasks: vec![],
        });
        let pid = store.add_task("Parent".into(), Priority::None, None);
        let sid = store.add_subtask(pid, "Child".into()).unwrap();
        assert!(store.toggle_subtask(pid, sid));
        assert!(store.tasks()[0].subtasks[0].completed);
        assert!(store.delete_subtask(pid, sid));
        assert!(store.tasks()[0].subtasks.is_empty());
        assert!(store.delete_task(pid));
        assert!(store.tasks().is_empty());
        assert!(store.undo());
        assert_eq!(store.tasks().len(), 1);
    }
}

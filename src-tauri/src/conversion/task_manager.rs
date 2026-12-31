use super::task::ConversionTask;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Debug)]
pub struct TaskManager {
    tasks: Arc<Mutex<HashMap<String, ConversionTask>>>,
}

impl TaskManager {
    pub fn new() -> Self {
        Self {
            tasks: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn create_task(&self, task: ConversionTask) -> Result<String, String> {
        let mut tasks = self.tasks.lock().unwrap();
        if tasks.contains_key(&task.id) {
            return Err("duplicate task id".to_string());
        }
        let id = task.id.clone();
        tasks.insert(id.clone(), task);
        Ok(id)
    }

    pub fn get_task(&self, id: &str) -> Option<ConversionTask> {
        let tasks = self.tasks.lock().unwrap();
        tasks.get(id).cloned()
    }

    pub fn get_all_tasks(&self) -> Vec<ConversionTask> {
        let tasks = self.tasks.lock().unwrap();
        tasks.values().cloned().collect()
    }

    pub fn update_task(&self, task: ConversionTask) -> Result<(), String> {
        let mut tasks = self.tasks.lock().unwrap();
        if !tasks.contains_key(&task.id) {
            return Err("task not found".to_string());
        }
        tasks.insert(task.id.clone(), task);
        Ok(())
    }

    pub fn remove_task(&self, id: &str) -> bool {
        let mut tasks = self.tasks.lock().unwrap();
        tasks.remove(id).is_some()
    }

    pub fn clear_completed(&self) {
        let mut tasks = self.tasks.lock().unwrap();
        tasks.retain(|_, task| {
            !matches!(
                task.status,
                super::task::TaskStatus::Success
                    | super::task::TaskStatus::Failed
                    | super::task::TaskStatus::Cancelled
            )
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conversion::formats::FileFormat;
    use crate::conversion::task::TaskStatus;

    #[test]
    fn test_create_task_success() {
        let manager = TaskManager::new();
        let task = ConversionTask::new("test.png".into(), FileFormat::Png, FileFormat::Jpg);
        let expected_id = task.id.clone();
        let id = manager.create_task(task).unwrap();
        assert_eq!(id, expected_id);
    }

    #[test]
    fn test_create_task_duplicate() {
        let manager = TaskManager::new();
        let task = ConversionTask::new("test.png".into(), FileFormat::Png, FileFormat::Jpg);
        let _ = manager.create_task(task.clone()).unwrap();
        let result = manager.create_task(task);
        assert!(result.is_err());
        assert_eq!(result.unwrap_err(), "duplicate task id");
    }

    #[test]
    fn test_get_task() {
        let manager = TaskManager::new();
        let task = ConversionTask::new("test.png".into(), FileFormat::Png, FileFormat::Jpg);
        let _ = manager.create_task(task.clone()).unwrap();
        let retrieved = manager.get_task(&task.id).unwrap();
        assert_eq!(retrieved.id, task.id);
    }

    #[test]
    fn test_update_task() {
        let manager = TaskManager::new();
        let mut task = ConversionTask::new("test.png".into(), FileFormat::Png, FileFormat::Jpg);
        let _ = manager.create_task(task.clone()).unwrap();
        task.set_status(TaskStatus::Success);
        let result = manager.update_task(task);
        assert!(result.is_ok());
    }

    #[test]
    fn test_remove_task() {
        let manager = TaskManager::new();
        let task = ConversionTask::new("test.png".into(), FileFormat::Png, FileFormat::Jpg);
        let _ = manager.create_task(task.clone()).unwrap();
        assert!(manager.remove_task(&task.id));
        assert!(!manager.remove_task(&task.id));
    }

    #[test]
    fn test_clear_completed() {
        let manager = TaskManager::new();
        let mut task1 = ConversionTask::new("test1.png".into(), FileFormat::Png, FileFormat::Jpg);
        let task2 = ConversionTask::new("test2.png".into(), FileFormat::Png, FileFormat::Jpg);
        let mut task3 = ConversionTask::new("test3.png".into(), FileFormat::Png, FileFormat::Jpg);
        task1.set_status(TaskStatus::Success);
        task3.set_status(TaskStatus::Failed);
        let _ = manager.create_task(task1.clone());
        let _ = manager.create_task(task2.clone());
        let _ = manager.create_task(task3.clone());
        manager.clear_completed();
        assert!(manager.get_task(&task1.id).is_none());
        assert!(manager.get_task(&task2.id).is_some());
        assert!(manager.get_task(&task3.id).is_none());
    }

    #[test]
    fn test_concurrent_access() {
        let manager = Arc::new(TaskManager::new());
        let handles: Vec<_> = (0..10)
            .map(|i| {
                let m = Arc::clone(&manager);
                std::thread::spawn(move || {
                    let task = ConversionTask::new(
                        format!("test{}.png", i).into(),
                        FileFormat::Png,
                        FileFormat::Jpg,
                    );
                    let _ = m.create_task(task);
                    m.get_task(&format!("test{}.png", i))
                })
            })
            .collect();
        for h in handles {
            let _ = h.join().unwrap();
        }
        assert_eq!(manager.get_all_tasks().len(), 10);
    }
}

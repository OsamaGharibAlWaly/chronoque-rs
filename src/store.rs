use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::{Mutex, Notify};

use crate::config::now_ms;
use crate::models::{Crontab, Signal, SignalBus, Task, TaskId, TaskOptions, TaskStatus};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueueStats {
    pub ready_count: usize,
    pub scheduled_count: usize,
    pub total_tasks: usize,
    pub completed: usize,
    pub failed: usize,
    pub retrying: usize,
    pub expired: usize,
    pub revoked: usize,
    pub interrupted: usize,
}

#[derive(Clone)]
pub struct PeriodicEntry {
    pub task_name: String,
    pub payload: Value,
    pub schedule: Crontab,
    pub options: TaskOptions,
}

pub struct StoreState {
    pub tasks: HashMap<TaskId, Task>,
    pub ready_queue: VecDeque<TaskId>,
    pub scheduled_ids: Vec<TaskId>,
    pub periodic_jobs: Vec<PeriodicEntry>,
    pub signals: SignalBus,
}

impl StoreState {
    pub fn new(signals: SignalBus) -> Self {
        Self {
            tasks: HashMap::new(),
            ready_queue: VecDeque::new(),
            scheduled_ids: Vec::new(),
            periodic_jobs: Vec::new(),
            signals,
        }
    }

    pub fn emit_signal(&self, signal: Signal, task: &Task) {
        self.signals.emit(signal, task);
    }
}

#[derive(Clone)]
pub struct TaskStore {
    pub(crate) inner: Arc<Mutex<StoreState>>,
    pub(crate) notify: Arc<Notify>,
}

impl TaskStore {
    pub fn new(signals: SignalBus) -> Self {
        Self {
            inner: Arc::new(Mutex::new(StoreState::new(signals))),
            notify: Arc::new(Notify::new()),
        }
    }

    pub fn notify_handle(&self) -> Arc<Notify> {
        self.notify.clone()
    }

    pub async fn enqueue(&self, mut task: Task) -> TaskId {
        let id = task.id;
        {
            let mut guard = self.inner.lock().await;
            if task.status == TaskStatus::Scheduled {
                task.status = TaskStatus::Scheduled;
                guard.scheduled_ids.push(id);
                guard.signals.emit(Signal::Scheduled, &task);
                guard.tasks.insert(id, task);
            } else {
                task.status = TaskStatus::Enqueued;
                guard.ready_queue.push_back(id);
                guard.signals.emit(Signal::Enqueued, &task);
                guard.tasks.insert(id, task);
                self.notify.notify_one();
            }
        }
        id
    }

    #[allow(dead_code)] // public API, not exercised by the demo
    pub async fn schedule_at(&self, mut task: Task, eta_ms: i64) -> TaskId {
        task.eta_ms = Some(eta_ms);
        task.status = TaskStatus::Scheduled;
        self.enqueue(task).await
    }

    pub async fn register_periodic(
        &self,
        task_name: impl Into<String>,
        payload: Value,
        schedule: Crontab,
        options: TaskOptions,
    ) {
        let mut guard = self.inner.lock().await;
        guard.periodic_jobs.push(PeriodicEntry {
            task_name: task_name.into(),
            payload,
            schedule,
            options,
        });
    }

    #[allow(dead_code)] // public API, not exercised by the demo
    pub async fn revoke(&self, task_id: TaskId) -> bool {
        let mut guard = self.inner.lock().await;
        if let Some(task) = guard.tasks.get_mut(&task_id) {
            task.revoked = true;
            if matches!(task.status, TaskStatus::Enqueued | TaskStatus::Scheduled | TaskStatus::Retrying) {
                task.status = TaskStatus::Revoked;
                let snapshot = task.clone();
                guard.signals.emit(Signal::Revoked, &snapshot);
            }
            return true;
        }
        false
    }

    pub async fn claim_next_task(&self) -> Option<Task> {
        let current_ms = now_ms();
        let mut guard = self.inner.lock().await;

        while let Some(id) = guard.ready_queue.pop_front() {
            let Some(mut task) = guard.tasks.remove(&id) else {
                continue;
            };

            if task.revoked {
                task.status = TaskStatus::Revoked;
                let snap = task.clone();
                guard.signals.emit(Signal::Revoked, &snap);
                guard.tasks.insert(id, task);
                continue;
            }

            if task.is_expired(current_ms) {
                task.status = TaskStatus::Expired;
                let snap = task.clone();
                guard.signals.emit(Signal::Expired, &snap);
                guard.tasks.insert(id, task);
                continue;
            }

            task.status = TaskStatus::Executing;
            task.attempts += 1;
            let snap = task.clone();
            guard.signals.emit(Signal::Executing, &snap);
            guard.tasks.insert(id, snap.clone());
            return Some(snap);
        }

        None
    }

    pub async fn record_success(&self, task_id: TaskId, result: Value) {
        let mut guard = self.inner.lock().await;
        if let Some(task) = guard.tasks.get_mut(&task_id) {
            task.status = TaskStatus::Complete;
            task.result = Some(result);
            task.last_error = None;
            let snap = task.clone();
            guard.signals.emit(Signal::Complete, &snap);
        }
    }

    pub async fn record_failure_or_retry(&self, task_id: TaskId, error_msg: String) {
        let current_ms = now_ms();
        let mut should_notify = false;
        let mut guard = self.inner.lock().await;

        let Some(mut task) = guard.tasks.get(&task_id).cloned() else {
            return;
        };
        task.last_error = Some(error_msg);

        if task.revoked {
            task.status = TaskStatus::Revoked;
            guard.tasks.insert(task_id, task.clone());
            guard.signals.emit(Signal::Revoked, &task);
            return;
        }

        if task.is_expired(current_ms) {
            task.status = TaskStatus::Expired;
            guard.tasks.insert(task_id, task.clone());
            guard.signals.emit(Signal::Expired, &task);
            return;
        }

        if task.attempts <= task.max_retries {
            let delay = task.compute_backoff_ms() as i64;
            task.status = TaskStatus::Retrying;
            guard.tasks.insert(task_id, task.clone());
            guard.signals.emit(Signal::Retrying, &task);

            if delay > 0 {
                task.eta_ms = Some(current_ms + delay);
                task.status = TaskStatus::Scheduled;
                guard.scheduled_ids.push(task_id);
                guard.tasks.insert(task_id, task.clone());
                guard.signals.emit(Signal::Scheduled, &task);
            } else {
                task.status = TaskStatus::Enqueued;
                guard.ready_queue.push_back(task_id);
                guard.tasks.insert(task_id, task.clone());
                guard.signals.emit(Signal::Enqueued, &task);
                should_notify = true;
            }
        } else {
            task.status = TaskStatus::Error;
            guard.tasks.insert(task_id, task.clone());
            guard.signals.emit(Signal::Error, &task);
        }

        drop(guard);
        if should_notify {
            self.notify.notify_one();
        }
    }

    pub async fn mark_interrupted(&self, task_id: TaskId, reason: &str) {
        let mut guard = self.inner.lock().await;
        if let Some(task) = guard.tasks.get_mut(&task_id) {
            task.status = TaskStatus::Interrupted;
            task.last_error = Some(reason.to_string());
            let snap = task.clone();
            guard.signals.emit(Signal::Interrupted, &snap);
        }
    }

    pub async fn get_result(&self, task_id: TaskId) -> Option<Task> {
        let guard = self.inner.lock().await;
        guard.tasks.get(&task_id).cloned()
    }

    pub async fn stats(&self) -> QueueStats {
        let guard = self.inner.lock().await;
        let mut completed = 0;
        let mut failed = 0;
        let mut retrying = 0;
        let mut expired = 0;
        let mut revoked = 0;
        let mut interrupted = 0;

        for t in guard.tasks.values() {
            match t.status {
                TaskStatus::Complete => completed += 1,
                TaskStatus::Error => failed += 1,
                TaskStatus::Retrying => retrying += 1,
                TaskStatus::Expired => expired += 1,
                TaskStatus::Revoked => revoked += 1,
                TaskStatus::Interrupted => interrupted += 1,
                TaskStatus::Enqueued | TaskStatus::Scheduled | TaskStatus::Executing => {}
            }
        }

        QueueStats {
            ready_count: guard.ready_queue.len(),
            scheduled_count: guard.scheduled_ids.len(),
            total_tasks: guard.tasks.len(),
            completed,
            failed,
            retrying,
            expired,
            revoked,
            interrupted,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use serde_json::json;

    #[tokio::test]
    async fn failure_with_delay_schedules_retry() {
        let store = TaskStore::new(SignalBus::default());
        let task = Task::new(
            "boom",
            json!({}),
            &Config::default(),
            TaskOptions {
                max_retries: Some(3),
                retry_delay_ms: Some(50),
                ..Default::default()
            },
        );
        let id = task.id;
        store.enqueue(task).await;
        store.record_failure_or_retry(id, "fail".into()).await;

        let updated = store.get_result(id).await.unwrap();
        assert_eq!(updated.status, TaskStatus::Scheduled);
        assert!(updated.eta_ms.is_some());
    }
}

use std::time::Duration;

use tokio::sync::watch;

use crate::config::{now_ms, Config};
use crate::models::{Signal, Task, TaskStatus};
use crate::store::TaskStore;

pub async fn run_scheduler_tick(store: &TaskStore, cfg: &Config) {
    let current_ms = now_ms();
    let mut newly_ready = 0usize;
    let mut tasks_to_add: Vec<Task> = Vec::new();

    {
        let mut guard = store.inner.lock().await;

        let mut remaining_scheduled = Vec::with_capacity(guard.scheduled_ids.len());
        let scheduled_ids = std::mem::take(&mut guard.scheduled_ids);

        for id in scheduled_ids {
            let Some(mut task) = guard.tasks.remove(&id) else {
                continue;
            };

            if task.revoked {
                task.status = TaskStatus::Revoked;
                let snap = task.clone();
                guard.emit_signal(Signal::Revoked, &snap);
                guard.tasks.insert(id, task);
                continue;
            }

            if task.is_expired(current_ms) {
                task.status = TaskStatus::Expired;
                let snap = task.clone();
                guard.emit_signal(Signal::Expired, &snap);
                guard.tasks.insert(id, task);
                continue;
            }

            let is_due = task.eta_ms.map(|eta| current_ms >= eta).unwrap_or(true);
            if is_due {
                task.status = TaskStatus::Enqueued;
                let snap = task.clone();
                guard.emit_signal(Signal::Enqueued, &snap);
                guard.tasks.insert(id, task);
                guard.ready_queue.push_back(id);
                newly_ready += 1;
            } else {
                guard.tasks.insert(id, task);
                remaining_scheduled.push(id);
            }
        }

        guard.scheduled_ids = remaining_scheduled;

        if cfg.enable_periodic {
            for entry in &mut guard.periodic_jobs {
                if entry.schedule.is_due(current_ms) {
                    let task = Task::new(
                        entry.task_name.clone(),
                        entry.payload.clone(),
                        cfg,
                        entry.options.clone(),
                    );
                    tasks_to_add.push(task);
                }
            }
        }
    }

    for mut t in tasks_to_add {
        t.status = TaskStatus::Enqueued;
        let id = t.id;
        let mut guard = store.inner.lock().await;
        let snap = t.clone();
        guard.emit_signal(Signal::Enqueued, &snap);
        guard.tasks.insert(id, t);
        guard.ready_queue.push_back(id);
        newly_ready += 1;
    }

    if newly_ready > 0 {
        store.notify.notify_waiters();
    }
}

pub async fn scheduler_loop(
    store: TaskStore,
    cfg: Config,
    mut shutdown_rx: watch::Receiver<bool>,
) {
    let mut interval = tokio::time::interval(Duration::from_millis(cfg.poll_interval_ms));
    loop {
        tokio::select! {
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    break;
                }
            }
            _ = interval.tick() => {
                run_scheduler_tick(&store, &cfg).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{SignalBus, TaskOptions};
    use serde_json::json;

    #[tokio::test]
    async fn due_eta_is_promoted_to_ready_queue() {
        let store = TaskStore::new(SignalBus::default());
        let cfg = Config::default();
        let task = Task::new("late", json!({}), &cfg, TaskOptions::default());
        let id = store.schedule_at(task, now_ms() - 1).await;

        run_scheduler_tick(&store, &cfg).await;

        let guard = store.inner.lock().await;
        assert_eq!(guard.tasks[&id].status, TaskStatus::Enqueued);
        assert!(guard.ready_queue.contains(&id));
        assert!(guard.scheduled_ids.is_empty());
    }
}

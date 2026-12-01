use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{watch, Mutex};
use tokio::time::{sleep, timeout, Instant};

use crate::config::Config;
use crate::models::{HandlerRegistry, Task, TaskId};
use crate::store::TaskStore;

async fn execute_single_task(task: Task, handlers: &HandlerRegistry, store: &TaskStore) {
    let Some(handler) = handlers.get(&task.name) else {
        store
            .record_failure_or_retry(task.id, format!("unknown handler '{}'", task.name))
            .await;
        return;
    };

    let outcome = if let Some(ms) = task.timeout_ms {
        match timeout(Duration::from_millis(ms), handler(task.payload.clone())).await {
            Ok(res) => res,
            Err(_) => Err(format!("task '{}' timed out after {}ms", task.name, ms)),
        }
    } else {
        handler(task.payload.clone()).await
    };

    match outcome {
        Ok(val) => store.record_success(task.id, val).await,
        Err(err) => store.record_failure_or_retry(task.id, err).await,
    }
}

pub async fn run_immediate(task: Task, handlers: &HandlerRegistry, store: &TaskStore) -> TaskId {
    let id = store.enqueue(task).await;
    if let Some(claimed) = store.claim_next_task().await {
        execute_single_task(claimed, handlers, store).await;
    }
    id
}

pub async fn run_worker_pool(
    store: TaskStore,
    handlers: HandlerRegistry,
    cfg: Config,
    mut shutdown_rx: watch::Receiver<bool>,
) {
    let in_flight: Arc<Mutex<HashMap<TaskId, tokio::task::JoinHandle<()>>>> =
        Arc::new(Mutex::new(HashMap::new()));
    let mut handles = Vec::with_capacity(cfg.workers);

    for worker_idx in 0..cfg.workers {
        let store_c = store.clone();
        let handlers_c = handlers.clone();
        let in_flight_c = in_flight.clone();
        let mut rx_c = shutdown_rx.clone();

        let h = tokio::spawn(async move {
            loop {
                if *rx_c.borrow() {
                    break;
                }

                let claimed = store_c.claim_next_task().await;
                let Some(task) = claimed else {
                    let notify = store_c.notify_handle();
                    tokio::select! {
                        _ = rx_c.changed() => {
                            if *rx_c.borrow() {
                                break;
                            }
                        }
                        _ = notify.notified() => {}
                    }
                    continue;
                };

                let task_id = task.id;
                let store_job = store_c.clone();
                let handlers_job = handlers_c.clone();
                let in_flight_cleanup = in_flight_c.clone();

                let job_handle = tokio::spawn(async move {
                    execute_single_task(task, &handlers_job, &store_job).await;
                    let mut map = in_flight_cleanup.lock().await;
                    map.remove(&task_id);
                });

                {
                    let mut map = in_flight_c.lock().await;
                    map.insert(task_id, job_handle);
                }

                let _ = worker_idx;
            }
        });

        handles.push(h);
    }

    let _ = shutdown_rx.changed().await;
    for h in handles {
        let _ = h.await;
    }

    let grace_deadline = Instant::now() + Duration::from_millis(cfg.shutdown_timeout_ms);
    loop {
        let remaining_ids: Vec<TaskId> = {
            let map = in_flight.lock().await;
            map.keys().copied().collect()
        };
        if remaining_ids.is_empty() {
            break;
        }
        if Instant::now() >= grace_deadline {
            let pending: Vec<(TaskId, tokio::task::JoinHandle<()>)> = {
                let mut map = in_flight.lock().await;
                map.drain().collect()
            };
            for (tid, jh) in pending {
                jh.abort();
                store.mark_interrupted(tid, "shutdown timeout exceeded").await;
            }
            break;
        }
        sleep(Duration::from_millis(25)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::models::{SignalBus, TaskOptions, TaskStatus};
    use serde_json::{json, Value};

    #[tokio::test]
    async fn immediate_task_completes() {
        let store = TaskStore::new(SignalBus::default());
        let mut handlers = HandlerRegistry::default();
        handlers.register("echo", |payload: Value| async move { Ok(payload) });

        let task = Task::new(
            "echo",
            json!({"x": 1}),
            &Config::default(),
            TaskOptions::default(),
        );
        let id = run_immediate(task, &handlers, &store).await;

        let updated = store.get_result(id).await.unwrap();
        assert_eq!(updated.status, TaskStatus::Complete);
    }
}

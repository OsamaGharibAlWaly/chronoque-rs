mod config;
mod models;
mod scheduler;
mod store;
mod worker;

use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::time::sleep;

use crate::config::{now_ms, Config};
use crate::models::{Crontab, HandlerRegistry, SignalBus, Task, TaskOptions};
use crate::scheduler::scheduler_loop;
use crate::store::TaskStore;
use crate::worker::{run_immediate, run_worker_pool};

fn build_sample_handlers() -> HandlerRegistry {
    let mut reg = HandlerRegistry::default();

    reg.register("send_email", |payload: Value| async move {
        sleep(Duration::from_millis(20)).await;
        let to = payload
            .get("to")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown@example.com");
        Ok(json!({ "delivered_to": to, "status": "sent" }))
    });

    reg.register("process_batch", |payload: Value| async move {
        let items = payload
            .get("items")
            .and_then(|v| v.as_array())
            .map(|a| a.len())
            .unwrap_or(0);
        sleep(Duration::from_millis(30)).await;
        Ok(json!({ "processed_items": items }))
    });

    reg.register("flaky_job", |payload: Value| async move {
        let fail_times = payload
            .get("fail_times")
            .and_then(|v| v.as_u64())
            .unwrap_or(1);
        static ATTEMPT_COUNTER: std::sync::atomic::AtomicU64 =
            std::sync::atomic::AtomicU64::new(0);
        let attempt = ATTEMPT_COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        if attempt <= fail_times {
            Err(format!("transient failure on attempt {}", attempt))
        } else {
            Ok(json!({ "recovered_on_attempt": attempt }))
        }
    });

    reg.register("periodic_heartbeat", |_payload: Value| async move {
        Ok(json!({ "beat_ms": now_ms() }))
    });

    reg
}

#[tokio::main]
async fn main() {
    let mut cfg = Config::from_env_and_args();
    if std::env::args().len() == 1 {
        cfg.poll_interval_ms = 50;
        cfg.shutdown_timeout_ms = 500;
    }

    let mut signals = SignalBus::default();
    signals.on(Arc::new(|sig, task| {
        println!(
            "[SIGNAL {:?}] task={} ({}) attempts={}",
            sig, task.name, task.id, task.attempts
        );
    }));

    let store = TaskStore::new(signals);
    let handlers = build_sample_handlers();

    store
        .register_periodic(
            "periodic_heartbeat",
            json!({ "source": "crontab" }),
            Crontab::every_seconds(1),
            TaskOptions {
                max_retries: Some(1),
                ..Default::default()
            },
        )
        .await;

    let t1 = Task::new(
        "send_email",
        json!({ "to": "ops@example.com" }),
        &cfg,
        TaskOptions::default(),
    );
    let t2 = Task::new(
        "flaky_job",
        json!({ "fail_times": 2 }),
        &cfg,
        TaskOptions {
            max_retries: Some(3),
            retry_delay_ms: Some(80),
            exponential_backoff: true,
            ..Default::default()
        },
    );
    let t3 = Task::new(
        "process_batch",
        json!({ "items": [1, 2, 3, 4] }),
        &cfg,
        TaskOptions {
            delay_ms: Some(120),
            timeout_ms: Some(500),
            ..Default::default()
        },
    );

    if cfg.immediate {
        let id = run_immediate(t1, &handlers, &store).await;
        if let Some(res) = store.get_result(id).await {
            println!("Immediate result: {:?}", res.result);
        }
        return;
    }

    let _id1 = store.enqueue(t1).await;
    let _id2 = store.enqueue(t2).await;
    let _id3 = store.enqueue(t3).await;

    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);

    let sched_handle = tokio::spawn(scheduler_loop(store.clone(), cfg.clone(), shutdown_rx.clone()));
    let worker_handle = tokio::spawn(run_worker_pool(
        store.clone(),
        handlers.clone(),
        cfg.clone(),
        shutdown_rx.clone(),
    ));

    sleep(Duration::from_millis(650)).await;
    let _ = shutdown_tx.send(true);

    let _ = sched_handle.await;
    let _ = worker_handle.await;

    let stats = store.stats().await;
    println!("Final stats: {}", serde_json::to_string_pretty(&stats).unwrap_or_default());
}

// Measured Rust workload: same in-memory queue, one worker, no-op handler.
#![allow(dead_code)]

#[path = "../src/config.rs"]
mod config;
#[path = "../src/models.rs"]
mod models;
#[path = "../src/scheduler.rs"]
mod scheduler;
#[path = "../src/store.rs"]
mod store;
#[path = "../src/worker.rs"]
mod worker;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use tokio::sync::watch;
use tokio::time::sleep;

use crate::config::Config;
use crate::models::{HandlerRegistry, SignalBus, Task, TaskOptions};
use crate::scheduler::scheduler_loop;
use crate::store::TaskStore;
use crate::worker::run_worker_pool;

fn now_ns() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64
}

fn rss_bytes() -> (u64, u64) {
    use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    unsafe {
        let mut counters: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        let size = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        if GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size) == 0 {
            return (0, 0);
        }
        (counters.WorkingSetSize as u64, counters.PeakWorkingSetSize as u64)
    }
}

fn cpu_ms() -> f64 {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

    unsafe {
        let zero = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
        if GetProcessTimes(GetCurrentProcess(), &mut created, &mut exited, &mut kernel, &mut user) == 0 {
            return 0.0;
        }
        let ticks = |ft: FILETIME| ((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64;
        (ticks(kernel) + ticks(user)) as f64 / 10_000.0
    }
}

fn env_u64(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() as f64) * p).ceil() as usize - 1;
    sorted[idx.min(sorted.len() - 1)]
}

// Two executor threads so the scheduler and worker run while tasks are enqueued.
#[tokio::main(flavor = "multi_thread", worker_threads = 2)]
async fn main() {
    let start_ns = now_ns();
    let cpu_start = cpu_ms();
    let (rss_start, _) = rss_bytes();
    let n = env_u64("BENCH_N", 2000) as usize;
    let delayed_n = env_u64("BENCH_DELAYED_N", 50) as usize;
    let delay_ms = env_u64("BENCH_DELAY_MS", 100);

    let mut cfg = Config::default();
    cfg.workers = 1;
    cfg.poll_interval_ms = 10;
    cfg.shutdown_timeout_ms = 500;
    cfg.enable_periodic = false;

    let records: Arc<Mutex<Vec<(bool, u64, u64)>>> = Arc::new(Mutex::new(Vec::with_capacity(n)));
    let first_done: Arc<AtomicU64> = Arc::new(AtomicU64::new(0));
    let records_h = records.clone();
    let first_done_h = first_done.clone();
    let mut handlers = HandlerRegistry::default();
    handlers.register("bench_noop", move |payload: Value| {
        let recs = records_h.clone();
        let first_done = first_done_h.clone();
        async move {
            let start_ns = payload[0].as_u64().unwrap_or(0);
            let delayed = payload[1].as_bool().unwrap_or(false);
            let _ = first_done.compare_exchange(0, now_ns(), Ordering::SeqCst, Ordering::Relaxed);
            recs.lock().unwrap().push((delayed, start_ns, now_ns()));
            Ok(Value::Null)
        }
    });

    let store = TaskStore::new(SignalBus::default());
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let sched_handle = tokio::spawn(scheduler_loop(store.clone(), cfg.clone(), shutdown_rx.clone()));
    let worker_handle = tokio::spawn(run_worker_pool(
        store.clone(),
        handlers,
        cfg.clone(),
        shutdown_rx,
    ));

    let enqueue_start = Instant::now();
    for i in 0..n {
        let delayed = i >= n - delayed_n;
        let opts = if delayed {
            TaskOptions {
                delay_ms: Some(delay_ms as i64),
                ..Default::default()
            }
        } else {
            TaskOptions::default()
        };
        let payload = json!([now_ns(), delayed]);
        store.enqueue(Task::new("bench_noop", payload, &cfg, opts)).await;
        if i % 500 == 0 {
            tokio::task::yield_now().await;
        }
    }
    let enqueue_ms = enqueue_start.elapsed().as_secs_f64() * 1000.0;
    let (rss_after_enqueue, _) = rss_bytes();

    let deadline = Instant::now() + Duration::from_secs(60);
    while records.lock().unwrap().len() < n {
        if Instant::now() >= deadline {
            panic!("benchmark timed out waiting for tasks");
        }
        sleep(Duration::from_millis(1)).await;
    }
    let wall_ms = enqueue_start.elapsed().as_secs_f64() * 1000.0;

    let _ = shutdown_tx.send(true);
    let _ = sched_handle.await;
    let _ = worker_handle.await;

    let (rss_end, rss_peak) = rss_bytes();
    let rss_avg = ((rss_start + rss_after_enqueue + rss_end) / 3) as f64;

    let recs = records.lock().unwrap().clone();
    let mut immediate: Vec<f64> = recs
        .iter()
        .filter(|(delayed, _, _)| !delayed)
        .map(|(_, s, e)| (*e as f64 - *s as f64) / 1_000_000.0)
        .collect();
    let mut schedule_error: Vec<f64> = recs
        .iter()
        .filter(|(delayed, _, _)| *delayed)
        .map(|(_, s, e)| {
            let expected = *s as f64 + delay_ms as f64 * 1_000_000.0;
            (*e as f64 - expected) / 1_000_000.0
        })
        .collect();
    immediate.sort_by(|a, b| a.partial_cmp(b).unwrap());
    schedule_error.sort_by(|a, b| a.partial_cmp(b).unwrap());

    let avg = |v: &[f64]| -> f64 {
        if v.is_empty() { 0.0 } else { v.iter().sum::<f64>() / v.len() as f64 }
    };

    let first_done_ns = first_done.load(Ordering::SeqCst);
    let cold_start_ms = if first_done_ns > start_ns {
        (first_done_ns - start_ns) as f64 / 1_000_000.0
    } else {
        0.0
    };

    println!(
        "{}",
        json!({
            "engine": "rust",
            "n": n,
            "delayed_n": delayed_n,
            "enqueue_ms": enqueue_ms,
            "enqueue_us_per_task": enqueue_ms * 1000.0 / n as f64,
            "wall_ms": wall_ms,
            "throughput_tasks_per_sec": n as f64 / (wall_ms / 1000.0),
            "latency_ms": {
                "avg": avg(&immediate),
                "p50": percentile(&immediate, 0.50),
                "p95": percentile(&immediate, 0.95),
                "p99": percentile(&immediate, 0.99)
            },
            "schedule_error_ms": {
                "avg": avg(&schedule_error),
                "p95": percentile(&schedule_error, 0.95)
            },
            "cold_start_ms": cold_start_ms,
            "cpu_ms": cpu_ms() - cpu_start,
            "rss_avg_bytes": rss_avg,
            "rss_peak_bytes": rss_peak as f64,
            "records": recs.len()
        })
    );
}

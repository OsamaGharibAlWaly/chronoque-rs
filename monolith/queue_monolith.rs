// ============================================================================
// [SECTION 1: CONFIG] Configuration parsing & defaults (lines ~10-75)
// ============================================================================

use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::panic::{self, AssertUnwindSafe};
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::{Mutex, Notify};
use tokio::time::{sleep, timeout, Instant};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub workers: usize,
    pub poll_interval_ms: u64,
    pub default_max_retries: u32,
    pub default_retry_delay_ms: u64,
    pub shutdown_timeout_ms: u64,
    pub immediate: bool,
    pub enable_periodic: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            workers: 4,
            poll_interval_ms: 100,
            default_max_retries: 3,
            default_retry_delay_ms: 250,
            shutdown_timeout_ms: 2000,
            immediate: false,
            enable_periodic: true,
        }
    }
}

impl Config {
    pub fn from_env_and_args() -> Self {
        let mut cfg = Self::default();

        if let Ok(v) = std::env::var("RPQ_WORKERS") {
            if let Ok(n) = v.parse::<usize>() {
                cfg.workers = n.max(1);
            }
        }
        if let Ok(v) = std::env::var("RPQ_POLL_MS") {
            if let Ok(n) = v.parse::<u64>() {
                cfg.poll_interval_ms = n.max(10);
            }
        }
        if let Ok(v) = std::env::var("RPQ_MAX_RETRIES") {
            if let Ok(n) = v.parse::<u32>() {
                cfg.default_max_retries = n;
            }
        }
        if let Ok(v) = std::env::var("RPQ_RETRY_DELAY_MS") {
            if let Ok(n) = v.parse::<u64>() {
                cfg.default_retry_delay_ms = n;
            }
        }
        if let Ok(v) = std::env::var("RPQ_SHUTDOWN_TIMEOUT_MS") {
            if let Ok(n) = v.parse::<u64>() {
                cfg.shutdown_timeout_ms = n;
            }
        }
        if let Ok(v) = std::env::var("RPQ_IMMEDIATE") {
            cfg.immediate = matches!(v.to_lowercase().as_str(), "1" | "true" | "yes");
        }
        if let Ok(v) = std::env::var("RPQ_NO_PERIODIC") {
            if matches!(v.to_lowercase().as_str(), "1" | "true" | "yes") {
                cfg.enable_periodic = false;
            }
        }

        let args: Vec<String> = std::env::args().skip(1).collect();
        let mut i = 0;
        while i < args.len() {
            match args[i].as_str() {
                "--workers" | "-w" => {
                    if let Some(val) = args.get(i + 1).and_then(|s| s.parse::<usize>().ok()) {
                        cfg.workers = val.max(1);
                        i += 1;
                    }
                }
                "--poll-ms" => {
                    if let Some(val) = args.get(i + 1).and_then(|s| s.parse::<u64>().ok()) {
                        cfg.poll_interval_ms = val.max(10);
                        i += 1;
                    }
                }
                "--max-retries" => {
                    if let Some(val) = args.get(i + 1).and_then(|s| s.parse::<u32>().ok()) {
                        cfg.default_max_retries = val;
                        i += 1;
                    }
                }
                "--retry-delay-ms" => {
                    if let Some(val) = args.get(i + 1).and_then(|s| s.parse::<u64>().ok()) {
                        cfg.default_retry_delay_ms = val;
                        i += 1;
                    }
                }
                "--shutdown-timeout" | "-t" => {
                    if let Some(val) = args.get(i + 1).and_then(|s| s.parse::<u64>().ok()) {
                        cfg.shutdown_timeout_ms = val;
                        i += 1;
                    }
                }
                "--immediate" => {
                    cfg.immediate = true;
                }
                "--no-periodic" => {
                    cfg.enable_periodic = false;
                }
                _ => {}
            }
            i += 1;
        }

        cfg
    }
}

pub fn now_ms() -> i64 {
    Utc::now().timestamp_millis()
}

// ============================================================================
// [SECTION 2: MODELS] Domain types, signals, crontab, backoff & handlers
// ============================================================================

pub type TaskId = Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TaskStatus {
    Enqueued,
    Scheduled,
    Executing,
    Complete,
    Error,
    Retrying,
    Expired,
    Revoked,
    Interrupted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Signal {
    Enqueued,
    Scheduled,
    Executing,
    Complete,
    Error,
    Retrying,
    Expired,
    Revoked,
    Interrupted,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Task {
    pub id: TaskId,
    pub name: String,
    pub payload: Value,
    pub status: TaskStatus,
    pub attempts: u32,
    pub max_retries: u32,
    pub retry_delay_ms: u64,
    pub exponential_backoff: bool,
    pub eta_ms: Option<i64>,
    pub expires_at_ms: Option<i64>,
    pub timeout_ms: Option<u64>,
    pub revoked: bool,
    pub result: Option<Value>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct TaskOptions {
    pub max_retries: Option<u32>,
    pub retry_delay_ms: Option<u64>,
    pub exponential_backoff: bool,
    pub delay_ms: Option<i64>,
    pub eta_ms: Option<i64>,
    pub ttl_ms: Option<i64>,
    pub timeout_ms: Option<u64>,
}

impl Task {
    pub fn new(name: impl Into<String>, payload: Value, cfg: &Config, opts: TaskOptions) -> Self {
        let created_at = now_ms();
        let eta_ms = opts.eta_ms.or_else(|| opts.delay_ms.map(|d| created_at + d));
        let expires_at_ms = opts.ttl_ms.map(|ttl| created_at + ttl);
        let initial_status = if eta_ms.map(|eta| eta > created_at).unwrap_or(false) {
            TaskStatus::Scheduled
        } else {
            TaskStatus::Enqueued
        };

        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            payload,
            status: initial_status,
            attempts: 0,
            max_retries: opts.max_retries.unwrap_or(cfg.default_max_retries),
            retry_delay_ms: opts.retry_delay_ms.unwrap_or(cfg.default_retry_delay_ms),
            exponential_backoff: opts.exponential_backoff,
            eta_ms,
            expires_at_ms,
            timeout_ms: opts.timeout_ms,
            revoked: false,
            result: None,
            last_error: None,
        }
    }

    pub fn is_expired(&self, current_ms: i64) -> bool {
        self.expires_at_ms
            .map(|exp| current_ms >= exp)
            .unwrap_or(false)
    }

    pub fn compute_backoff_ms(&self) -> u64 {
        if !self.exponential_backoff {
            return self.retry_delay_ms;
        }
        let exp = self.attempts.saturating_sub(1).min(10);
        self.retry_delay_ms.saturating_mul(1_u64 << exp)
    }
}

#[derive(Debug, Clone)]
pub struct Crontab {
    pub every_seconds: Option<u64>,
    pub minute: Option<u32>,
    pub hour: Option<u32>,
    pub last_triggered_ms: Option<i64>,
}

impl Crontab {
    pub fn every_seconds(secs: u64) -> Self {
        Self {
            every_seconds: Some(secs.max(1)),
            minute: None,
            hour: None,
            last_triggered_ms: None,
        }
    }

    pub fn at_utc(hour: u32, minute: u32) -> Self {
        Self {
            every_seconds: None,
            minute: Some(minute % 60),
            hour: Some(hour % 24),
            last_triggered_ms: None,
        }
    }

    pub fn is_due(&mut self, current_ms: i64) -> bool {
        if let Some(secs) = self.every_seconds {
            let interval_ms = (secs as i64) * 1000;
            let due = self
                .last_triggered_ms
                .map(|last| current_ms - last >= interval_ms)
                .unwrap_or(true);
            if due {
                self.last_triggered_ms = Some(current_ms);
            }
            return due;
        }

        if let (Some(target_h), Some(target_m)) = (self.hour, self.minute) {
            let dt = Utc::now();
            let current_hm = (dt.format("%H").to_string().parse::<u32>().unwrap_or(0), dt.format("%M").to_string().parse::<u32>().unwrap_or(0));
            let bucket = current_ms / 60_000;
            let last_bucket = self.last_triggered_ms.map(|t| t / 60_000);
            if current_hm == (target_h, target_m) && last_bucket != Some(bucket) {
                self.last_triggered_ms = Some(current_ms);
                return true;
            }
        }

        false
    }
}

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;
pub type TaskHandler = Arc<dyn Fn(Value) -> BoxFuture<'static, Result<Value, String>> + Send + Sync>;
pub type SignalCallback = Arc<dyn Fn(Signal, &Task) + Send + Sync>;

#[derive(Clone, Default)]
pub struct SignalBus {
    callbacks: Vec<SignalCallback>,
}

impl SignalBus {
    pub fn on(&mut self, cb: SignalCallback) {
        self.callbacks.push(cb);
    }

    pub fn emit(&self, signal: Signal, task: &Task) {
        for cb in &self.callbacks {
            let task_ref = task;
            let _ = panic::catch_unwind(AssertUnwindSafe(|| {
                cb(signal, task_ref);
            }));
        }
    }
}

#[derive(Clone, Default)]
pub struct HandlerRegistry {
    handlers: HashMap<String, TaskHandler>,
}

impl HandlerRegistry {
    pub fn register<F, Fut>(&mut self, name: impl Into<String>, f: F)
    where
        F: Fn(Value) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<Value, String>> + Send + 'static,
    {
        self.handlers.insert(
            name.into(),
            Arc::new(move |payload| Box::pin(f(payload))),
        );
    }

    pub fn get(&self, name: &str) -> Option<TaskHandler> {
        self.handlers.get(name).cloned()
    }
}

// ============================================================================
// [SECTION 3: STORE] Thread-safe task store & state transitions
// ============================================================================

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
    inner: Arc<Mutex<StoreState>>,
    notify: Arc<Notify>,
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
                guard.emit_signal(Signal::Scheduled, &task);
                guard.tasks.insert(id, task);
            } else {
                task.status = TaskStatus::Enqueued;
                guard.ready_queue.push_back(id);
                guard.emit_signal(Signal::Enqueued, &task);
                guard.tasks.insert(id, task);
                self.notify.notify_one();
            }
        }
        id
    }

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

    pub async fn revoke(&self, task_id: TaskId) -> bool {
        let mut guard = self.inner.lock().await;
        if let Some(task) = guard.tasks.get_mut(&task_id) {
            task.revoked = true;
            if matches!(task.status, TaskStatus::Enqueued | TaskStatus::Scheduled | TaskStatus::Retrying) {
                task.status = TaskStatus::Revoked;
                let snapshot = task.clone();
                guard.emit_signal(Signal::Revoked, &snapshot);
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

            task.status = TaskStatus::Executing;
            task.attempts += 1;
            let snap = task.clone();
            guard.emit_signal(Signal::Executing, &snap);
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
            guard.emit_signal(Signal::Complete, &snap);
        }
    }

    pub async fn record_failure_or_retry(&self, task_id: TaskId, error_msg: String) {
        let current_ms = now_ms();
        let mut should_notify = false;
        let mut guard = self.inner.lock().await;

        if let Some(task) = guard.tasks.get_mut(&task_id) {
            task.last_error = Some(error_msg);

            if task.revoked {
                task.status = TaskStatus::Revoked;
                let snap = task.clone();
                guard.emit_signal(Signal::Revoked, &snap);
                return;
            }

            if task.is_expired(current_ms) {
                task.status = TaskStatus::Expired;
                let snap = task.clone();
                guard.emit_signal(Signal::Expired, &snap);
                return;
            }

            if task.attempts <= task.max_retries {
                let delay = task.compute_backoff_ms() as i64;
                task.status = TaskStatus::Retrying;
                let retry_snap = task.clone();
                guard.emit_signal(Signal::Retrying, &retry_snap);

                if delay > 0 {
                    task.eta_ms = Some(current_ms + delay);
                    task.status = TaskStatus::Scheduled;
                    guard.scheduled_ids.push(task_id);
                    let sched_snap = task.clone();
                    guard.emit_signal(Signal::Scheduled, &sched_snap);
                } else {
                    task.status = TaskStatus::Enqueued;
                    guard.ready_queue.push_back(task_id);
                    let enq_snap = task.clone();
                    guard.emit_signal(Signal::Enqueued, &enq_snap);
                    should_notify = true;
                }
            } else {
                task.status = TaskStatus::Error;
                let err_snap = task.clone();
                guard.emit_signal(Signal::Error, &err_snap);
            }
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
            guard.emit_signal(Signal::Interrupted, &snap);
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

// ============================================================================
// [SECTION 4: SCHEDULER] Delayed ETA promoter & periodic crontab loop
// ============================================================================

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
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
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

// ============================================================================
// [SECTION 5: WORKER] Worker pool, timeouts, retries & graceful shutdown
// ============================================================================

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
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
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
                    tokio::select! {
                        _ = rx_c.changed() => {
                            if *rx_c.borrow() {
                                break;
                            }
                        }
                        _ = store_c.notify_handle().notified() => {}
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
            let mut map = in_flight.lock().await;
            for (tid, jh) in map.drain() {
                jh.abort();
                store.mark_interrupted(tid, "shutdown timeout exceeded").await;
            }
            break;
        }
        sleep(Duration::from_millis(25)).await;
    }
}

// ============================================================================
// [SECTION 6: MAIN] Sample handlers, demo harness & entrypoint
// ============================================================================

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
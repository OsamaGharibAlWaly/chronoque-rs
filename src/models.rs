use std::collections::HashMap;
use std::future::Future;
use std::panic::{self, AssertUnwindSafe};
use std::pin::Pin;
use std::sync::Arc;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::config::{now_ms, Config};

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
    Canceled,
    Locked,
    RateLimited,
    Timeout,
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

    #[allow(dead_code)] // public API, not exercised by the demo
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

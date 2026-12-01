use chrono::Utc;
use serde::{Deserialize, Serialize};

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

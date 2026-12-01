# MAP.md — Line-Range Offset Map for `monolith/queue_monolith.rs`

Update these line offsets whenever `monolith/queue_monolith.rs` changes. Pass only the relevant range(s) during each extraction turn to minimize context reads.

Verified against the 974-line monolith (section headers at lines 2, 136, 342, 616, 719, 838):

- **Lines 1–133:** Imports, `Config` struct, defaults, env/CLI parsing (`--workers`, `--poll-ms`, `--max-retries`, `--retry-delay-ms`, `--shutdown-timeout`, `--immediate`, `--no-periodic`), and `now_ms()` helper (`config`).
- **Lines 135–340:** `TaskId`, `TaskStatus`, `Signal`, `TaskError`, `Task` struct, `Crontab` matcher, expiration/revocation checks, retry backoff calculation, signal bus, and handler registry (`models`).
- **Lines 342–614:** Thread-safe `TaskStore` (`Arc<Mutex<...>>` / `RwLock`): enqueue, schedule ETA, claim due/ready tasks, complete/retry/dead-letter transitions, result storage, and `SignalHook` emitter (`store`).
- **Lines 616–717:** Scheduler loop: promotes due delayed tasks from schedule to ready queue and enqueues matching periodic (`crontab`) tasks (`scheduler`).
- **Lines 719–836:** Async worker pool, task timeout/handler runner, retry/backoff scheduling, signal emission, and graceful/forced shutdown (`worker`).
- **Lines 838–974:** Demo/CLI harness, sample handlers (including flaky retry job), periodic job setup, `immediate` mode support, watch-channel shutdown, and `main()` (`main`).

Note: the monolith has no standalone telemetry logger helper; telemetry is recorded in `benches/phase_telemetry.json` during refactoring, per `SKILL.md`.

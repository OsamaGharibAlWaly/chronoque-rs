# chronoque-rs

**A Huey-inspired task queue, rewritten in Rust — modular, panic-safe, and measured.**

`chronoque-rs` (formerly `rustpulse-queue`) is a Rust implementation of a Python-Huey-style in-memory task queue. It preserves the full feature set — delayed ETA scheduling, retries with exponential backoff, expiration/revocation, periodic crontab jobs, and graceful/forced shutdown — while replacing a single 974-line interleaved monolith with six clean modules and a panic-isolated signal bus.

## Why it exists

The original system was one 974-line file with enqueue, scheduling, worker execution, retry/expiration logic, and the demo all tangled together. Locks were held across `.await` in the forced-shutdown path, and callback panics could kill the worker loop. This rewrite separates concerns, fixes the lock discipline, and ships measured proof that Rust is the right runtime for this workload.

## Highlights

- **Modular architecture**: `config`, `models`, `store`, `scheduler`, `worker`, `main` — each extracted in its own pass with `cargo check`/`cargo test` green after every step.
- **No lock held across `.await`**: store, scheduler, and worker scope their `tokio::sync::Mutex` guards to synchronous blocks; forced shutdown drains in-flight tasks into a `Vec` before aborting.
- **Panic-isolated signal bus**: every state transition emits a `Signal` (`Enqueued`, `Scheduled`, `Executing`, `Complete`, `Error`, `Retrying`, `Expired`, `Revoked`, `Interrupted`, plus `Canceled`/`Locked`/`RateLimited`/`Timeout`); callbacks are wrapped in `panic::catch_unwind`.
- **Retry/backoff, expiration, revocation** preserved exactly, including exponential backoff and ETA promotion.
- **Graceful + forced shutdown** via watch channel, configurable grace timeout, then abort + `Interrupted` transition.
- **Measured, not marketed**: a fair in-memory benchmark against Huey 3.5.4 with self-reported CPU/RSS, plus a full proof pack.

## Measured results

Same workload on both engines: 2,000 tasks, 1 worker, 50 tasks delayed by 100 ms, no-op handler, 5 runs, medians reported. Full data in `benchmark_results.json`.

| Metric | Python / Huey | Rust / chronoque-rs | Improvement |
|---|---:|---:|---:|
| Throughput | 1,955 tasks/s | 9,014 tasks/s | **4.61×** |
| Avg latency | 59.07 ms | 2.49 ms | **23.7× lower** |
| p95 latency | 104.72 ms | 5.72 ms | **18.3× lower** |
| p99 latency | 107.62 ms | 6.05 ms | **17.8× lower** |
| Schedule error (ETA) | 650.09 ms | 7.13 ms | **91× more accurate** |
| Cold start (first task) | 55.63 ms | 0.53 ms | **104× faster** |
| Avg RAM / RSS | 26.26 MB | 5.89 MB | **4.46× less** |
| Peak RAM / RSS | 26.36 MB | 6.83 MB | **3.86× less** |
| CPU time per task | 156.25 µs | 70.31 µs | **2.22× less** |
| Deployment size | 14.84 MB (venv) | 0.74 MB (binary) | **20× smaller** |
| Crash / exception rate | 0 / 2,000 | 0 / 2,000 | none on either side |

CPU utilization reads higher in Rust (59.12% vs 18.07%) only because the run finishes 4.61× sooner — CPU *time per task* is 2.22× lower, which is the cost-relevant figure.

## Architecture (Before / After)

![Architecture before and after](docs/architecture_monolith_to_modular.svg)

**Before**: one 974-line file, six interleaved sections, hazards called out in red.
**After**: six modules with explicit contracts, a panic-isolated signal bus, the task state machine, and lock discipline noted in green.

## Latency & throughput

![Latency and throughput](docs/latency_throughput_comparison.svg)

## Token burn across the migration

![Token burn by phase](docs/token_burn_by_phase.svg)

186,000 estimated tokens across 7 phases (config 56.5k, store 27k, worker 20k, benchmark 26k, …). Most of the effort went into extraction discipline, not code volume.

## Project layout

```
src/
  config.rs      # Config, env/CLI parsing, now_ms()
  models.rs      # Task, TaskStatus, Signal (13), Crontab, SignalBus, HandlerRegistry
  store.rs       # TaskStore: enqueue/schedule/revoke/claim/success/retry/interrupt/stats
  scheduler.rs   # ETA promotion, crontab, watch-channel shutdown
  worker.rs      # pool, timeouts, retry handoff, graceful/forced shutdown
  main.rs        # demo handlers, periodic job, entrypoint
monolith/        # original 974-line source (kept for reference)
benches/         # Rust + Huey benchmark harnesses, controller, visuals generator
docs/            # journey, report, SVGs
```

## Build & run

```bash
# requires Rust (GNU toolchain) + tokio
cargo check
cargo test
cargo run -- --immediate          # single task, prints result
cargo run                         # full demo with periodic heartbeat
```

Environment: `RPQ_WORKERS`, `RPQ_POLL_MS`, `RPQ_MAX_RETRIES`, `RPQ_RETRY_DELAY_MS`, `RPQ_TIMEOUT_MS`, plus `--immediate` / `--no-periodic` flags.

## Benchmark

```bash
# release build
cargo build --release --bin rustpulse-bench
# run both engines (5 runs, medians)
BENCH_N=2000 BENCH_DELAYED_N=50 BENCH_DELAY_MS=100 BENCH_REPEATS=5 \
  python benches/run_benchmarks.py
# regenerate visuals
python benches/generate_visuals.py
```

Raw measured data: `benchmark_results.json`. Phase telemetry: `benches/phase_telemetry.json`.

## Further reading

- `docs/migration_achievement_report.md` — full Migration Achievement Report (executive summary, metrics table, engineering wins, resume bullets, chart blueprint).
- `docs/journey.md` — phase-by-phase extraction log and plain-language summary.
- `MAP.md` — monolith section offsets (verified against the real 974-line file).

## License

MIT. Contributions welcome.

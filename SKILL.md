# SKILL: Huey-to-Rust Backend Prototyping & Modular Refactoring

## Purpose
Guide the rewrite of a Huey-inspired Python task queue and delayed/periodic worker engine into idiomatic Rust (`rustpulse-queue`) across two stages:
1. Single-file monolith generation (`monolith/queue_monolith.rs`) grounded in `KNOWLEDGE.md`.
2. Line-mapped modular refactoring (`MAP.md`) into `src/*.rs` with per-phase benchmark and token logging (`benches/phase_telemetry.json`).

## Rules
1. **Ground in `KNOWLEDGE.md`:** Preserve core Huey semantics: task states/signals (`Enqueued`, `Scheduled`, `Executing`, `Complete`, `Error`, `Retrying`, `Expired`, `Revoked`, `Interrupted`), delayed/ETA runs, retry backoff, expiration checks, and graceful vs. immediate shutdown.
2. **Use `MAP.md` for Slice Reads:** When refactoring `monolith/queue_monolith.rs`, read only the line ranges listed in `MAP.md` for the target module instead of loading the entire file on every step.
3. **Extract One Module at a Time:** Move one cohesive module per turn (`config.rs`, `models.rs`, `store.rs`, `scheduler.rs`, `worker.rs`, `main.rs`) and keep public interfaces explicit.
4. **Rust Concurrency & Safety Rules:**
   - Model job states and errors with `enum`s and `Result<T, E>` (no stringly-typed statuses).
   - Never hold a `Mutex` or `RwLock` guard across an `.await` point.
   - Keep tasks/handlers idempotent-ready and handle hook/handler errors without crashing worker or scheduler loops.
5. **Verify Every Step:** Run `cargo check` (and `cargo test` when tests are added) after each module extraction before moving to the next slice.
6. **Log Phase Telemetry:** After each phase, append a record to `benches/phase_telemetry.json` capturing `phase_id`, `tool`, `input_tokens`, `output_tokens`, `total_tokens`, `tool_calls`, `elapsed_seconds`, `compile_errors_fixed`, and key engineering notes.
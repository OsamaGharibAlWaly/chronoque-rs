# KNOWLEDGE.md — Original System Recon (Huey Reference Architecture)

## 1. System Purpose & Scope
- **Problem Solved:** Executes background and scheduled tasks outside a web request/response cycle with minimal dependencies and low operational overhead compared to heavy distributed task brokers.
- **Core Runtime Components:**
  - Producer / `Huey` client API (`huey/api.py`, `huey/contrib/djhuey` / app modules): serializes task invocations, schedules delayed/periodic runs, and reads results.
  - Consumer runtime (`huey/consumer.py`, `huey/bin/huey_consumer.py`): orchestrates worker execution loops and a scheduler loop for delayed/periodic tasks.
  - Storage layer (`huey/storage.py`): abstracts queue operations, schedule storage, result/key-value storage, and backend drivers (Redis, SQLite, PostgreSQL, filesystem, in-memory).
- **Core vs. Optional/Legacy Features:**
  - *Core:* `@huey.task()`, `@huey.periodic_task(crontab(...))`, delayed scheduling (`eta` / `delay`), automatic retries with `retry_delay`, result retrieval, and consumer worker execution.
  - *Optional / Extensions:* Task priority, expiration, timeouts, locking, rate limiting, pipelines/chains, groups/chords, signals (`huey/signals.py`), immediate mode (`huey.immediate = True`), and framework integrations (Django, Flask-Peewee, AsyncIO).

## 2. Entrypoints & Lifecycle
- **Execution Entrypoints:**
  - Application processes import a `Huey` instance and invoke task functions or `.schedule(...)` to enqueue serialized messages.
  - Consumer CLI (`huey_consumer` / `huey/bin/huey_consumer.py`) loads the target dotted path (e.g., `my_app.huey`), initializes the `Consumer`, and starts worker and scheduler loops.
- **Startup & Background Loops:**
  - Startup hooks run before worker/scheduler loops begin processing.
  - The consumer runs a scheduler loop (checking due scheduled/delayed items and `crontab` periodic tasks) alongside one or more worker executors using `thread` (default), `process`, or `greenlet` (`gevent`) modes.
- **Shutdown & Restart:**
  - Graceful shutdown waits for in-flight tasks up to `--shutdown-timeout` (`-t`), while immediate/forced shutdown interrupts active workers.
  - Configurable shutdown signals (`-g`, defaulting to `INT` graceful and `TERM` immediate) and `SIGHUP` clean consumer restart allow draining in-flight work before exit or reload.

## 3. Data Models & State Machines
- **Primary Entities:**
  - **Task / Message:** Serialized callable reference, positional/keyword arguments, `task_id`, `retries` remaining, `retry_delay`, `eta` / execution timestamp, expiration timestamp, and optional priority/lock/rate-limit metadata.
  - **Result / Error Record:** Stored output value or exception metadata keyed by `task_id` in the result store.
  - **Periodic Schedule (`crontab`):** Cron-like time matcher evaluated by the scheduler to enqueue recurring tasks.
- **Lifecycle States & Signal Transitions:**
  - Enqueued (`SIGNAL_ENQUEUED`) -> picked up by worker -> either scheduled for future execution (`SIGNAL_SCHEDULED`) or executed (`SIGNAL_EXECUTING`).
  - Execution outcomes transition to completed (`SIGNAL_COMPLETE`), failed (`SIGNAL_ERROR`) with optional retry (`SIGNAL_RETRYING`), canceled (`SIGNAL_CANCELED`), revoked (`SIGNAL_REVOKED`), expired (`SIGNAL_EXPIRED`), locked (`SIGNAL_LOCKED`), rate-limited (`SIGNAL_RATE_LIMITED`), timed out (`SIGNAL_TIMEOUT`), or interrupted (`SIGNAL_INTERRUPTED`).
- **Invariants:** Expired or revoked tasks must not execute; retries only occur while retry attempts remain or `RetryTask` is raised; tasks may execute more than once and should be treated as idempotent.

## 4. Storage, Persistence & Concurrency
- **Storage Backends:** Pluggable subclasses of `BaseStorage` in `huey/storage.py` supporting Redis (via `redis-py`), SQLite (via `sqlite3`), PostgreSQL (via `psycopg`), filesystem, or in-memory backends.
- **Concurrency & Locking:**
  - Multi-process workers avoid Python's GIL for CPU-bound work at the cost of separate memory spaces; threaded and greenlet workers share process memory and rely on I/O yields or GIL context switching.
  - SQLite storage does not allow sharing connections freely across threads, and in-memory SQLite databases are scoped to the connection that opened them.
  - Greenlet (`gevent`) consumers require sufficient connection pool sizing so concurrent tasks do not contend on a single connection.
- **Schema & Queue Structures:** Storage backends map queue items, scheduled/delayed items, result/KV entries, and optional task locks/rate-limit keys using native backend primitives/SQL rather than an ORM layer.

## 5. External Interfaces & Contracts
- **Primary Interfaces:** Python decorator/function API (`@huey.task`, `@huey.periodic_task`, `.schedule(...)`, result handle `__call__` / `huey.result(...)`) and the `huey_consumer` CLI (`huey/bin/huey_consumer.py`).
- **Serialization Contract:** Task payloads, arguments, results, and exceptions are serialized/deserialized through Huey's serializer layer (`huey/serializer.py` / `Serializer` classes, including signed serializer options) before being written to storage.
- **Network / HTTP:** Huey itself is an in-process library + consumer CLI rather than a standalone HTTP server; HTTP health or result endpoints are added by the host web app (e.g., Flask/FastAPI/Django).

## 6. Scheduling, Retries & Failure Handling
- **Delayed & Periodic Tasks:** Tasks with a future `eta` or `delay` are placed into the schedule until due, at which point the scheduler enqueues them for workers. Periodic tasks (`@huey.periodic_task(crontab(...))`) are evaluated by the scheduler loop and enqueued on matching intervals.
- **Retries & Backoff:** On failure (`SIGNAL_ERROR`), if retries remain, `SIGNAL_RETRYING` fires; tasks with `retry_delay` are scheduled for later (`SIGNAL_SCHEDULED`), while immediate retries are re-enqueued (`SIGNAL_ENQUEUED`). Backoff (such as exponential backoff) can be configured via task retry delay policies.
- **Timeouts, Expiration & Shutdown Loss:** Tasks support expiration windows and execution timeouts; forced shutdown while a task is running emits `SIGNAL_INTERRUPTED`, and in-flight tasks are not automatically re-enqueued unless handled explicitly.

## 7. Configuration & Secrets
- **CLI & Runtime Options (`huey_consumer`):** Key flags include worker type (`-k` / `--worker-type`: `thread`, `process`, `greenlet`), worker count (`-w` / `--workers`), verbose logging (`--verbose`), disabling periodic tasks (`--no-periodic`), graceful shutdown timeout (`-t` / `--shutdown-timeout`), graceful signal (`-g` / `--graceful-signal`), and max tasks per worker before restart (requires worker health check).
- **Storage & App Config:** Connection parameters (such as Redis host/connection pool or SQLite/Postgres paths) and serializer signing keys/secrets are configured on the `Huey` storage instance or environment variables.
- **Startup Requirements:** A valid `Huey` instance import path and reachable/valid storage backend are required to consume tasks.

## 8. Observability & Testing
- **Logging & Signals:** Uses Python's `logging` module alongside `huey/signals.py` (`SIGNAL_ENQUEUED`, `SIGNAL_EXECUTING`, `SIGNAL_COMPLETE`, `SIGNAL_ERROR`, `SIGNAL_RETRYING`, `SIGNAL_INTERRUPTED`, etc.) to attach custom metrics, error reporters, or audit hooks.
- **Testing & Parity Verification:** Setting `huey.immediate = True` executes tasks synchronously in-process without running a separate consumer daemon, simplifying unit tests and signal assertions. Standard Python test runners (e.g., `unittest` / `pytest`) can run Huey's test suite and parity benchmarks against the Rust implementation.

## 9. Hidden Traps & Gotchas
- **At-Least-Once / Duplicate Execution:** Retries, worker restarts, or race conditions mean tasks can execute more than once—non-idempotent side effects (like unguarded counters or duplicate charges) will break under retries.
- **Forced Shutdown Drops In-Flight Tasks:** Killing the consumer without allowing graceful completion can lose currently running tasks unless `SIGNAL_INTERRUPTED` re-enqueues them.
- **SQLite & Connection Pool Constraints:** Thread-local/connection rules in SQLite and connection pool exhaustion under high concurrency (such as `greenlet` workers) can cause subtle runtime errors if not mirrored carefully in Rust.
- **Signal Ordering & Hook Exceptions:** Signal handlers run in consumer workers and can fire in both immediate mode and consumer mode; unhandled errors inside hooks/handlers must not crash worker loops.
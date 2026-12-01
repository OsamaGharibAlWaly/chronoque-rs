# Prompt for Google Gemini — Mind-Map Primer: Python → Rust Migration (Memory & Performance)

Paste the block below into Gemini (text mode, not image generation). The goal is to get a **keyword-based mental model** of the system before you dive into AI-generated code, so you know what to ask for and what to verify.

---

## PROMPT (copy from here)

You are a senior systems educator. I am migrating a Python task queue (Huey) to Rust (chronoque-rs). I do not know Rust or systems architecture deeply yet. I want a **keyword mind-map** I can study before I let any AI generate code for me, so I understand the concepts first and can judge the AI's output.

Give me the answer in **5 sections**, each as a short bulleted keyword list (max 8 bullets per section, each bullet one sentence max). No code. No long paragraphs. Use simple language a junior developer understands. Bold the keyword, then a plain-English gloss.

### Section 1 — "What the system does" (the job, not the code)

- **Task queue**: a holding area where work items (tasks) wait until a worker is free.
- **Producer / consumer**: someone puts tasks in; a worker takes them out and runs them.
- **Delayed task (ETA)**: a task that must not run before a certain time.
- **Retry with backoff**: if a task fails, try again later, waiting longer each time.
- **Expiration / revocation**: a task that is too old or cancelled must never run.
- **Periodic job (crontab)**: a task that repeats on a schedule (e.g. every 1 second).
- **Graceful shutdown**: stop accepting new work, finish in-flight work, then exit.
- **Forced shutdown**: if in-flight work takes too long, abort it and mark it interrupted.

### Section 2 — "Memory keywords" (what uses RAM and why)

- **RSS (Resident Set Size)**: the actual RAM the process holds right now; the number we measured (5.89 MB Rust vs 26.26 MB Python).
- **Heap**: memory for data created at runtime (tasks, strings, maps); grows as work arrives.
- **Stack**: small, fast memory for function calls; one per thread; default ~1–8 MB reserved on Windows.
- **Allocator**: the library that hands out heap memory; Rust uses the system allocator by default, Python has its own (pymalloc).
- **GC (garbage collector)**: Python frees memory automatically but pauses the program; Rust frees memory the moment the owner goes out of scope (no GC, no pauses).
- **Ownership / borrow checker**: Rust's compile-time rule that every value has exactly one owner; prevents use-after-free and data races without a GC.
- **Arc (atomic reference count)**: a shared pointer that lets multiple threads read the same data safely; used for the store and handlers.
- **Mutex (mutual exclusion)**: a lock so only one thread touches shared data at a time; must be dropped before `.await` or you stall everyone.
- **Clone vs move**: copying data (clone) costs memory/time; moving transfers ownership for free. We cloned tasks in the retry path to satisfy the borrow checker.
- **Working set / page cache**: OS-level memory accounting; why `psutil` lied about child processes on Windows (it reported ~4.8 MB regardless of real usage).

### Section 3 — "Performance keywords" (why Rust is faster here)

- **GIL (Global Interpreter Lock)**: Python's lock that lets only one thread run Python code at a time; kills true parallelism.
- **Throughput (tasks/s)**: how many tasks finish per second (9,014 Rust vs 1,955 Python).
- **Latency (avg / p95 / p99)**: how long one task takes; p99 is the worst 1%, where queues hurt users most (6.05 ms vs 107.62 ms).
- **Tail latency**: the slowest requests; usually caused by GC pauses or coarse scheduler polling.
- **Scheduler cadence**: how often the scheduler wakes to promote delayed tasks; Huey polls in 1 s-class steps, ours every 10 ms → 91× less ETA error.
- **Cold start**: time from process launch to first completed task (0.53 ms vs 55.63 ms); matters for serverless/short-lived jobs.
- **Zero-copy / move semantics**: passing data without copying; Rust moves by default, Python copies references plus refcounts.
- **Async runtime (tokio)**: Rust's executor that runs many tasks on few threads via cooperative scheduling; no OS thread per task.
- **Context switch**: cost of jumping between threads; tokio avoids most by staying on a small thread pool.
- **CPU time per task**: actual compute spent (70 µs vs 156 µs); the honest cost metric, unlike CPU % which shrinks when the run is shorter.
- **Lock contention**: when many threads fight for the same Mutex; our `records` Mutex in the benchmark caused a 2× slowdown until we removed it from the hot path.

### Section 4 — "Migration keywords" (how to move from Python to Rust safely)

- **Monolith → modules**: split one file by concern (config, models, store, scheduler, worker, main) so each has one owner.
- **Parity first**: keep the same states, signals, retry rules, and shutdown behaviour before optimizing.
- **Borrow checker as design pressure**: if code won't compile, the ownership is unclear; fix the design, don't fight the compiler.
- **Lock discipline**: never hold a Mutex/RwLock across `.await`; scope guards to synchronous blocks, drain-then-act.
- **Panic isolation**: wrap foreign/callback code in `catch_unwind` so one bad plugin can't kill the loop.
- **Watch channel shutdown**: a broadcast flag workers observe; graceful wait, then forced abort + `Interrupted`.
- **Self-reported metrics**: measure CPU/RSS inside the process when OS tooling is unreliable (we did this on Windows).
- **Fair benchmark**: same workload, same handler, same storage semantics (results on/off), 5 runs, medians — never compare a stripped Rust binary to a full Python venv unfairly.
- **Dead code allowance**: use `#[allow(dead_code)]` narrowly on public API, not crate-wide, once wiring is complete.

### Section 5 — "Questions to ask the AI before it writes code"

Give me 10 short questions I should ask any AI code generator before accepting its output, each tied to a keyword above. Examples: "Does this hold any lock across an await?", "Where is the panic boundary?", "Is this memory self-reported or OS-reported?", "Does the benchmark use the same handler and storage semantics on both sides?"

### Final instruction to Gemini

End with a **one-paragraph "30-second pitch"** of the whole system a non-engineer could understand, and a **"first 3 things to verify in the code"** checklist (file + function + what to look for). Keep the entire answer under 700 words.

---

## How to use this

1. Paste the block above into Gemini (text mode).
2. Read the answer once, slowly. Highlight any keyword you don't recognize and ask Gemini to expand just that one.
3. Only after you can explain Sections 1–4 in your own words, open `src/` and read `store.rs` and `worker.rs` first (they hold the safety-critical logic).
4. Then ask the AI to generate code — and verify each "first 3 things to check" against the generated output before accepting it.
5. Keep `docs/migration_achievement_report.md` open as the ground-truth numbers; reject any AI claim that contradicts them.

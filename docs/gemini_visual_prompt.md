# Prompt for Google Gemini — Architecture Visuals: Python Huey → chronoque-rs

Paste the block below into Gemini (with image generation enabled) to produce an easy-to-read architecture illustration pack. Each requested image is independent; generate them one at a time so labels stay legible.

---

## PROMPT (copy from here)

You are a senior systems architect and technical illustrator. I am migrating a Python task queue (Huey) to a Rust task queue (chronoque-rs). I do not know architecture deeply, so the visuals must be **plain, intuitive, and self-explanatory**, with big labels, simple shapes, and a short caption under each. Use a clean dark theme (navy background, white text, green for "good/Rust", orange for "problem/Python"), monospace for code-ish labels, and flat vector style (no 3D, no photorealism).

Generate **5 images**, one per request, in this order. Each image must be 1600×1000 px, landscape, with a title at top and a 2-line caption at bottom.

### Image 1 — "Before: one big Python file" (the problem)

Title: "BEFORE — Huey-style monolith: one 974-line file"

Draw a single large rounded rectangle labeled `queue_monolith.rs — 974 lines`. Inside it, draw **6 stacked horizontal bands** (like a layer cake), each a different muted color, labeled with the section name AND its line range:

1. `config` (lines 1–133) — env/CLI parsing
2. `models` (lines 135–340) — Task, TaskStatus, Signal
3. `store` (lines 342–614) — all state transitions
4. `scheduler` (lines 616–717) — delayed ETA, crontab
5. `worker` (lines 719–836) — pool, retries, shutdown
6. `main` (lines 838–974) — demo + wiring

Around the rectangle, draw **4 red warning badges** with icons (⚠) and short text:
- "Lock held across `.await` in forced shutdown"
- "Borrow-check defects in retry path"
- "A panicking callback can crash the worker"
- "No module boundaries — one file owns everything"

Caption: "Everything lives in one file. Enqueue, scheduling, execution, retry, expiry and shutdown are interleaved, so a bug in one path can break another."

### Image 2 — "After: six clean modules" (the solution)

Title: "AFTER — chronoque-rs: six modules, explicit contracts"

Draw **6 rounded boxes arranged vertically** (top to bottom), each a different green/blue shade, with a downward arrow between them:

1. `config.rs` — `Config`, `RPQ_*` env, CLI flags, `now_ms()`
2. `models.rs` — `Task`, 9 `TaskStatus`, 13 `Signal`, `Crontab`, `SignalBus`, `HandlerRegistry`
3. `store.rs` — `TaskStore`: enqueue / schedule / revoke / claim / success / retry / interrupt / stats
4. `scheduler.rs` — ETA promotion, crontab periodic jobs, watch-channel shutdown
5. `worker.rs` — pool, timeouts, retry handoff, graceful/forced shutdown
6. `main.rs` — sample handlers, periodic heartbeat, entrypoint

To the **right** of the stack, draw a side box labeled `SignalBus` with text "emit() wraps every callback in `catch_unwind`" and small arrows pointing from `store`, `scheduler`, `worker` into it.

Below the stack, draw a **task state machine** as a flow of small pills:
`Enqueued → Scheduled → Executing → Complete`
and a second row:
`Error → Retrying → Expired → Revoked → Interrupted`

At the very bottom, draw **4 green check badges**:
- "No guard held across `.await`"
- "Forced shutdown drains, then aborts"
- "Panic-isolated callbacks"
- "Watch channel + timeout → Interrupted"

Caption: "Each module has one job and a typed interface. Locks are scoped to synchronous blocks; signals fire on every transition."

### Image 3 — "Task lifecycle" (how one task moves)

Title: "One task's journey through the queue"

Draw a **horizontal timeline** from left to right with 7 stations (circles), each with a label and a tiny icon:

1. `enqueue()` — task created, status `Enqueued`
2. (if delayed) `schedule_at()` — status `Scheduled`, waits for ETA
3. `scheduler tick` — promoted to ready queue when `now >= eta`
4. `claim_next_task()` — status `Executing`, attempts += 1
5a. success → `record_success()` — status `Complete`, result stored
5b. failure → `record_failure_or_retry()` — status `Retrying`, then either re-enqueued or `Scheduled` with backoff
6. expiry/revocation → `Expired` / `Revoked`
7. shutdown timeout → `Interrupted`

Show a small **retry loop** arrow from `Executing` back to `Scheduled` labeled "backoff: delay × 2^attempt".

Show a small **signal spark** (⚡) above each station labeled "emit(Signal, task)".

Caption: "Every transition emits a Signal. Retries use exponential backoff; expired/revoked tasks never execute; forced shutdown marks in-flight tasks Interrupted."

### Image 4 — "Lock discipline" (the safety fix, before vs after)

Title: "Lock safety: the hazard we fixed"

Two side-by-side panels:

LEFT panel (red, "BEFORE"):
- Draw a box labeled `in_flight: Mutex<HashMap<TaskId, JoinHandle>>`
- An arrow going DOWN through a horizontal red bar labeled `.await mark_interrupted()` with text "guard held across await"
- Below: a red X and text "Potential deadlock / hang on shutdown"

RIGHT panel (green, "AFTER"):
- Same box `in_flight: Mutex<HashMap<TaskId, JoinHandle>>`
- Step 1: arrow into box labeled "drain() → Vec"
- Step 2: box disappears (guard dropped) with text "guard dropped here"
- Step 3: arrows to `jh.abort()` and `store.mark_interrupted(tid).await` with text "await only after drop"
- Below: green check and text "No guard across .await"

Caption: "Drain the map into a vector, drop the guard, THEN await. This is the single most important safety fix in the migration."

### Image 5 — "Numbers at a glance" (the proof)

Title: "chronoque-rs vs Python Huey — measured"

Draw a **grouped bar chart** with 4 groups, each with two bars (orange = Python/Huey, green = Rust):

Group 1 — Throughput (tasks/s): Python 1,955 / Rust 9,014 → label "4.61×"
Group 2 — Avg latency (ms): Python 59.07 / Rust 2.49 → label "23.7× lower"
Group 3 — RSS memory (MB): Python 26.26 / Rust 5.89 → label "4.46× less"
Group 4 — Cold start (ms): Python 55.63 / Rust 0.53 → label "104× faster"

Below the chart, a small table with 3 more rows:
- p99 latency: 107.62 ms → 6.05 ms (17.8×)
- Schedule error: 650.09 ms → 7.13 ms (91×)
- Deploy size: 14.84 MB → 0.74 MB (20×)

Caption: "Same workload (2,000 tasks, 1 worker, 50 delayed by 100 ms), 5 runs, medians. Both completed 2,000/2,000 tasks with zero exceptions."

### Style rules for all 5 images
- Dark theme: background #0b1020, text #e6edf3, muted #9aa7bd.
- Python/problem color: #f08a5d (orange). Rust/solution color: #4ade80 (green). Accent: #60a5fa (blue).
- Rounded corners (radius 10–14), flat (no shadows, no gradients except subtle bar fills).
- Font: "Segoe UI" or "Inter" for labels, "Consolas"/"JetBrains Mono" for code tokens.
- Every arrow must have an arrowhead. Every box must have a border.
- Keep text large enough to read at thumbnail size (minimum 14 px for captions, 18 px for labels).
- No watermarks, no logos except a small "chronoque-rs" wordmark bottom-right.

---

## How to use this prompt

1. Open Gemini → image generation (Imagen 3 / Gemini 2.0 Flash).
2. Paste the whole "PROMPT" block above.
3. Ask for **one image at a time** ("Generate Image 1 now") so labels stay crisp.
4. If a label is misspelled or truncated, reply "regenerate Image N with these corrections: …" and list the exact text.
5. Save results as `docs/gemini_arch_1.png` … `docs/gemini_arch_5.png`.
6. (Optional) Convert to SVG later with a vectorizer, or keep as PNG for the README/social posts.

## Notes for the human (you)

- These visuals are **conceptual illustrations**, not measurements. All measured numbers come from `benchmark_results.json` — do not let Gemini change them.
- If Gemini invents extra numbers, reject and regenerate with "use ONLY these numbers: …".
- The "Before" Python side describes the *monolith's hazards*, not Huey itself; Huey is a mature library. Keep that distinction when captioning publicly.

# Social media posts — chronoque-rs launch

## Images to include (in this order)

1. `docs/architecture_before_after.svg` — the headline "what changed" picture. Export to PNG at 1600×1120.
2. `docs/latency_throughput.svg` — the "wow" numbers (4.61× throughput, 23.7× lower latency). Export to PNG at 1500×850.
3. `docs/token_burn.svg` — proves disciplined, incremental work (186k tokens, 7 phases). Export to PNG at 1400×800.
4. Optional screenshot: terminal output of `cargo test` (3 tests pass) and `--immediate` run showing `Enqueued → Executing → Complete`.
5. Optional: the Migration Achievement Report table (screenshot of `docs/migration_achievement_report.md` section 2).

Recommended image size for LinkedIn: 1200×627 (landscape) or 1080×1080 (square). For Facebook: 1200×630. Crop the SVGs to the key panels rather than shrinking whole diagrams.

---

## LinkedIn post (professional, achievement-focused)

I just finished migrating a production-style task queue from Python (Huey) to Rust — and measured everything.

The result: chronoque-rs, a modular, panic-safe in-memory task queue.

The numbers, same workload (2,000 tasks, 1 worker, 5 runs, medians):
→ 4.61× throughput (1,955 → 9,014 tasks/s)
→ 23.7× lower average latency (59.07 ms → 2.49 ms)
→ 91× more accurate ETA promotion (650 ms → 7 ms error)
→ 104× faster cold start (55.6 ms → 0.53 ms)
→ 4.46× less RAM (26.26 MB → 5.89 MB)
→ 20× smaller deploy (14.84 MB venv → 0.74 MB binary)
→ 0 crashes on either side, 2,000/2,000 tasks completed

What actually mattered (not the headline multipliers):
• I removed a latent lock-across-.await hazard in forced shutdown by draining in-flight tasks into a Vec before aborting.
• Signal callbacks are now panic-isolated with catch_unwind, so one bad hook can't kill the worker loop.
• The retry path didn't even borrow-check in the original; rewriting it to clone → mutate → write back → emit preserved every signal while removing overlapping borrows.

The honest part: my first memory and CPU "losses" were measurement artefacts. psutil's child-process accounting is unusable on this Windows host (it reported ~4.8 MB regardless of allocation). I switched both processes to self-report via GetProcessTimes / GetProcessMemoryInfo and time.process_time() — only then did the comparison become fair. If a metric doesn't favour Rust, I state it rather than fabricate it.

Architecture: 974-line monolith → 6 modules (config, models, store, scheduler, worker, main), 1,083 LOC, 13 signal variants, 9 task states, 3 tests where the Python baseline had none.

Full report, visuals and raw data: https://github.com/OsamaGharibElwaly/chronoque-rs

#rustlang #systemsprogramming #performance #migration #taskqueue #tokio #engineering

---

## Facebook post (shorter, story-driven)

I rewrote a Python task queue in Rust and measured everything. The result surprised even me.

Same workload, 5 runs:
⚡ 4.6× faster (1,955 → 9,014 tasks/sec)
⚡ 24× lower latency (59 ms → 2.5 ms per task)
⚡ 91× more accurate scheduling
⚡ 104× faster startup
⚡ 4.5× less RAM
⚡ 20× smaller binary (0.74 MB vs 14.8 MB)

The biggest win wasn't the speed — it was removing a lock that was held across an await in the shutdown path (a latent hang), and making signal callbacks panic-safe so one bad plugin can't kill the whole worker.

I also learned the hard way that my first "Rust loses on memory" result was a measurement bug. psutil lies about child processes on Windows. Self-reporting fixed it.

Full code + report + charts: https://github.com/OsamaGharibElwaly/chronoque-rs

#rust #programming #softwareengineering #performance

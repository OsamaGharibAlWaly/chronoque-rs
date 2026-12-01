# Documentation — chronoque-rs

This directory contains the full proof pack for the Python Huey → Rust migration: architecture diagrams, measured benchmarks, the migration report, the phase-by-phase journey, social media drafts, and a Gemini prompt for generating supplementary visuals.

## Visuals

All diagrams are kept in both SVG (editable source) and PNG (rendered, 150 DPI) form. Regenerate PNGs with `python benches/svg_to_png.py`.

### `architecture_monolith_to_modular`

![Architecture: monolith to modular](architecture_monolith_to_modular.png)

**What it shows:** The headline "what changed" diagram. Left panel: the original 974-line monolith with its six interleaved sections (config, models, store, scheduler, worker, main) and four red hazard badges (lock held across `.await`, borrow-check defects, panicking callbacks, no module boundaries). Right panel: the six Rust modules as a vertical stack with dependency arrows, a side `SignalBus` box, the task state machine as pills, and four green safety badges.

**Takeaway:** Where each concern moved, and which locks stopped crossing `.await`. An outside reader can see every architectural change at a glance.

### `latency_throughput_comparison`

![Latency and throughput comparison](latency_throughput_comparison.png)

**What it shows:** Two panels. Left: grouped throughput bars (Python/Huey 1,955 vs Rust 9,014 tasks/s, labeled 4.61×). Right: grouped latency bars for avg/p95/p99 (Python 59.07/104.72/107.62 ms vs Rust 2.49/5.72/6.05 ms, labeled 18–24×). Legend and multiplier callouts included.

**Takeaway:** Rust is an order of magnitude faster on the same no-op workload, and the tail (p99) is ~18× tighter.

### `token_burn_by_phase`

![Token burn by phase](token_burn_by_phase.png)

**What it shows:** Bar chart of estimated tokens consumed per migration phase (config 56.5k, models 21k, store 27k, scheduler 17k, worker 20k, main 18.5k, benchmark 26k), with tool-call counts and a cumulative total of 186,000 tokens.

**Takeaway:** Most of the effort went into extraction discipline and verification, not code volume. Each phase ended with `cargo check`/`cargo test` green before the next began.

## Reports

### `migration_achievement_report.md`

The full Migration Achievement Report with the exact structure requested for a portfolio/resume/blog/executive review:

1. **Executive Achievement Summary** — headline percentage improvements and business/engineering value.
2. **Comparison Metrics Table** — 15 metrics with exact percentages and multipliers (4.61× throughput, 23.7× lower latency, 91× more accurate scheduling, 104× faster cold start, 4.46× less RAM, 20× smaller deploy).
3. **Architectural & Engineering Wins** — why the gains matter in production (lock discipline, panic isolation, compile-time safety, smaller footprint).
4. **Resume & Portfolio Bullet Points** — 4 quantified, action-oriented bullets ready to paste.
5. **Recommended Visuals & Charts** — blueprint of every chart and diagram, with chart type, axes, and visual takeaway.

Every number comes from `benchmark_results.json`. Where a metric did not initially favour Rust (memory, CPU), the implementation was tuned or the limitation stated — never fabricated.

### `journey.md`

Phase-by-phase extraction log for all 7 phases (config → models → store → scheduler → worker → main → benchmark), each with what was built, what was learned, and telemetry estimates. Ends with a plain-language summary: what was built, what the numbers mean, and what Rust is better for.

### `illustrations.md`

Detailed explanation of each visual, suggested use cases (README header, social posts, slide decks, blog posts), and a note about the Gemini-generated alternatives.

### `social_posts.md`

Ready-to-post drafts for LinkedIn and Facebook, with the image list and recommended export sizes. Includes the measured numbers and honest caveats.

### `gemini_visual_prompt.md`

A self-contained prompt (1,248 words) for Google Gemini to generate five conceptual illustration variants: monolith problem, module solution, task lifecycle, lock-safety fix, and numbers at a glance. Includes a strict style guide and a "use ONLY these numbers" guard.

## Data files

| File | Description |
|---|---|
| `../benchmark_results.json` | Raw measured results: 5 runs, medians, self-reported CPU/RSS, binary size, LOC, build/test times |
| `../benches/phase_telemetry.json` | Token usage and tool-call counts per migration phase (186,000 tokens total, 99 tool calls) |
| `../MAP.md` | Monolith section offsets (verified against the real 974-line file) |

## Quick reference

| Need | File |
|---|---|
| "What changed architecturally?" | `architecture_monolith_to_modular.png` |
| "How much faster?" | `latency_throughput_comparison.png` |
| "How much effort?" | `token_burn_by_phase.png` |
| "Full numbers + report" | `migration_achievement_report.md` |
| "Phase-by-phase story" | `journey.md` |
| "Post to LinkedIn/Facebook" | `social_posts.md` |
| "Generate more visuals" | `gemini_visual_prompt.md` |
| "Regenerate PNGs" | `python ../benches/svg_to_png.py` |

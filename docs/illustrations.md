# Illustrations — chronoque-rs

All visuals are kept in both SVG (source, editable) and PNG (rendered, 150 DPI) form in this folder. Regenerate with `python benches/svg_to_png.py` (PNGs) or `python benches/generate_visuals.py` (SVGs).

## 1. `architecture_monolith_to_modular`

**Files:** `architecture_monolith_to_modular.svg` / `.png`

**What it shows:** The headline "what changed" diagram. Left panel: the original 974-line monolith with its six interleaved sections (config, models, store, scheduler, worker, main) and four red hazard badges (lock held across `.await`, borrow-check defects, panicking callbacks, no module boundaries). Right panel: the six Rust modules as a vertical stack with dependency arrows, a side `SignalBus` box, the task state machine as pills, and four green safety badges.

**Takeaway:** Where each concern moved, and which locks stopped crossing `.await`. An outside reader can see every architectural change at a glance.

## 2. `latency_throughput_comparison`

**Files:** `latency_throughput_comparison.svg` / `.png`

**What it shows:** Two panels. Left: grouped throughput bars (Python/Huey 1,955 vs Rust 9,014 tasks/s, labeled 4.61×). Right: grouped latency bars for avg/p95/p99 (Python 59.07/104.72/107.62 ms vs Rust 2.49/5.72/6.05 ms, labeled 18–24×). Legend and multiplier callouts included.

**Takeaway:** Rust is an order of magnitude faster on the same no-op workload, and the tail (p99) is ~18× tighter.

## 3. `token_burn_by_phase`

**Files:** `token_burn_by_phase.svg` / `.png`

**What it shows:** Bar chart of estimated tokens consumed per migration phase (config 56.5k, models 21k, store 27k, scheduler 17k, worker 20k, main 18.5k, benchmark 26k), with tool-call counts and a cumulative total of 186,000 tokens.

**Takeaway:** Most of the effort went into extraction discipline and verification, not code volume. Each phase ended with `cargo check`/`cargo test` green before the next began.

## Suggested use

- README header / GitHub social preview: `architecture_monolith_to_modular.png`
- LinkedIn/Facebook post: `latency_throughput_comparison.png` (the "wow" numbers) + `architecture_monolith_to_modular.png`
- Conference slide deck: all three, in the order above
- Blog post: embed SVGs directly (GitHub renders them inline)

## Gemini-generated alternatives

`docs/gemini_visual_prompt.md` contains a ready-to-paste prompt for Google Gemini to generate five conceptual illustration variants (monolith problem, module solution, task lifecycle, lock-safety fix, numbers at a glance). Use those as supplementary marketing visuals; the SVG/PNG set above remains the source of truth for measured data.

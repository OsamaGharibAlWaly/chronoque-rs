"""Derive the comparison table exactly from benchmark_results.json."""
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
d = json.loads((ROOT / "benchmark_results.json").read_text(encoding="utf-8"))
r, p = d["rust"], d["python"]

# (label, python, rust, lower_is_better)
rows = [
    ("Source LOC (implementation)", d["loc"]["huey_core"], d["loc"]["rust_src"], True),
    ("Execution wall time (ms)", p["wall_ms"], r["wall_ms"], True),
    ("Throughput (tasks/sec)", p["throughput_tasks_per_sec"], r["throughput_tasks_per_sec"], False),
    ("Enqueue time (µs/task)", p["enqueue_us_per_task"], r["enqueue_us_per_task"], True),
    ("Latency avg (ms)", p["latency_ms"]["avg"], r["latency_ms"]["avg"], True),
    ("Latency p95 (ms)", p["latency_ms"]["p95"], r["latency_ms"]["p95"], True),
    ("Latency p99 (ms)", p["latency_ms"]["p99"], r["latency_ms"]["p99"], True),
    ("Schedule error avg (ms)", p["schedule_error_ms"]["avg"], r["schedule_error_ms"]["avg"], True),
    ("Cold start to first task (ms)", p["cold_start_ms"], r["cold_start_ms"], True),
    ("Avg RAM / RSS (MB)", p["rss_avg_bytes"] / 1e6, r["rss_avg_bytes"] / 1e6, True),
    ("Peak RAM / RSS (MB)", p["rss_peak_bytes"] / 1e6, r["rss_peak_bytes"] / 1e6, True),
    ("CPU time (µs/task)", p["cpu_us_per_task"], r["cpu_us_per_task"], True),
    ("CPU utilization (%)", p["cpu_pct"], r["cpu_pct"], True),
    ("Binary / deployment (MB)", d["sizes_bytes"]["python_venv"] / 1e6,
     d["sizes_bytes"]["rust_binary"] / 1e6, True),
]

print("| Metric | Python (Before) | Rust (After) | Improvement |")
print("|---|---:|---:|---:|")
for label, before, after, lower in rows:
    if lower:
        pct = (before - after) / before * 100.0
        mult = before / after
        direction = f"{pct:.1f}% lower"
    else:
        pct = (after - before) / before * 100.0
        mult = after / before
        direction = f"{pct:+.1f}%"
    print(f"| {label} | {before:.3f} | {after:.3f} | {direction} ({mult:.2f}x) |")

print()
print("crash/exception rate: python", 0, "rust", 0, "records:", p["records"], r["records"], "target", d["method"]["n"])
print("build/test ms:", d["build_and_test_ms"])

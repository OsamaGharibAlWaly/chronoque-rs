"""Controller: runs the Rust and Huey workloads and writes measured results."""
import json
import os
import statistics
import subprocess
import sys
import time
from pathlib import Path

import psutil

ROOT = Path(__file__).resolve().parent.parent
PY = r"H:\AppsH\venvs\huey\Scripts\python.exe"
RUST = ROOT / "target" / "release" / "rustpulse-bench.exe"
PYTHON_BENCH = ROOT / "benches" / "python_bench.py"

N = int(os.environ.get("BENCH_N", "2000"))
DELAYED_N = int(os.environ.get("BENCH_DELAYED_N", "50"))
DELAY_MS = int(os.environ.get("BENCH_DELAY_MS", "100"))
REPEATS = int(os.environ.get("BENCH_REPEATS", "3"))


def run(cmd, env):
    proc = psutil.Popen(cmd, cwd=str(ROOT), env=env, stdout=subprocess.PIPE,
                        stderr=subprocess.PIPE, text=True)
    wall_start = time.perf_counter()
    out, err = proc.communicate()
    wall = time.perf_counter() - wall_start
    if proc.returncode != 0:
        raise RuntimeError(f"{cmd[0]} failed ({proc.returncode}):\n{err[-3000:]}\n{out[-1000:]}")
    data = json.loads(out.strip().splitlines()[-1])
    # CPU and RSS are self-reported: psutil's child-process accounting is
    # unreliable on this Windows host.
    data["cpu_pct"] = data["cpu_ms"] / max(wall * 1000.0, 1e-6) * 100.0
    data["cpu_us_per_task"] = data["cpu_ms"] * 1000.0 / data["n"]
    data["process_wall_ms"] = wall * 1000.0
    return data


def med(runs, key):
    return statistics.median(r[key] for r in runs)


def line_count(path):
    return len(path.read_text(encoding="utf-8", errors="replace").splitlines())


def timed_ms(cmd):
    start = time.perf_counter()
    subprocess.run(cmd, cwd=str(ROOT), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    return (time.perf_counter() - start) * 1000.0


def main():
    env = dict(os.environ, BENCH_N=str(N), BENCH_DELAYED_N=str(DELAYED_N),
               BENCH_DELAY_MS=str(DELAY_MS))
    rust_runs = [run([str(RUST)], env) for _ in range(REPEATS)]
    py_runs = [run([PY, str(PYTHON_BENCH)], env) for _ in range(REPEATS)]

    def summary(runs):
        return {
            "enqueue_ms": med(runs, "enqueue_ms"),
            "enqueue_us_per_task": med(runs, "enqueue_us_per_task"),
            "wall_ms": med(runs, "wall_ms"),
            "throughput_tasks_per_sec": med(runs, "throughput_tasks_per_sec"),
            "latency_ms": {k: statistics.median(r["latency_ms"][k] for r in runs)
                           for k in ("avg", "p50", "p95", "p99")},
            "schedule_error_ms": {k: statistics.median(r["schedule_error_ms"][k] for r in runs)
                                  for k in ("avg", "p95")},
            "cold_start_ms": med(runs, "cold_start_ms"),
            "rss_avg_bytes": med(runs, "rss_avg_bytes"),
            "rss_peak_bytes": med(runs, "rss_peak_bytes"),
            "cpu_ms": med(runs, "cpu_ms"),
            "cpu_pct": med(runs, "cpu_pct"),
            "cpu_us_per_task": med(runs, "cpu_us_per_task"),
            "records": med(runs, "records"),
        }

    result = {
        "method": {
            "workload": "n in-memory no-op tasks, one worker, same n and delay on both engines",
            "n": N,
            "delayed_n": DELAYED_N,
            "delay_ms": DELAY_MS,
            "repeats": REPEATS,
            "aggregation": "median of per-run measurements; RSS/CPU sampled from the process during the run",
            "engines": {"rust": "rustpulse-queue modular crate, release build",
                        "python": f"Huey {__import__('huey').__version__}, MemoryStorage, thread consumer"},
            "python_harness_note": "Huey's OS signal registration is skipped in the harness thread; worker loop unchanged.",
        },
        "rust": summary(rust_runs),
        "python": summary(py_runs),
        "rust_raw_runs": rust_runs,
        "python_raw_runs": py_runs,
        "sizes_bytes": {
            "rust_binary": RUST.stat().st_size,
            "python_venv": sum(f.stat().st_size for f in Path(PY).parent.parent.rglob("*") if f.is_file()),
        },
        "loc": {
            "rust_src": sum(line_count(p) for p in (ROOT / "src").glob("*.rs")),
            "rust_monolith": line_count(ROOT / "monolith" / "queue_monolith.rs"),
            "python_bench_harness": line_count(PYTHON_BENCH),
            "huey_core": sum(line_count(p) for p in
                             Path(PY).parent.parent.glob("Lib/site-packages/huey/*.py")),
        },
        "build_and_test_ms": {
            "rust_cargo_test": timed_ms([r"H:\AppsH\rust\cargo\bin\cargo.exe", "test",
                                         "--manifest-path", str(ROOT / "Cargo.toml")]),
            "python_syntax_check": timed_ms([PY, "-m", "py_compile", str(PYTHON_BENCH)]),
            "note": "Python baseline has no test suite; py_compile is only a syntax check.",
        },
    }
    out = ROOT / "benchmark_results.json"
    out.write_text(json.dumps(result, indent=2), encoding="utf-8")
    print(json.dumps({"rust": result["rust"], "python": result["python"],
                      "sizes_bytes": result["sizes_bytes"]}, indent=2))


if __name__ == "__main__":
    main()

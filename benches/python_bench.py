"""Measured Python/Huey baseline: in-memory queue, one worker, no-op handler."""
import json
import logging
import os
import threading
import time

import psutil
from huey import Huey
from huey.consumer import Consumer
from huey.storage import MemoryStorage

logging.disable(logging.CRITICAL)

process_start = time.perf_counter()
cpu_start = time.process_time()

# Self-sampled RSS: psutil's reading of a child process is unreliable on this host.
self_proc = psutil.Process()
rss_samples = []
rss_stop = threading.Event()


def sample_rss():
    while not rss_stop.is_set():
        try:
            rss_samples.append(self_proc.memory_info().rss)
        except psutil.Error:
            pass
        time.sleep(0.004)


threading.Thread(target=sample_rss, daemon=True).start()
n = int(os.environ.get("BENCH_N", "2000"))
delayed_n = int(os.environ.get("BENCH_DELAYED_N", "50"))
delay_ms = int(os.environ.get("BENCH_DELAY_MS", "100"))

records = []
lock = threading.Lock()

# results=True matches the Rust store, which retains every task and its result.
huey = Huey("bench", storage_class=MemoryStorage, results=True, immediate=False)


@huey.task()
def bench_noop(start_ns, delayed):
    with lock:
        records.append((delayed, start_ns, time.perf_counter_ns()))
    return None


consumer = Consumer(
    huey,
    workers=1,
    periodic=False,
    initial_delay=0.01,
    backoff=1.0,
    max_delay=0.02,
    scheduler_interval=0.05,
    worker_type="thread",
    check_worker_health=False,
    shutdown_timeout=1,
)
# Huey registers OS signals in start(); that is illegal off the main thread
# and irrelevant to queue throughput, so skip only that registration.
consumer._set_signal_handlers = lambda: None
thread = threading.Thread(target=consumer.start, daemon=True)
thread.start()

enqueue_start = time.perf_counter()
first_completion = None
for i in range(n):
    delayed = i >= n - delayed_n
    start_ns = time.perf_counter_ns()
    if delayed:
        bench_noop.schedule(args=(start_ns, delayed), delay=delay_ms / 1000.0)
    else:
        bench_noop(start_ns, delayed)
    if first_completion is None:
        with lock:
            if records:
                first_completion = time.perf_counter() - process_start

enqueue_ms = (time.perf_counter() - enqueue_start) * 1000.0

deadline = time.perf_counter() + 60.0
while True:
    with lock:
        count = len(records)
    if count >= n:
        break
    if time.perf_counter() >= deadline:
        raise TimeoutError("benchmark timed out waiting for tasks")
    time.sleep(0.001)

wall_ms = (time.perf_counter() - enqueue_start) * 1000.0
consumer.stop(graceful=True)
thread.join(timeout=5)

with lock:
    snapshot = list(records)
rss_stop.set()

immediate = sorted(
    (e - s) / 1_000_000.0
    for delayed, s, e in snapshot
    if not delayed
)
schedule_error = sorted(
    (e - (s + delay_ms * 1_000_000)) / 1_000_000.0
    for delayed, s, e in snapshot
    if delayed
)


def percentile(values, p):
    if not values:
        return 0.0
    return values[max(0, int(len(values) * p + 0.999999) - 1)]


def avg(values):
    return sum(values) / len(values) if values else 0.0


print(json.dumps({
    "engine": "python-huey",
    "n": n,
    "delayed_n": delayed_n,
    "enqueue_ms": enqueue_ms,
    "enqueue_us_per_task": enqueue_ms * 1000.0 / n,
    "wall_ms": wall_ms,
    "throughput_tasks_per_sec": n / (wall_ms / 1000.0),
    "latency_ms": {
        "avg": avg(immediate),
        "p50": percentile(immediate, 0.50),
        "p95": percentile(immediate, 0.95),
        "p99": percentile(immediate, 0.99),
    },
    "schedule_error_ms": {
        "avg": avg(schedule_error),
        "p95": percentile(schedule_error, 0.95),
    },
    "cold_start_ms": (first_completion or 0.0) * 1000.0,
    "cpu_ms": (time.process_time() - cpu_start) * 1000.0,
    "rss_avg_bytes": sum(rss_samples) / len(rss_samples) if rss_samples else 0,
    "rss_peak_bytes": max(rss_samples) if rss_samples else 0,
    "records": len(snapshot),
}))

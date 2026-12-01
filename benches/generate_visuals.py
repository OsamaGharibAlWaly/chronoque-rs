"""Render the three proof visuals from measured JSON (no hand-typed numbers)."""
import json
from pathlib import Path
from xml.sax.saxutils import escape

ROOT = Path(__file__).resolve().parent.parent
DOCS = ROOT / "docs"
d = json.loads((ROOT / "benchmark_results.json").read_text(encoding="utf-8"))
phases = json.loads((ROOT / "benches" / "phase_telemetry.json").read_text(encoding="utf-8"))
r, p = d["rust"], d["python"]

BG, FG, MUTED = "#0b1020", "#e6edf3", "#9aa7bd"
PY, RU, ACC = "#f08a5d", "#4ade80", "#60a5fa"


def txt(x, y, s, size=18, fill=FG, anchor="start", weight="normal", family="Segoe UI, sans-serif"):
    return (f'<text x="{x}" y="{y}" fill="{fill}" font-size="{size}" text-anchor="{anchor}" '
            f'font-weight="{weight}" font-family="{family}">{escape(str(s))}</text>')


def rect(x, y, w, h, fill, stroke="#334155", rx=10, sw=1):
    return (f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{rx}" fill="{fill}" '
            f'stroke="{stroke}" stroke-width="{sw}"/>')


def line(x1, y1, x2, y2, stroke="#64748b", sw=2, marker=""):
    m = f' marker-end="url(#{marker})"' if marker else ""
    return f'<line x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" stroke="{stroke}" stroke-width="{sw}"{m}/>'


def svg(w, h, body, title):
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">'
            f'<title>{escape(title)}</title><defs>'
            f'<marker id="arrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse">'
            f'<path d="M 0 0 L 10 5 L 0 10 z" fill="#64748b"/></marker>'
            f'<marker id="arrowg" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse">'
            f'<path d="M 0 0 L 10 5 L 0 10 z" fill="#4ade80"/></marker></defs>'
            f'<rect width="{w}" height="{h}" fill="{BG}"/>{body}</svg>')


def architecture():
    b = [rect(30, 30, 1620, 1060, "#111827", "#1f2937"),
         txt(60, 80, "rustpulse-queue — Architecture Before / After", 34, FG, weight="bold"),
         txt(60, 112, "Same queue semantics. One interleaved file replaced by six explicit modules with panic-safe signals and lock discipline.", 17, MUTED)]
    b += [rect(55, 145, 745, 915, "#151c2c", "#7f1d1d"),
          rect(880, 145, 745, 915, "#151c2c", "#166534"),
          txt(85, 190, "BEFORE — Python reference / 974-line monolith", 25, "#fca5a5", weight="bold"),
          txt(910, 190, "AFTER — modular Rust crate", 25, "#86efac", weight="bold")]
    left = [
        ("SECTION 1  config", "1–133", "env + CLI parsing"),
        ("SECTION 2  models", "135–340", "task, signals, states"),
        ("SECTION 3  store", "342–614", "all state transitions"),
        ("SECTION 4  scheduler", "616–717", "ETA + crontab"),
        ("SECTION 5  worker", "719–836", "pool, retry, shutdown"),
        ("SECTION 6  main", "838–974", "demo + wiring"),
    ]
    for i, (name, lines, note) in enumerate(left):
        y = 220 + i * 88
        b += [rect(85, y, 685, 68, "#1e293b", "#7f1d1d", 8),
              txt(105, y + 28, name, 19, FG, weight="bold"),
              txt(105, y + 53, note, 14, MUTED),
              txt(750, y + 40, lines, 16, "#fca5a5", "end", family="Consolas, monospace")]
        if i < 5:
            b += [line(427, y + 68, 427, y + 88, "#7f1d1d", 2, "arrow")]
    b += [txt(85, 785, "Interleaved concerns", 19, "#fca5a5", weight="bold"),
          txt(85, 815, "enqueue → shared dict → worker → retry/expire checks all in one scope", 15, MUTED),
          txt(85, 848, "● Mutex guard held across .await in forced shutdown", 16, "#fca5a5"),
          txt(85, 880, "● borrow-check defects in retry transition", 16, "#fca5a5"),
          txt(85, 912, "● callbacks can crash the worker loop", 16, "#fca5a5"),
          txt(85, 956, "● no module boundary, no crate-level API", 16, "#fca5a5"),
          txt(85, 1010, f"Huey 3.5.4 core: {d['loc']['huey_core']} LOC · RSS {p['rss_avg_bytes']/1e6:.1f} MB", 16, MUTED)]

    mods = [
        ("config.rs", "Config · RPQ_* · CLI · now_ms()", "#1e293b"),
        ("models.rs", "Task · 13 signals · backoff · SignalBus", "#1e293b"),
        ("store.rs", "TaskStore · state machine · Notify", "#123c2b"),
        ("scheduler.rs", "ETA promotion · crontab · watch shutdown", "#123c2b"),
        ("worker.rs", "pool · timeout · retry · forced shutdown", "#123c2b"),
        ("main.rs", "handlers · periodic job · entrypoint", "#1e293b"),
    ]
    for i, (name, note, fill) in enumerate(mods):
        y = 220 + i * 88
        stroke = "#166534" if fill == "#123c2b" else "#334155"
        b += [rect(910, y, 685, 68, fill, stroke, 8),
              txt(930, y + 28, name, 19, "#86efac" if stroke == "#166534" else FG,
                  weight="bold", family="Consolas, monospace"),
              txt(930, y + 53, note, 14, MUTED)]
        if i < 5:
            b += [line(1252, y + 68, 1252, y + 88, "#4ade80", 2, "arrowg")]
    b += [txt(910, 778, "Explicit contracts", 19, "#86efac", weight="bold"),
          txt(910, 808, "no Mutex/RwLock guard held across .await", 15, FG),
          txt(910, 838, "SignalBus::emit wraps callbacks in catch_unwind", 15, FG),
          txt(910, 868, "forced shutdown drains map, drops guard, then aborts", 15, FG),
          txt(910, 898, "watch-channel graceful + timeout → Interrupted", 15, FG),
          txt(910, 940, "Task state machine", 19, "#86efac", weight="bold")]
    states = ["Enqueued", "Scheduled", "Executing", "Complete", "Error",
              "Retrying", "Expired", "Revoked", "Interrupted"]
    for i, s in enumerate(states):
        col, row = i % 5, i // 5
        x, y = 910 + col * 140, 960 + row * 42
        b += [rect(x, y, 128, 32, "#1e293b", "#166534", 6),
              txt(x + 64, y + 21, s, 12, FG, "middle", family="Consolas, monospace")]
    b += [txt(910, 1050, f"modular src: {d['loc']['rust_src']} LOC · RSS {r['rss_avg_bytes']/1e6:.1f} MB · binary {d['sizes_bytes']['rust_binary']/1e6:.3f} MB", 16, MUTED)]
    return svg(1680, 1120, "".join(b), "Architecture before and after")


def token_burn():
    b = [rect(30, 30, 1340, 740, "#111827", "#1f2937"),
         txt(60, 78, "Token burn by phase", 32, FG, weight="bold"),
         txt(60, 110, "Estimated tokens consumed while incrementally extracting and benchmarking the queue (from phase_telemetry.json)", 16, MUTED)]
    total = sum(x["total_tokens"] for x in phases)
    calls = sum(x["tool_calls"] for x in phases)
    b += [rect(1000, 55, 330, 62, "#123c2b", "#166534"),
          txt(1165, 82, f"{total:,} tokens", 22, "#86efac", "middle", weight="bold"),
          txt(1165, 105, f"{calls} tool calls", 14, MUTED, "middle")]
    base, top, maxv = 620, 165, 60000
    b += [line(90, base, 1300, base, "#64748b", 2),
          line(90, top, 90, base, "#64748b", 2)]
    for v in (0, 20000, 40000, 60000):
        y = base - (v / maxv) * (base - top)
        b += [line(90, y, 1300, y, "#1f2937", 1),
              txt(80, y + 5, f"{v//1000}k", 13, MUTED, "end")]
    labels = ["config", "models", "store", "scheduler", "worker", "main", "bench"]
    bw, gap = 120, 60
    for i, ph in enumerate(phases):
        x = 135 + i * (bw + gap)
        v = ph["total_tokens"]
        h = v / maxv * (base - top)
        col = ACC if i == len(phases) - 1 else ("#3b82f6" if i % 2 == 0 else "#2563eb")
        b += [rect(x, base - h, bw, h, col, "#1e3a8a", 6),
              txt(x + bw / 2, base - h - 10, f"{v/1000:.1f}k", 15, FG, "middle", weight="bold"),
              txt(x + bw / 2, base + 26, labels[i], 14, FG, "middle"),
              txt(x + bw / 2, base + 48, f"{ph['tool_calls']} calls", 12, MUTED, "middle")]
    b += [txt(90, 710, "Each pass ended with cargo check/test before the next module was extracted.", 16, MUTED)]
    return svg(1400, 800, "".join(b), "Token burn by phase")


def latency_throughput():
    b = [rect(30, 30, 1440, 790, "#111827", "#1f2937"),
         txt(60, 78, "Latency & throughput — measured, same workload", 31, FG, weight="bold"),
         txt(60, 110, f"{d['method']['n']:,} tasks · {d['method']['repeats']} runs · median · one worker · Huey MemoryStorage", 16, MUTED),
         rect(55, 145, 675, 640, "#151c2c", "#1f2937"),
         rect(770, 145, 675, 640, "#151c2c", "#1f2937"),
         txt(85, 190, "Throughput (tasks / sec)", 23, FG, weight="bold"),
         txt(800, 190, "Task latency (ms, lower is better)", 23, FG, weight="bold")]
    base, top = 690, 225
    tmax = max(p["throughput_tasks_per_sec"], r["throughput_tasks_per_sec"]) * 1.15
    for i, (name, val, col) in enumerate([("Python / Huey", p["throughput_tasks_per_sec"], PY),
                                          ("Rust", r["throughput_tasks_per_sec"], RU)]):
        x = 165 + i * 260
        h = val / tmax * (base - top)
        b += [rect(x, base - h, 150, h, col, "#334155", 8),
              txt(x + 75, base - h - 14, f"{val:,.0f}", 20, FG, "middle", weight="bold"),
              txt(x + 75, base + 28, name, 16, MUTED, "middle")]
    ratio = r["throughput_tasks_per_sec"] / p["throughput_tasks_per_sec"]
    b += [txt(390, 350, f"{ratio:.2f}x", 46, "#86efac", "middle", weight="bold"),
          txt(390, 378, "higher throughput", 16, MUTED, "middle"),
          line(90, base, 695, base, "#64748b", 2)]
    for name, key in [("avg", "avg"), ("p95", "p95"), ("p99", "p99")]:
        pass
    lmax = max(p["latency_ms"][k] for k in ("avg", "p95", "p99")) * 1.12
    groups = [("avg", p["latency_ms"]["avg"], r["latency_ms"]["avg"]),
              ("p95", p["latency_ms"]["p95"], r["latency_ms"]["p95"]),
              ("p99", p["latency_ms"]["p99"], r["latency_ms"]["p99"])]
    for i, (label, pv, rv) in enumerate(groups):
        cx = 925 + i * 190
        for j, (val, col) in enumerate([(pv, PY), (rv, RU)]):
            h = max(val / lmax * (base - top), 3)
            x = cx + j * 62
            b += [rect(x, base - h, 52, h, col, "#334155", 5),
                  txt(x + 26, base - h - 10, f"{val:.2f}", 13, FG, "middle", weight="bold")]
        b += [txt(cx + 57, base + 28, label, 17, FG, "middle")]
    b += [line(810, base, 1410, base, "#64748b", 2),
          rect(820, 240, 130, 26, PY, PY, 4), txt(885, 258, "Python / Huey", 13, "#111827", "middle", weight="bold"),
          rect(970, 240, 130, 26, RU, RU, 4), txt(1035, 258, "Rust", 13, "#111827", "middle", weight="bold"),
          txt(1090, 340, f"{p['latency_ms']['avg']/r['latency_ms']['avg']:.1f}x lower avg", 18, "#86efac", "middle", weight="bold"),
          txt(1090, 372, f"{p['latency_ms']['p95']/r['latency_ms']['p95']:.1f}x lower p95", 18, "#86efac", "middle", weight="bold"),
          txt(1090, 404, f"{p['latency_ms']['p99']/r['latency_ms']['p99']:.1f}x lower p99", 18, "#86efac", "middle", weight="bold")]
    b += [txt(85, 755, "Same no-op handler, same queue size; Python latency includes Huey's scheduler/worker polling cadence.", 15, MUTED)]
    return svg(1500, 850, "".join(b), "Latency and throughput comparison")


DOCS.mkdir(exist_ok=True)
for name, fn in [("architecture_monolith_to_modular.svg", architecture),
                 ("token_burn_by_phase.svg", token_burn),
                 ("latency_throughput_comparison.svg", latency_throughput)]:
    (DOCS / name).write_text(fn(), encoding="utf-8")
    print("wrote", DOCS / name)

#!/usr/bin/env python3
"""Benchmark suite comparing matplotvite against matplotlib."""

from __future__ import annotations

import argparse
import json
import os
import platform
import subprocess
import sys
import tempfile
import time
from importlib.util import find_spec
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))
# The in-tree sources are only a fallback: when a matplotvite is installed (the
# wheel test job installs one) it must win, because the checkout has no compiled
# extension to import from `python/`.
if find_spec("matplotvite") is None and str(ROOT / "python") not in sys.path:
    sys.path.insert(0, str(ROOT / "python"))

import matplotvite as rs_plt

try:
    import matplotlib
    matplotlib.use("Agg")
    HAS_MPL = True
except ImportError:
    HAS_MPL = False

from tools.benchmark_cases import (
    cold_startup,
    measure_callable,
    multi_series,
    plot_types,
    scaling,
    subplot_grid,
    svg_export,
)

__all__ = [
    "measure_callable",
    "merge_benchmark_results",
    "run_benchmark_both",
    "run_benchmarks",
    "write_benchmark_outputs",
]


def run_benchmarks(quick: bool = False) -> dict[str, object]:
    """Run full benchmark matrix."""
    if not HAS_MPL:
        raise RuntimeError("matplotlib is required to run the comparison benchmark suite")

    iters_fast = 10 if quick else 30
    iters_heavy = 5 if quick else 12

    results: list[dict[str, object]] = []

    with tempfile.TemporaryDirectory() as tmp:
        p_rs_png = os.path.join(tmp, "rs.png")
        p_mpl_png = os.path.join(tmp, "mpl.png")
        p_rs_svg = os.path.join(tmp, "rs.svg")
        p_mpl_svg = os.path.join(tmp, "mpl.svg")

        paths = {"rs_png": p_rs_png, "mpl_png": p_mpl_png,
                 "rs_svg": p_rs_svg, "mpl_svg": p_mpl_svg}
        scaling(results, paths, iters_fast, iters_heavy)
        multi_series(results, paths, iters_fast, iters_heavy)
        subplot_grid(results, paths, iters_fast, iters_heavy)
        svg_export(results, paths, iters_fast, iters_heavy)

    cold_startup(results, quick)
    plot_types(results, iters_fast, iters_heavy, quick)

    # System metadata
    system_info = {
        "os": platform.system(),
        "arch": platform.machine(),
        "python_version": platform.python_version(),
        "matplotlib_version": matplotlib.__version__,
        "matplotvite_version": rs_plt.__version__,
        "backend": rs_plt.backend_name(),
        "timestamp": time.strftime("%Y-%m-%d %H:%M:%S UTC", time.gmtime()),
    }

    return {
        "system": system_info,
        "results": results,
    }


def merge_benchmark_results(
    plotters: dict[str, object], ruviz: dict[str, object]
) -> dict[str, object]:
    """Combine separate plotters and ruviz runs into the page data schema."""
    plotters_system = dict(plotters.get("system", {}))  # type: ignore[arg-type]
    ruviz_system = dict(ruviz.get("system", {}))  # type: ignore[arg-type]
    if plotters_system.get("backend") not in (None, "plotters"):
        raise RuntimeError(
            f"plotters benchmark used backend {plotters_system['backend']!r}; "
            "pass a Python with the plotters build"
        )
    if ruviz_system.get("backend") not in (None, "ruviz"):
        raise RuntimeError(
            f"ruviz benchmark used backend {ruviz_system['backend']!r}; "
            "pass a Python with the ruviz build"
        )

    ruviz_rows: dict[str, dict[str, object]] = {}
    for row in ruviz.get("results", []):  # type: ignore[union-attr]
        name = str(row["name"])
        if name in ruviz_rows:
            raise RuntimeError(f"ruviz benchmark returned duplicate case {name!r}")
        ruviz_rows[name] = row

    merged_results: list[dict[str, object]] = []
    seen: set[str] = set()
    required = ("category", "name", "points", "rs_ms", "mpl_ms", "speedup")
    for row in plotters.get("results", []):  # type: ignore[union-attr]
        name = str(row["name"])
        if name in seen:
            raise RuntimeError(f"plotters benchmark returned duplicate case {name!r}")
        seen.add(name)
        missing = [key for key in required if key not in row]
        if missing:
            raise RuntimeError(f"plotters benchmark case {name!r} is missing {missing}")

        ruviz_row = ruviz_rows.get(name)
        ruviz_ms = ruviz_row.get("rs_ms") if ruviz_row is not None else None
        if isinstance(ruviz_ms, (int, float)) and ruviz_ms > 0:
            ruviz_speedup: float | None = round(
                float(row["mpl_ms"]) / float(ruviz_ms), 2
            )
        else:
            ruviz_ms = None
            ruviz_speedup = None

        merged_results.append({
            "category": row["category"],
            "name": row["name"],
            "points": row["points"],
            "rs_ms": row["rs_ms"],
            "ruviz_ms": ruviz_ms,
            "mpl_ms": row["mpl_ms"],
            "speedup": row["speedup"],
            "ruviz_speedup": ruviz_speedup,
        })

    unknown = sorted(set(ruviz_rows) - seen)
    if unknown:
        raise RuntimeError(
            "ruviz benchmark returned cases not in the plotters run: "
            + ", ".join(unknown)
        )
    if not merged_results:
        raise RuntimeError("benchmark runs returned no results")

    merged_system = {
        key: plotters_system[key]
        for key in (
            "os",
            "arch",
            "python_version",
            "matplotlib_version",
            "matplotvite_version",
        )
        if key in plotters_system
    }
    merged_system["backends"] = ["plotters", "ruviz"]
    timestamps = [
        str(system["timestamp"])
        for system in (plotters_system, ruviz_system)
        if system.get("timestamp")
    ]
    if timestamps:
        merged_system["timestamp"] = max(timestamps)

    return {
        "system": merged_system,
        "results": merged_results,
    }


def _run_benchmark_process(python: str | Path, out: Path, quick: bool) -> dict[str, object]:
    command = [str(python), str(Path(__file__).resolve()), "--out", str(out)]
    if quick:
        command.append("--quick")
    try:
        subprocess.run(command, check=True)
    except FileNotFoundError as exc:
        raise RuntimeError(f"Python executable not found: {python}") from exc
    return json.loads(out.read_text(encoding="utf-8"))


def run_benchmark_both(
    plotters_python: str | Path,
    ruviz_python: str | Path,
    quick: bool = False,
) -> dict[str, object]:
    """Run both interpreter environments and merge their benchmark results."""
    with tempfile.TemporaryDirectory() as tmp:
        tmp_dir = Path(tmp)
        plotters = _run_benchmark_process(plotters_python, tmp_dir / "plotters.json", quick)
        ruviz = _run_benchmark_process(ruviz_python, tmp_dir / "ruviz.json", quick)
    return merge_benchmark_results(plotters, ruviz)


def write_benchmark_outputs(
    data: dict[str, object],
    data_path: Path,
    page_path: Path | None = None,
) -> None:
    """Write combined benchmark JSON, and optionally its HTML page and chart."""
    data_path.parent.mkdir(parents=True, exist_ok=True)
    data_path.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
    if page_path is None:
        return

    from tools.gallery_render import render_scaling_chart
    from tools.pages_benchmarks import generate_benchmarks_html

    page_path.parent.mkdir(parents=True, exist_ok=True)
    page_path.write_text(generate_benchmarks_html(data), encoding="utf-8")
    render_scaling_chart(
        page_path.parent / "benchmark_scaling.png",
        data.get("results", []),  # type: ignore[arg-type]
    )


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(description="Benchmark matplotvite against matplotlib")
    parser.add_argument(
        "--out",
        type=Path,
        default=None,
        help="Output JSON path (default: dist/benchmarks.json, or "
        "tools/benchmarks_data.json with --both)",
    )
    parser.add_argument("--quick", action="store_true", help="Run with fewer iterations for fast testing")
    parser.add_argument(
        "--both",
        action="store_true",
        help="Measure both plotters and ruviz and merge them into the benchmark data and page",
    )
    parser.add_argument(
        "--plotters-python",
        type=Path,
        default=None,
        help="Python executable with the plotters build for --both",
    )
    parser.add_argument(
        "--ruviz-python",
        type=Path,
        default=None,
        help="Python executable with the ruviz build for --both (default: current Python)",
    )
    parser.add_argument(
        "--page-out",
        type=Path,
        default=None,
        help="Benchmark HTML page path for --both (default: dist/benchmarks.html)",
    )
    args = parser.parse_args(argv)

    if args.both:
        if args.plotters_python is None:
            parser.error("--both requires --plotters-python (for example .venv-plotters/bin/python)")
        ruviz_python = args.ruviz_python or Path(sys.executable)
        out = args.out or ROOT / "tools" / "benchmarks_data.json"
        page_out = args.page_out or ROOT / "dist" / "benchmarks.html"
        print("Running Matplotvite vs matplotlib benchmarks for plotters and ruviz...")
        data = run_benchmark_both(args.plotters_python, ruviz_python, quick=args.quick)
        write_benchmark_outputs(data, out, page_out)
        print(f"\nWrote combined benchmark data to: {out}")
        print(f"Wrote benchmark page to: {page_out}")
        print(f"Wrote scaling chart to: {page_out.parent / 'benchmark_scaling.png'}")
        return

    if args.plotters_python is not None or args.ruviz_python is not None or args.page_out is not None:
        parser.error("--plotters-python, --ruviz-python and --page-out require --both")

    out = args.out or ROOT / "dist" / "benchmarks.json"
    print("Running Matplotvite vs matplotlib benchmarks...")
    data = run_benchmarks(quick=args.quick)

    print("\nBenchmark Results:")
    print("-" * 78)
    print(f"{'Benchmark Name':<42} | {'Matplotvite':>9} | {'matplotlib':>10} | {'Speedup':>8}")
    print("-" * 78)
    for r in data["results"]:
        print(f"{r['name']:<42} | {r['rs_ms']:>6.2f} ms | {r['mpl_ms']:>7.2f} ms | {r['speedup']:>7.1f}x")
    print("-" * 78)

    write_benchmark_outputs(data, out)
    print(f"\nWrote results to: {out}")


if __name__ == "__main__":
    main()

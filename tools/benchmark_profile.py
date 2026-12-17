#!/usr/bin/env python3
"""Per-stage timings for representative slow benchmark cases.

Each case runs a figure script with profiling on and reports the average time
spent in each stage:

- `setup`: figure creation and plot calls, before savefig
- `panels`: Python panel payload build inside savefig
- `render`: the Rust render call, split into `draw` (SVG build), `svg_panels`
  and `svg_post` (ruviz backend only), `rasterize`, `tight` and `encode`
- `write`: writing the encoded bytes to disk

The names match the cases in `tools/benchmark_cases.py`. Run it with the same
Python as `tools/benchmark.py`.
"""

from __future__ import annotations

import argparse
import json
import sys
import tempfile
import time
from importlib.util import find_spec
from pathlib import Path
from typing import cast

ROOT = Path(__file__).resolve().parent.parent
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))
if find_spec("matplotvite") is None and str(ROOT / "python") not in sys.path:
    sys.path.insert(0, str(ROOT / "python"))

import matplotvite as plt
import numpy as np
from matplotvite._figure import _set_profiling, _take_save_stages

# Display order for the stage columns; unknown stages go last.
STAGE_ORDER = (
    "setup", "panels", "render",
    "draw", "svg_panels", "svg_post", "rasterize", "tight", "encode",
    "write",
)


def _cases() -> list[tuple[str, int, object]]:
    """Return `(name, points, save)` cases; each `save(path)` writes one figure."""
    rng = np.random.default_rng(42)

    def line_1k(path):
        x = np.linspace(0, 10, 1_000)
        plt.figure(figsize=(6.4, 4.8))
        plt.plot(x, np.sin(x), label="sin", color="red")
        plt.title("Scaling")
        plt.xlabel("x")
        plt.ylabel("y")
        plt.legend()
        plt.savefig(path)
        plt.close()

    def scatter(n, path):
        sx = rng.normal(size=n)
        sy = 0.5 * sx + rng.normal(size=n)
        plt.figure(figsize=(6.4, 4.8))
        plt.scatter(sx, sy, s=4, alpha=0.6)
        plt.savefig(path)
        plt.close()

    def hist_1m(path):
        samples = rng.normal(size=1_000_000)
        plt.figure(figsize=(6.4, 4.8))
        plt.hist(samples, bins=50)
        plt.savefig(path)
        plt.close()

    def noisy_line_1m(path):
        x = np.linspace(0, 10, 1_000_000)
        y = np.sin(x * 30) + 0.1 * rng.normal(size=1_000_000)
        plt.figure(figsize=(6.4, 4.8))
        plt.plot(x, y)
        plt.savefig(path)
        plt.close()

    grid_axis = np.linspace(-3, 3, 160)
    grid_z = np.exp(-(grid_axis[None, :] ** 2 + grid_axis[:, None] ** 2))
    grid_x, grid_y = np.meshgrid(grid_axis, grid_axis)
    image_z = np.sin(grid_x * 2.0) * np.cos(grid_y * 1.5)

    def contourf(path):
        plt.figure(figsize=(6.4, 4.8))
        plt.contourf(grid_axis, grid_axis, grid_z, levels=12, cmap="viridis")
        plt.title("Contours")
        plt.savefig(path)
        plt.close()

    def contour_lines(path):
        plt.figure(figsize=(6.4, 4.8))
        plt.contour(grid_axis, grid_axis, grid_z, levels=12, cmap="viridis")
        plt.title("Contour lines")
        plt.savefig(path)
        plt.close()

    def hist2d(path):
        sx = rng.normal(size=5_000)
        sy = 0.5 * sx + rng.normal(size=5_000)
        plt.figure(figsize=(6.4, 4.8))
        plt.hist2d(sx, sy, bins=32, cmap="viridis")
        plt.title("2-D histogram")
        plt.savefig(path)
        plt.close()

    def hexbin(path):
        sx = rng.normal(size=5_000)
        sy = 0.5 * sx + rng.normal(size=5_000)
        plt.figure(figsize=(6.4, 4.8))
        plt.hexbin(sx, sy, gridsize=30, cmap="magma")
        plt.title("Hexagonal bins")
        plt.savefig(path)
        plt.close()

    def image(path):
        plt.figure(figsize=(6.4, 4.8))
        plt.imshow(image_z, cmap="magma", aspect="auto")
        plt.title("Image")
        plt.savefig(path)
        plt.close()

    def subplots(path):
        x = np.linspace(0, 10, 1_000)
        y = np.sin(x)
        fig, axs = plt.subplots(2, 2, figsize=(8.0, 6.0))
        for i in range(2):
            for j in range(2):
                axs[i, j].plot(x, y, color="blue")
                axs[i, j].set_title(f"Subplot {i},{j}")
        fig.savefig(path)
        plt.close()

    return [
        ("Single Line (1,000 points, PNG)", 1_000, line_1k),
        ("Scatter (5,000 points, PNG)", 5_000, lambda p: scatter(5_000, p)),
        ("Scatter (50,000 points, PNG)", 50_000, lambda p: scatter(50_000, p)),
        ("Scatter (1,000,000 points, PNG)", 1_000_000, lambda p: scatter(1_000_000, p)),
        ("Histogram (1,000,000 samples, PNG)", 1_000_000, hist_1m),
        ("Noisy Line (1,000,000 points, PNG)", 1_000_000, noisy_line_1m),
        ("Filled contours (160x160, PNG)", 25_600, contourf),
        ("Contour lines (160x160, 12 levels, PNG)", 25_600, contour_lines),
        ("2-D histogram (5,000 points, PNG)", 5_000, hist2d),
        ("Hexagonal bins (5,000 points, PNG)", 5_000, hexbin),
        ("Image heatmap (160x160, PNG)", 25_600, image),
        ("Subplots (2x2 grid, PNG)", 4_000, subplots),
    ]


def measure_case(save, path: str, iters: int, warmup: int) -> dict[str, float]:
    """Average total and per-stage milliseconds for one save case."""
    for _ in range(warmup):
        save(path)
    _set_profiling(True)
    totals: list[float] = []
    stages: dict[str, float] = {}
    try:
        for _ in range(iters):
            started = time.perf_counter()
            save(path)
            total = (time.perf_counter() - started) * 1000.0
            recorded = _take_save_stages() or {}
            totals.append(total)
            for key, ms in recorded.items():
                stages[key] = stages.get(key, 0.0) + ms
    finally:
        _set_profiling(False)
    averages = {key: ms / iters for key, ms in stages.items()}
    savefig_ms = sum(averages.get(key, 0.0) for key in ("panels", "render", "write"))
    averages["setup"] = max(sum(totals) / iters - savefig_ms, 0.0)
    averages["total"] = sum(totals) / iters
    return averages


def run_profile(iters: int = 5, warmup: int = 2) -> dict[str, object]:
    """Run every case and return `{system, results}` rows."""
    rows: list[dict[str, object]] = []
    with tempfile.TemporaryDirectory() as tmp:
        for name, points, save in _cases():
            suffix = ".svg" if name.endswith("SVG)") else ".png"
            path = str(Path(tmp) / f"case{suffix}")
            averages = measure_case(save, path, iters, warmup)
            rows.append({
                "name": name,
                "points": points,
                "total_ms": round(averages["total"], 2),
                "stages_ms": {
                    key: round(averages[key], 2)
                    for key in sorted(averages, key=_stage_rank)
                    if key != "total"
                },
            })
    return {
        "system": {
            "python_version": sys.version.split()[0],
            "matplotvite_version": plt.__version__,
            "backend": plt.backend_name(),
        },
        "results": rows,
    }


def _stage_rank(name: str) -> tuple[int, str]:
    try:
        return (STAGE_ORDER.index(name), "")
    except ValueError:
        return (len(STAGE_ORDER), name)


def _format_table(data: dict[str, object]) -> str:
    rows = cast(list[dict[str, object]], data["results"])
    columns = ["total_ms", *STAGE_ORDER]
    lines = [
        f"Backend: {data['system']['backend']}  "  # type: ignore[index]
        f"(matplotvite {data['system']['matplotvite_version']})",  # type: ignore[index]
        "",
    ]
    header = f"{'Case':<42}" + "".join(f"{column:>11}" for column in columns)
    lines.append(header)
    lines.append("-" * len(header))
    for row in rows:
        stages = cast(dict[str, float], row["stages_ms"])
        cells = "".join(
            f"{stages.get(column, 0.0):>11.2f}" if column != "total_ms"
            else f"{row['total_ms']:>11.2f}"
            for column in columns
        )
        lines.append(f"{row['name']:<42}{cells}")
    lines.append("")
    lines.append("All values are milliseconds per save. `draw` includes `svg_panels` and `svg_post`.")
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0] if __doc__ else None)
    parser.add_argument("--iters", type=int, default=5, help="measured saves per case")
    parser.add_argument("--warmup", type=int, default=2, help="warmup saves per case")
    parser.add_argument("--json", type=Path, default=None, help="write the timings as JSON")
    args = parser.parse_args(argv)

    data = run_profile(iters=args.iters, warmup=args.warmup)
    print(_format_table(data))
    if args.json is not None:
        args.json.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
        print(f"\nWrote stage timings to: {args.json}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

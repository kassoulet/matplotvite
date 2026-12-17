"""One function per benchmark group.

`tools/benchmark.py` owns the matrix, the system metadata and the CLI; the
measurements themselves live here so each group can be read on its own.
"""

from __future__ import annotations

import contextlib
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import matplotvite as rs_plt
import numpy as np

try:
    import matplotlib
    matplotlib.use("Agg")
    import matplotlib.pyplot as mpl_plt
    HAS_MPL = True
except ImportError:
    HAS_MPL = False


def measure_callable(fn, iters: int = 25, warmup: int = 3) -> float:
    """Measure average execution time of a callable in milliseconds."""
    for _ in range(warmup):
        fn()
    t0 = time.perf_counter()
    for _ in range(iters):
        fn()
    return (time.perf_counter() - t0) / iters * 1000.0


def _skip(name: str, exc: Exception) -> None:
    print(f"Skipping {name}: {type(exc).__name__}: {exc}", file=sys.stderr, flush=True)


def _measure_backend(name: str, fn, iters: int) -> float | None:
    """Measure matplotvite, or return None if the active backend fails this case."""
    try:
        return measure_callable(fn, iters=iters)
    except Exception as exc:
        _skip(name, exc)
        with contextlib.suppress(Exception):
            rs_plt.close()
        return None


def scaling(results, paths, iters_fast, iters_heavy) -> None:
    p_rs_png = paths["rs_png"]
    p_mpl_png = paths["mpl_png"]
    # 1. Scaling points (100, 1k, 10k, 100k)
    scales = [
        ("100 points", 100, iters_fast),
        ("1,000 points", 1_000, iters_fast),
        ("10,000 points", 10_000, iters_fast),
        ("100,000 points", 100_000, iters_heavy),
    ]

    for label, n, iters in scales:
        x = np.linspace(0, 10, n)
        y = np.sin(x)

        def fn_rs(x=x, y=y):
            rs_plt.figure(figsize=(6.4, 4.8))
            rs_plt.plot(x, y, label="sin", color="red")
            rs_plt.title("Scaling")
            rs_plt.xlabel("x")
            rs_plt.ylabel("y")
            rs_plt.legend()
            rs_plt.savefig(p_rs_png)
            rs_plt.close()

        def fn_mpl(x=x, y=y):
            mpl_plt.figure(figsize=(6.4, 4.8))
            mpl_plt.plot(x, y, label="sin", color="red")
            mpl_plt.title("Scaling")
            mpl_plt.xlabel("x")
            mpl_plt.ylabel("y")
            mpl_plt.legend()
            mpl_plt.savefig(p_mpl_png)
            mpl_plt.close("all")

        name = f"Single Line ({label}, PNG)"
        t_rs = _measure_backend(name, fn_rs, iters)
        if t_rs is None:
            continue
        t_mpl = measure_callable(fn_mpl, iters=iters)
        results.append({
            "category": "Data Scaling",
            "name": name,
            "points": n,
            "rs_ms": round(t_rs, 2),
            "mpl_ms": round(t_mpl, 2),
            "speedup": round(t_mpl / t_rs, 1) if t_rs > 0 else 0,
        })


def multi_series(results, paths, iters_fast, iters_heavy) -> None:
    p_rs_png = paths["rs_png"]
    p_mpl_png = paths["mpl_png"]
    # 2. Multi-series (5 lines x 2,000 pts)
    x_multi = np.linspace(0, 10, 2000)
    lines = [np.sin(x_multi + i * 0.5) for i in range(5)]

    def fn_rs_multi():
        rs_plt.figure(figsize=(6.4, 4.8))
        for i, line in enumerate(lines):
            rs_plt.plot(x_multi, line, label=f"Series {i}")
        rs_plt.title("Multi-Series")
        rs_plt.legend()
        rs_plt.savefig(p_rs_png)
        rs_plt.close()

    def fn_mpl_multi():
        mpl_plt.figure(figsize=(6.4, 4.8))
        for i, line in enumerate(lines):
            mpl_plt.plot(x_multi, line, label=f"Series {i}")
        mpl_plt.title("Multi-Series")
        mpl_plt.legend()
        mpl_plt.savefig(p_mpl_png)
        mpl_plt.close("all")

    name = "Multi-Series (5 lines x 2,000 pts, PNG)"
    t_rs = _measure_backend(name, fn_rs_multi, iters_fast)
    if t_rs is None:
        return
    t_mpl = measure_callable(fn_mpl_multi, iters=iters_fast)
    results.append({
        "category": "Complex Layouts",
        "name": name,
        "points": 10_000,
        "rs_ms": round(t_rs, 2),
        "mpl_ms": round(t_mpl, 2),
        "speedup": round(t_mpl / t_rs, 1) if t_rs > 0 else 0,
    })


def subplot_grid(results, paths, iters_fast, iters_heavy) -> None:
    p_rs_png = paths["rs_png"]
    p_mpl_png = paths["mpl_png"]
    # 3. Subplots 2x2 grid
    x_sub = np.linspace(0, 10, 1000)
    y_sub = np.sin(x_sub)

    def fn_rs_sub():
        fig, axs = rs_plt.subplots(2, 2, figsize=(8.0, 6.0))
        for i in range(2):
            for j in range(2):
                axs[i, j].plot(x_sub, y_sub, color="blue")
                axs[i, j].set_title(f"Subplot {i},{j}")
        fig.savefig(p_rs_png)
        rs_plt.close()

    def fn_mpl_sub():
        fig, axs = mpl_plt.subplots(2, 2, figsize=(8.0, 6.0))
        for i in range(2):
            for j in range(2):
                axs[i, j].plot(x_sub, y_sub, color="blue")
                axs[i, j].set_title(f"Subplot {i},{j}")
        fig.savefig(p_mpl_png)
        mpl_plt.close("all")

    name = "Subplots (2x2 grid, PNG)"
    t_rs = _measure_backend(name, fn_rs_sub, iters_fast)
    if t_rs is None:
        return
    t_mpl = measure_callable(fn_mpl_sub, iters=iters_fast)
    results.append({
        "category": "Complex Layouts",
        "name": name,
        "points": 4_000,
        "rs_ms": round(t_rs, 2),
        "mpl_ms": round(t_mpl, 2),
        "speedup": round(t_mpl / t_rs, 1) if t_rs > 0 else 0,
    })


def svg_export(results, paths, iters_fast, iters_heavy) -> None:
    x_sub = np.linspace(0, 10, 1000)
    y_sub = np.sin(x_sub)
    p_rs_svg = paths["rs_svg"]
    p_mpl_svg = paths["mpl_svg"]
    # 4. SVG export
    def fn_rs_svg():
        rs_plt.figure(figsize=(6.4, 4.8))
        rs_plt.plot(x_sub, y_sub, label="sin", color="red")
        rs_plt.title("SVG Export")
        rs_plt.legend()
        rs_plt.savefig(p_rs_svg)
        rs_plt.close()

    def fn_mpl_svg():
        mpl_plt.figure(figsize=(6.4, 4.8))
        mpl_plt.plot(x_sub, y_sub, label="sin", color="red")
        mpl_plt.title("SVG Export")
        mpl_plt.legend()
        mpl_plt.savefig(p_mpl_svg)
        mpl_plt.close("all")

    name = "Vector SVG Export (1,000 pts, SVG)"
    t_rs = _measure_backend(name, fn_rs_svg, iters_fast)
    if t_rs is None:
        return
    t_mpl = measure_callable(fn_mpl_svg, iters=iters_fast)
    results.append({
        "category": "Vector Output",
        "name": name,
        "points": 1_000,
        "rs_ms": round(t_rs, 2),
        "mpl_ms": round(t_mpl, 2),
        "speedup": round(t_mpl / t_rs, 1) if t_rs > 0 else 0,
    })


def cold_startup(results, quick) -> None:
    # 5. Cold process startup & execution
    env = dict(os.environ)
    # CI installs the wheel; an inherited PYTHONPATH would shadow it with the
    # source tree, which has no compiled _core extension there.
    env.pop("PYTHONPATH", None)

    with tempfile.TemporaryDirectory() as tmp:
        out = Path(tmp) / "bench_cold.png"
        save = f"plt.savefig({str(out)!r})"
        code_rs = f"import numpy as np, matplotvite as plt; x = np.linspace(0, 10, 1000); plt.plot(x, np.sin(x)); {save}"
        code_mpl = f"import numpy as np, matplotlib; matplotlib.use('Agg'); import matplotlib.pyplot as plt; x = np.linspace(0, 10, 1000); plt.plot(x, np.sin(x)); {save}"

        def run_cold(code: str) -> float:
            t0 = time.perf_counter()
            subprocess.run([sys.executable, "-c", code], env=env, check=True, capture_output=True)
            return (time.perf_counter() - t0) * 1000.0

        name = "Cold CLI Execution (Process start + plot + save)"
        cold_iters = 3 if quick else 6
        try:
            t_cold_rs = min(run_cold(code_rs) for _ in range(cold_iters))
        except Exception as exc:
            _skip(name, exc)
            return
        t_cold_mpl = min(run_cold(code_mpl) for _ in range(cold_iters))

    results.append({
        "category": "Startup & Process",
        "name": name,
        "points": 1_000,
        "rs_ms": round(t_cold_rs, 1),
        "mpl_ms": round(t_cold_mpl, 1),
        "speedup": round(t_cold_mpl / t_cold_rs, 1) if t_cold_rs > 0 else 0,
    })


def plot_types(results, iters_fast, iters_heavy, quick) -> None:
    x_sub = np.linspace(0, 10, 1000)
    y_sub = np.sin(x_sub)
    # 6. Additional plot types
    def compare(category: str, name: str, points: int, fn_rs, fn_mpl, iters: int = iters_fast):
        t_rs = _measure_backend(name, fn_rs, iters)
        if t_rs is None:
            return
        t_mpl = measure_callable(fn_mpl, iters=iters)
        results.append({
            "category": category,
            "name": name,
            "points": points,
            "rs_ms": round(t_rs, 2),
            "mpl_ms": round(t_mpl, 2),
            "speedup": round(t_mpl / t_rs, 1) if t_rs > 0 else 0,
        })

    with tempfile.TemporaryDirectory() as tmp:
        stat_rs = os.path.join(tmp, "stat_rs.png")
        stat_mpl = os.path.join(tmp, "stat_mpl.png")
        p_rs_pdf = os.path.join(tmp, "rs.pdf")
        p_mpl_pdf = os.path.join(tmp, "mpl.pdf")

        rng = np.random.default_rng(42)
        scatter_x = rng.normal(size=5_000)
        scatter_y = 0.5 * scatter_x + rng.normal(size=5_000)

        def fn_rs_scatter():
            rs_plt.figure(figsize=(6.4, 4.8))
            rs_plt.scatter(scatter_x, scatter_y, s=8, c=scatter_x,
                           cmap="viridis", alpha=0.7)
            rs_plt.title("Scatter")
            rs_plt.savefig(stat_rs)
            rs_plt.close()

        def fn_mpl_scatter():
            mpl_plt.figure(figsize=(6.4, 4.8))
            mpl_plt.scatter(scatter_x, scatter_y, s=8, c=scatter_x,
                            cmap="viridis", alpha=0.7)
            mpl_plt.title("Scatter")
            mpl_plt.savefig(stat_mpl)
            mpl_plt.close("all")

        compare("Statistical", "Scatter (5,000 points, PNG)", 5_000,
                fn_rs_scatter, fn_mpl_scatter)

        categories = [f"item {i}" for i in range(20)]
        bar_values = rng.uniform(1.0, 10.0, len(categories))

        def fn_rs_bar():
            rs_plt.figure(figsize=(6.4, 4.8))
            rs_plt.bar(categories, bar_values, color="#4c72b0")
            rs_plt.title("Bars")
            rs_plt.savefig(stat_rs)
            rs_plt.close()

        def fn_mpl_bar():
            mpl_plt.figure(figsize=(6.4, 4.8))
            mpl_plt.bar(categories, bar_values, color="#4c72b0")
            mpl_plt.title("Bars")
            mpl_plt.savefig(stat_mpl)
            mpl_plt.close("all")

        compare("Categorical", "Bar chart (20 categories, PNG)", 20,
                fn_rs_bar, fn_mpl_bar)

        samples = rng.normal(size=5_000)

        def fn_rs_hist():
            rs_plt.figure(figsize=(6.4, 4.8))
            rs_plt.hist(samples, bins=40, density=True, color="#55a868")
            rs_plt.title("Histogram")
            rs_plt.savefig(stat_rs)
            rs_plt.close()

        def fn_mpl_hist():
            mpl_plt.figure(figsize=(6.4, 4.8))
            mpl_plt.hist(samples, bins=40, density=True, color="#55a868")
            mpl_plt.title("Histogram")
            mpl_plt.savefig(stat_mpl)
            mpl_plt.close("all")

        compare("Statistical", "Histogram (5,000 samples, PNG)", 5_000,
                fn_rs_hist, fn_mpl_hist)

        groups = [rng.normal(i * 0.4, 1.0, 200) for i in range(5)]

        def fn_rs_box():
            rs_plt.figure(figsize=(6.4, 4.8))
            rs_plt.boxplot(groups, patch_artist=True)
            rs_plt.title("Box plots")
            rs_plt.savefig(stat_rs)
            rs_plt.close()

        def fn_mpl_box():
            mpl_plt.figure(figsize=(6.4, 4.8))
            mpl_plt.boxplot(groups, patch_artist=True)
            mpl_plt.title("Box plots")
            mpl_plt.savefig(stat_mpl)
            mpl_plt.close("all")

        compare("Statistical", "Box plots (5 groups, PNG)", 1_000,
                fn_rs_box, fn_mpl_box)

        def fn_rs_violin():
            rs_plt.figure(figsize=(6.4, 4.8))
            rs_plt.violinplot(groups, showmeans=True, showmedians=True)
            rs_plt.title("Violin plots")
            rs_plt.savefig(stat_rs)
            rs_plt.close()

        def fn_mpl_violin():
            mpl_plt.figure(figsize=(6.4, 4.8))
            mpl_plt.violinplot(groups, showmeans=True, showmedians=True)
            mpl_plt.title("Violin plots")
            mpl_plt.savefig(stat_mpl)
            mpl_plt.close("all")

        compare("Statistical", "Violin plots (5 groups, PNG)", 1_000,
                fn_rs_violin, fn_mpl_violin)

        grid_axis = np.linspace(-3, 3, 160)
        grid_z = np.exp(-(grid_axis[None, :] ** 2 + grid_axis[:, None] ** 2))
        grid_x, grid_y = np.meshgrid(grid_axis, grid_axis)

        def fn_rs_contour():
            rs_plt.figure(figsize=(6.4, 4.8))
            rs_plt.contourf(grid_axis, grid_axis, grid_z, levels=12,
                            cmap="viridis")
            rs_plt.title("Contours")
            rs_plt.savefig(stat_rs)
            rs_plt.close()

        def fn_mpl_contour():
            mpl_plt.figure(figsize=(6.4, 4.8))
            mpl_plt.contourf(grid_axis, grid_axis, grid_z, levels=12,
                             cmap="viridis")
            mpl_plt.title("Contours")
            mpl_plt.savefig(stat_mpl)
            mpl_plt.close("all")

        compare("Gridded", "Filled contours (160x160, PNG)", 25_600,
                fn_rs_contour, fn_mpl_contour)

        image_z = np.sin(grid_x * 2.0) * np.cos(grid_y * 1.5)

        def fn_rs_image():
            rs_plt.figure(figsize=(6.4, 4.8))
            rs_plt.imshow(image_z, cmap="magma", aspect="auto")
            rs_plt.title("Image")
            rs_plt.savefig(stat_rs)
            rs_plt.close()

        def fn_mpl_image():
            mpl_plt.figure(figsize=(6.4, 4.8))
            mpl_plt.imshow(image_z, cmap="magma", aspect="auto")
            mpl_plt.title("Image")
            mpl_plt.savefig(stat_mpl)
            mpl_plt.close("all")

        compare("Gridded", "Image heatmap (160x160, PNG)", 25_600,
                fn_rs_image, fn_mpl_image)

        def fn_rs_mesh():
            rs_plt.figure(figsize=(6.4, 4.8))
            rs_plt.pcolormesh(grid_axis, grid_axis, image_z, cmap="magma")
            rs_plt.title("Quad mesh")
            rs_plt.savefig(stat_rs)
            rs_plt.close()

        def fn_mpl_mesh():
            mpl_plt.figure(figsize=(6.4, 4.8))
            mpl_plt.pcolormesh(grid_axis, grid_axis, image_z, cmap="magma")
            mpl_plt.title("Quad mesh")
            mpl_plt.savefig(stat_mpl)
            mpl_plt.close("all")

        compare("Gridded", "Quad mesh (160x160, PNG)", 25_600,
                fn_rs_mesh, fn_mpl_mesh)

        def fn_rs_hist2d():
            rs_plt.figure(figsize=(6.4, 4.8))
            rs_plt.hist2d(scatter_x, scatter_y, bins=32, cmap="viridis")
            rs_plt.title("2-D histogram")
            rs_plt.savefig(stat_rs)
            rs_plt.close()

        def fn_mpl_hist2d():
            mpl_plt.figure(figsize=(6.4, 4.8))
            mpl_plt.hist2d(scatter_x, scatter_y, bins=32, cmap="viridis")
            mpl_plt.title("2-D histogram")
            mpl_plt.savefig(stat_mpl)
            mpl_plt.close("all")

        compare("Gridded", "2-D histogram (5,000 points, PNG)", 5_000,
                fn_rs_hist2d, fn_mpl_hist2d)

        def fn_rs_hexbin():
            rs_plt.figure(figsize=(6.4, 4.8))
            rs_plt.hexbin(scatter_x, scatter_y, gridsize=30, cmap="magma")
            rs_plt.title("Hexagonal bins")
            rs_plt.savefig(stat_rs)
            rs_plt.close()

        def fn_mpl_hexbin():
            mpl_plt.figure(figsize=(6.4, 4.8))
            mpl_plt.hexbin(scatter_x, scatter_y, gridsize=30, cmap="magma")
            mpl_plt.title("Hexagonal bins")
            mpl_plt.savefig(stat_mpl)
            mpl_plt.close("all")

        compare("Gridded", "Hexagonal bins (5,000 points, PNG)", 5_000,
                fn_rs_hexbin, fn_mpl_hexbin)

        quiver_axis = np.linspace(-2, 2, 24)
        quiver_x, quiver_y = np.meshgrid(quiver_axis, quiver_axis)

        def fn_rs_quiver():
            rs_plt.figure(figsize=(6.4, 4.8))
            rs_plt.quiver(quiver_x, quiver_y, -quiver_y, quiver_x,
                          color="#1f77b4")
            rs_plt.axis("equal")
            rs_plt.title("Vector field")
            rs_plt.savefig(stat_rs)
            rs_plt.close()

        def fn_mpl_quiver():
            mpl_plt.figure(figsize=(6.4, 4.8))
            mpl_plt.quiver(quiver_x, quiver_y, -quiver_y, quiver_x,
                           color="#1f77b4")
            mpl_plt.axis("equal")
            mpl_plt.title("Vector field")
            mpl_plt.savefig(stat_mpl)
            mpl_plt.close("all")

        compare("Gridded", "Vector field (24x24, PNG)", 576,
                fn_rs_quiver, fn_mpl_quiver)

        from datetime import datetime, timedelta
        dates = [datetime(2024, 1, 1) + timedelta(days=i) for i in range(365)]
        daily = np.cumsum(rng.normal(0.0, 0.5, len(dates)))

        def fn_rs_dates():
            rs_plt.figure(figsize=(6.4, 4.8))
            rs_plt.plot(dates, daily, color="#4c72b0")
            rs_plt.title("Daily values")
            rs_plt.savefig(stat_rs)
            rs_plt.close()

        def fn_mpl_dates():
            mpl_plt.figure(figsize=(6.4, 4.8))
            mpl_plt.plot(dates, daily, color="#4c72b0")
            mpl_plt.title("Daily values")
            mpl_plt.savefig(stat_mpl)
            mpl_plt.close("all")

        compare("Data types", "Datetime axis (365 points, PNG)", 365,
                fn_rs_dates, fn_mpl_dates)

        def fn_rs_pdf():
            rs_plt.figure(figsize=(6.4, 4.8))
            rs_plt.plot(x_sub, y_sub, color="#c44e52")
            rs_plt.title("PDF export")
            rs_plt.savefig(p_rs_pdf)
            rs_plt.close()

        def fn_mpl_pdf():
            mpl_plt.figure(figsize=(6.4, 4.8))
            mpl_plt.plot(x_sub, y_sub, color="#c44e52")
            mpl_plt.title("PDF export")
            mpl_plt.savefig(p_mpl_pdf)
            mpl_plt.close("all")

        compare("Vector Output", "Vector PDF Export (1,000 pts, PDF)", 1_000,
                fn_rs_pdf, fn_mpl_pdf)

        # Dense lines stress the vector writer; filled bands stress the
        # rasteriser, so each gets its own scaling point.
        big_x = np.linspace(0, 10, 100_000)
        big_y = np.sin(big_x)
        big_rs_svg = os.path.join(tmp, "big_rs.svg")
        big_mpl_svg = os.path.join(tmp, "big_mpl.svg")

        def fn_rs_big_svg():
            rs_plt.figure(figsize=(6.4, 4.8))
            rs_plt.plot(big_x, big_y)
            rs_plt.savefig(big_rs_svg)
            rs_plt.close()

        def fn_mpl_big_svg():
            mpl_plt.figure(figsize=(6.4, 4.8))
            mpl_plt.plot(big_x, big_y)
            mpl_plt.savefig(big_mpl_svg)
            mpl_plt.close("all")

        compare("Vector Output", "Single Line (100,000 points, SVG)", 100_000,
                fn_rs_big_svg, fn_mpl_big_svg, iters=iters_heavy)

        def fn_rs_contour_lines():
            rs_plt.figure(figsize=(6.4, 4.8))
            rs_plt.contour(grid_axis, grid_axis, grid_z, levels=12,
                           cmap="viridis")
            rs_plt.title("Contour lines")
            rs_plt.savefig(stat_rs)
            rs_plt.close()

        def fn_mpl_contour_lines():
            mpl_plt.figure(figsize=(6.4, 4.8))
            mpl_plt.contour(grid_axis, grid_axis, grid_z, levels=12,
                            cmap="viridis")
            mpl_plt.title("Contour lines")
            mpl_plt.savefig(stat_mpl)
            mpl_plt.close("all")

        compare("Gridded", "Contour lines (160x160, 12 levels, PNG)", 25_600,
                fn_rs_contour_lines, fn_mpl_contour_lines)

        scatter_big_x = rng.normal(size=50_000)
        scatter_big_y = 0.5 * scatter_big_x + rng.normal(size=50_000)

        def fn_rs_scatter_big():
            rs_plt.figure(figsize=(6.4, 4.8))
            rs_plt.scatter(scatter_big_x, scatter_big_y, s=4, alpha=0.6)
            rs_plt.savefig(stat_rs)
            rs_plt.close()

        def fn_mpl_scatter_big():
            mpl_plt.figure(figsize=(6.4, 4.8))
            mpl_plt.scatter(scatter_big_x, scatter_big_y, s=4, alpha=0.6)
            mpl_plt.savefig(stat_mpl)
            mpl_plt.close("all")

        compare("Statistical", "Scatter (50,000 points, PNG)", 50_000,
                fn_rs_scatter_big, fn_mpl_scatter_big, iters=iters_heavy)

        # Scaling sweeps: the speedup shrinks as the point count grows, so
        # track each size separately and watch the large ones.
        iters_huge = 2 if quick else 3
        for n, label in ((1_000, "1,000"), (10_000, "10,000"),
                         (100_000, "100,000"), (1_000_000, "1,000,000")):
            sx = rng.normal(size=n)
            sy = 0.5 * sx + rng.normal(size=n)

            def fn_rs_sc(sx=sx, sy=sy):
                rs_plt.figure(figsize=(6.4, 4.8))
                rs_plt.scatter(sx, sy, s=4, alpha=0.6)
                rs_plt.savefig(stat_rs)
                rs_plt.close()

            def fn_mpl_sc(sx=sx, sy=sy):
                mpl_plt.figure(figsize=(6.4, 4.8))
                mpl_plt.scatter(sx, sy, s=4, alpha=0.6)
                mpl_plt.savefig(stat_mpl)
                mpl_plt.close("all")

            compare("Data Scaling", f"Scatter ({label} points, PNG)", n, fn_rs_sc, fn_mpl_sc,
                    iters=iters_fast if n <= 10_000 else iters_huge)

            hx = rng.normal(size=n)

            def fn_rs_hist(hx=hx):
                rs_plt.figure(figsize=(6.4, 4.8))
                rs_plt.hist(hx, bins=50)
                rs_plt.savefig(stat_rs)
                rs_plt.close()

            def fn_mpl_hist(hx=hx):
                mpl_plt.figure(figsize=(6.4, 4.8))
                mpl_plt.hist(hx, bins=50)
                mpl_plt.savefig(stat_mpl)
                mpl_plt.close("all")

            compare("Data Scaling", f"Histogram ({label} samples, PNG)", n, fn_rs_hist, fn_mpl_hist,
                    iters=iters_fast if n <= 10_000 else iters_huge)

        line_x = np.linspace(0, 10, 1_000_000)
        line_y = np.sin(line_x * 30) + 0.1 * rng.normal(size=1_000_000)

        def fn_rs_line_huge():
            rs_plt.figure(figsize=(6.4, 4.8))
            rs_plt.plot(line_x, line_y)
            rs_plt.savefig(stat_rs)
            rs_plt.close()

        def fn_mpl_line_huge():
            mpl_plt.figure(figsize=(6.4, 4.8))
            mpl_plt.plot(line_x, line_y)
            mpl_plt.savefig(stat_mpl)
            mpl_plt.close("all")

        compare("Data Scaling", "Noisy Line (1,000,000 points, PNG)", 1_000_000,
                fn_rs_line_huge, fn_mpl_line_huge, iters=iters_huge)

        cached_rs = os.path.join(tmp, "cached_rs.png")
        cached_mpl = os.path.join(tmp, "cached_mpl.png")
        rs_fig = rs_plt.figure(figsize=(6.4, 4.8))
        rs_plt.plot(x_sub, y_sub, label="sin")
        rs_plt.legend()
        rs_fig.savefig(cached_rs)
        mpl_fig = mpl_plt.figure(figsize=(6.4, 4.8))
        mpl_plt.plot(x_sub, y_sub, label="sin")
        mpl_plt.legend()
        mpl_fig.savefig(cached_mpl)

        name = "Repeated savefig (unchanged figure, PNG)"
        t_rs = _measure_backend(name, lambda: rs_fig.savefig(cached_rs), iters_fast)
        if t_rs is None:
            mpl_plt.close("all")
            return
        t_mpl = measure_callable(lambda: mpl_fig.savefig(cached_mpl), iters=iters_fast)
        mpl_plt.close("all")
        results.append({
            "category": "Repeated Output",
            "name": name,
            "points": 1_000,
            "rs_ms": round(t_rs, 2),
            "mpl_ms": round(t_mpl, 2),
            "speedup": round(t_mpl / t_rs, 1) if t_rs > 0 else 0,
        })

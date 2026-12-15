"""Python extension checks that run with the plotters and ruviz backends.

CI builds the extension with ``ruviz`` enabled and runs this file with
``MATPLOTVITE_TEST_BACKEND=ruviz`` so a fallback to plotters fails the job.
"""

import os
import re

import matplotvite as plt
import numpy as np
from png_utils import decode_png_rgba

EXPECTED_BACKEND = os.environ.get("MATPLOTVITE_TEST_BACKEND")

_COLORS = {
    "red": (255, 0, 0),
    "lime": (0, 255, 0),
    "blue": (0, 0, 255),
    "green": (0, 128, 0),
    "orange": (255, 165, 0),
    "purple": (128, 0, 128),
}


def _has_color(svg: str, name: str) -> bool:
    red, green, blue = _COLORS[name]
    upper = svg.upper()
    hex_color = f"#{red:02X}{green:02X}{blue:02X}"
    return hex_color in upper or f"rgb({red},{green},{blue})" in svg


def _backend_from_svg(svg: str) -> str:
    # ruviz prefixes its clip ids per panel; plotters writes no clip paths.
    return "ruviz" if re.search(r'<clipPath id="p0-', svg) else "plotters"


def _sample_svg() -> str:
    fig, ax = plt.subplots(figsize=(4, 3), dpi=100)
    try:
        ax.plot([0, 1, 2], [0, 1, 4], color="red", label="curve")
        ax.set_title("sample")
        ax.legend()
        return fig.savefig(format="svg").decode()
    finally:
        plt.close(fig)


def test_built_backend_matches_requested_backend():
    backend = _backend_from_svg(_sample_svg())
    if EXPECTED_BACKEND:
        assert backend == EXPECTED_BACKEND
    else:
        assert backend in {"plotters", "ruviz"}


def test_python_extension_renders_every_format():
    fig = plt.figure((4, 3), dpi=100)
    try:
        plt.plot([0, 1, 2], [0, 1, 4], color="red", label="curve")
        plt.scatter([0, 1, 2], [1, 2, 3], c=["blue", "green", "orange"],
                   s=[25, 60, 100])
        plt.title("formats")
        plt.legend()

        png = fig.savefig(format="png")
        assert png[:8] == b"\x89PNG\r\n\x1a\n"
        width, height, rows = decode_png_rgba(png)
        assert (width, height) == (400, 300)
        assert any(min(row[i:i + 3]) < 200
                   for row in rows for i in range(0, len(row), 4))

        svg = fig.savefig(format="svg").decode()
        assert svg.startswith("<svg") and "</svg>" in svg and "formats" in svg
        for color in ("red", "blue", "green", "orange"):
            assert _has_color(svg, color)

        pdf = fig.savefig(format="pdf")
        assert pdf.startswith(b"%PDF-") and pdf.rstrip().endswith(b"%%EOF")

        webp = fig.savefig(format="webp")
        assert webp[:4] == b"RIFF" and webp[8:12] == b"WEBP"

        eps = fig.savefig(format="eps")
        assert eps.startswith(b"%!PS-Adobe-3.0 EPSF-3.0")
    finally:
        plt.close(fig)


def test_steps_markers_ticks_and_quiver_render():
    fig, ax = plt.subplots(figsize=(5, 4), dpi=100)
    try:
        ax.plot([0, 1, 2, 3], [0, 1, 0, 1], drawstyle="steps-post",
                color="red", label="step")
        ax.plot([0, 1], [0.5, 0.5], linestyle="none", marker="o",
                mfc="lime", mec="black", label="dots")
        ax.scatter([0, 1, 2], [2, 3, 4], c=["blue", "green", "orange"],
                   s=[25, 60, 100])
        ax.set_xticks([0, 1, 2])
        ax.set_xticklabels(["zero", "one", "two"])
        ax.quiver([0], [0], [1], [1], color="purple")
        ax.legend()

        svg = fig.savefig(format="svg").decode()
        for label in ("zero", "one", "two", "step", "dots"):
            assert label in svg
        for color in ("red", "lime", "blue", "green", "orange", "purple"):
            assert _has_color(svg, color)

        width, height, _ = decode_png_rgba(fig.savefig(format="png"))
        assert (width, height) == (500, 400)
    finally:
        plt.close(fig)


def test_subplots_keep_unique_svg_ids_and_expected_size():
    fig, (left, right) = plt.subplots(1, 2, figsize=(6, 3), dpi=100)
    try:
        left.plot([0, 1, 2], [0, 1, 4], color="red")
        right.plot([0, 1, 2], [4, 1, 0], color="blue")

        svg = fig.savefig(format="svg").decode()
        ids = re.findall(r'id="([^"]+)"', svg)
        assert len(ids) == len(set(ids))
        assert _has_color(svg, "red") and _has_color(svg, "blue")

        width, height, _ = decode_png_rgba(fig.savefig(format="png"))
        assert (width, height) == (600, 300)
    finally:
        plt.close(fig)


def test_legend_lists_bands_patches_and_collections():
    for figure_legend in (False, True):
        fig, ax = plt.subplots(figsize=(5, 4), dpi=100)
        try:
            ax.fill_between([0, 1], [0, 1], [1, 2], label="band")
            ax.add_patch(plt.Rectangle((0, 0), 0.2, 0.2, facecolor="green",
                                       label="patch"))
            ax.add_collection(
                plt.mcollections.LineCollection([[(0, 0), (1, 1)]], label="coll")
            )
            ax.plot([0, 1], [0, 1], label="line")
            if figure_legend:
                fig.legend()
            else:
                ax.legend()

            svg = fig.savefig(format="svg").decode()
            positions = []
            for label in ("band", "patch", "coll", "line"):
                match = re.search(rf">\s*{label}\s*<", svg)
                assert match is not None, label
                positions.append(match.start())
            assert positions == sorted(positions)
            assert _has_color(svg, "green")
        finally:
            plt.close(fig)


def test_logit_and_asinh_scales_render():
    for scale, kwargs, ys, limits in (
        ("logit", {}, [0.02, 0.5, 0.98], (1e-5, 1 - 1e-5)),
        ("asinh", {"linear_width": 0.5}, [-100, 0, 100], (-100, 100)),
    ):
        fig, ax = plt.subplots(figsize=(4, 3), dpi=100)
        try:
            ax.plot([0, 1, 2], ys, color="red")
            ax.set_yscale(scale, **kwargs)
            ax.set_ylim(*limits)
            svg = fig.savefig(format="svg").decode()
            assert _has_color(svg, "red")
            assert "<polyline" in svg
            if scale == "logit":
                assert "1/2" in svg
            width, height, _ = decode_png_rgba(fig.savefig(format="png"))
            assert (width, height) == (400, 300)
        finally:
            plt.close(fig)


def test_logit_and_asinh_contours_keep_colorbar():
    for scale, kwargs, limits, low, high in (
        ("logit", {}, (1e-5, 1 - 1e-5), 0.1, 0.8),
        ("asinh", {"linear_width": 0.5}, (-100, 100), -50.0, 100.0),
    ):
        for filled in (False, True):
            fig, ax = plt.subplots(figsize=(4, 3), dpi=100)
            try:
                coords = np.linspace(low, high, 5)
                z = np.array([
                    [0, 1, 0, 1, 0],
                    [1, 0, 1, 0, 1],
                    [0, 1, 0, 1, 0],
                    [1, 0, 1, 0, 1],
                    [0, 1, 0, 1, 0],
                ], dtype=float)
                draw = ax.contourf if filled else ax.contour
                draw(coords, coords, z, levels=[0.25, 0.75], cmap="viridis")
                ax.set_xscale(scale, **kwargs)
                ax.set_yscale(scale, **kwargs)
                ax.set_xlim(*limits)
                ax.set_ylim(*limits)
                fig.colorbar(label="height")

                svg = fig.savefig(format="svg").decode()
                assert re.search(r">\s*height\s*<", svg), (
                    f"{scale} filled={filled} should draw the colorbar label"
                )
                if filled:
                    assert "<polygon" in svg, f"{scale} should draw filled contours"
                else:
                    assert "<polyline" in svg, f"{scale} should draw contour lines"
            finally:
                plt.close(fig)


def test_two_logit_contours_draw_one_panel_colorbar():
    fig, ax = plt.subplots(figsize=(4, 3), dpi=100)
    try:
        coords = np.linspace(0.1, 0.8, 5)
        z = np.array([
            [0, 1, 0, 1, 0],
            [1, 0, 1, 0, 1],
            [0, 1, 0, 1, 0],
            [1, 0, 1, 0, 1],
            [0, 1, 0, 1, 0],
        ], dtype=float)
        first = ax.contourf(coords, coords, z, levels=[0.25, 0.75], cmap="viridis")
        ax.contourf(coords, coords, z * 20 + 25, levels=[30, 40], cmap="magma")
        ax.set_xscale("logit")
        ax.set_yscale("logit")
        ax.set_xlim(1e-5, 1 - 1e-5)
        ax.set_ylim(1e-5, 1 - 1e-5)
        fig.colorbar(first, label="height")

        svg = fig.savefig(format="svg").decode()
        texts = [
            text.strip()
            for text in re.findall(r"<text[^>]*>([^<]*)</text>", svg)
        ]
        assert texts.count("height") == 1
        for tick in ("0.3", "0.4", "0.5", "0.6", "0.7"):
            assert texts.count(tick) == 1, (
                f"colorbar tick {tick} should appear once"
            )
        assert not any(
            text.startswith(("30", "35", "40")) for text in texts
        ), "second contour range should not label the colorbar"
        assert "<polygon" in svg
    finally:
        plt.close(fig)


def test_scatter_colorbar_uses_panel_range():
    fig, ax = plt.subplots(figsize=(4, 3), dpi=100)
    try:
        sc = ax.scatter(
            [1, 3, 7, 9],
            [1, 5, 3, 9],
            c=np.array([0.25, 0.25, 0.75, 0.75]),
            cmap="viridis",
        )
        ax.set_xlim(0, 10)
        ax.set_ylim(0, 10)
        fig.colorbar(sc, label="level")

        svg = fig.savefig(format="svg").decode()
        texts = [
            text.strip()
            for text in re.findall(r"<text[^>]*>([^<]*)</text>", svg)
        ]
        assert texts.count("level") == 1
        for tick in ("0.3", "0.4", "0.5", "0.6", "0.7"):
            assert texts.count(tick) == 1, (
                f"scatter colorbar tick {tick} should appear once"
            )
    finally:
        plt.close(fig)


def test_two_native_contours_draw_one_panel_colorbar():
    fig, ax = plt.subplots(figsize=(4, 3), dpi=100)
    try:
        coords = np.linspace(1, 8, 5)
        z = np.array([
            [0, 1, 0, 1, 0],
            [1, 0, 1, 0, 1],
            [0, 1, 0, 1, 0],
            [1, 0, 1, 0, 1],
            [0, 1, 0, 1, 0],
        ], dtype=float)
        first = ax.contourf(coords, coords, z, levels=[0.25, 0.75], cmap="viridis")
        ax.contourf(coords, coords, z * 20 + 25, levels=[30, 40], cmap="magma")
        ax.set_xlim(0, 10)
        ax.set_ylim(0, 10)
        fig.colorbar(first, label="height")

        svg = fig.savefig(format="svg").decode()
        texts = [
            text.strip()
            for text in re.findall(r"<text[^>]*>([^<]*)</text>", svg)
        ]
        assert texts.count("height") == 1
        for tick in ("0.3", "0.4", "0.5", "0.6", "0.7"):
            assert texts.count(tick) == 1, (
                f"native contour colorbar tick {tick} should appear once"
            )
        assert not any(
            text.startswith(("30", "35", "40")) for text in texts
        ), "second contour range should not label the colorbar"
    finally:
        plt.close(fig)


def test_horizontal_log_colorbar_options():
    fig, ax = plt.subplots(figsize=(4, 3), dpi=100)
    try:
        coords = np.linspace(0.1, 0.8, 5)
        z = np.array([
            [0, 1, 0, 1, 0],
            [1, 0, 1, 0, 1],
            [0, 1, 0, 1, 0],
            [1, 0, 1, 0, 1],
            [0, 1, 0, 1, 0],
        ], dtype=float)
        first = ax.contourf(coords, coords, z, levels=[1, 1000], cmap="viridis")
        cb = fig.colorbar(first, orientation="horizontal", label="level")
        cb.ax.set_xscale("log")
        cb.ax.set_xlim(20, 90)

        svg = fig.savefig(format="svg").decode()
        texts = [
            text.strip()
            for text in re.findall(r"<text[^>]*>([^<]*)</text>", svg)
        ]
        assert texts.count("level") == 1
        assert texts.count("25.1189") == 1
        assert texts.count("79.4328") == 1
        label = re.search(r"<text[^>]*>\s*level\s*</text>", svg)
        assert label is not None
        assert "rotate(" not in label.group(0)
    finally:
        plt.close(fig)


def test_high_dpi_png_size_and_custom_ticks():
    fig, ax = plt.subplots(figsize=(4, 3), dpi=300)
    try:
        ax.plot([0, 1], [0, 1], color="red")
        ax.set_xticks([0, 1])
        ax.set_xticklabels(["start", "end"])

        svg = fig.savefig(format="svg").decode()
        assert "start" in svg and "end" in svg

        width, height, _ = decode_png_rgba(fig.savefig(format="png"))
        assert (width, height) == (1200, 900)
    finally:
        plt.close(fig)

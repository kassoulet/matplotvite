"""Python extension checks that run with the plotters and ruviz backends.

CI builds the extension with ``ruviz`` enabled and runs this file with
``MATPLOTVITE_TEST_BACKEND=ruviz`` so a fallback to plotters fails the job.
"""

import base64
import json
import os
import re
from pathlib import Path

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


def test_active_backend_matches_requested_backend():
    backend = plt.backend_name()
    assert backend in {"plotters", "ruviz"}
    if EXPECTED_BACKEND:
        assert backend == EXPECTED_BACKEND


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


def test_logit_and_asinh_filled_contours_keep_lines():
    for scale, kwargs, limits, low, high in (
        ("logit", {}, (1e-5, 1 - 1e-5), 0.1, 0.8),
        ("asinh", {"linear_width": 0.5}, (-100, 100), -50.0, 100.0),
    ):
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
            ax.contourf(coords, coords, z, levels=[0.25, 0.75], cmap="viridis")
            ax.set_xscale(scale, **kwargs)
            ax.set_yscale(scale, **kwargs)
            ax.set_xlim(*limits)
            ax.set_ylim(*limits)
            svg = fig.savefig(format="svg").decode()
        finally:
            plt.close(fig)

        assert "<polygon" in svg, f"{scale} should draw filled contours"
        if plt.backend_name() == "ruviz":
            polylines = re.findall(r"<polyline[^>]*>", svg)
            assert polylines, f"{scale} filled contours should keep contour lines"
            strokes = {
                match.group(1).upper()
                for line in polylines
                if (match := re.search(r'stroke="([^"]+)"', line))
            }
            assert {"#440154", "#FDE725"} <= strokes, (
                f"{scale} contour lines should use the level colours"
            )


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


def test_marker_shapes_use_matplotlib_geometry():
    fig, ax = plt.subplots(figsize=(4, 3), dpi=100)
    try:
        markers = [("*", 10), ("P", 12), ("p", 5), ("<", 3), ("8", 8)]
        for index, (marker, _) in enumerate(markers):
            ax.plot([index], [0], linestyle="none", marker=marker,
                    markersize=10, color="red")
        svg = fig.savefig(format="svg").decode()
    finally:
        plt.close(fig)

    counts = []
    for tag in re.findall(r"<polygon[^>]*>", svg):
        if 'fill="#FF0000"' not in tag:
            continue
        points = re.search(r'points="([^"]+)"', tag)
        assert points is not None
        counts.append(len(points.group(1).split()))
    assert sorted(counts) == sorted(vertices for _, vertices in markers)


def test_translucent_fills_keep_alpha():
    fig, ax = plt.subplots(figsize=(4, 3), dpi=100)
    try:
        ax.fill_between([0, 1, 2], [0, 1, 2], [1, 2, 3],
                        color="red", alpha=0.3)
        ax.fill([0.2, 0.8, 0.5], [0.2, 0.2, 0.8],
                color="blue", alpha=0.4)
        svg = fig.savefig(format="svg").decode()
    finally:
        plt.close(fig)

    def fill_alpha(color):
        tags = [tag for tag in re.findall(r"<polygon[^>]*>", svg)
                if f'fill="{color}"' in tag]
        assert tags, color
        match = (re.search(r'fill-opacity="([0-9.]+)"', tags[0])
                 or re.search(r'\sopacity="([0-9.]+)"', tags[0]))
        assert match is not None
        return float(match.group(1))

    assert abs(fill_alpha("#FF0000") - 0.3) < 0.01
    assert abs(fill_alpha("#0000FF") - 0.4) < 0.01


def test_legend_best_avoids_data():
    def legend_x(loc):
        fig, ax = plt.subplots(figsize=(4, 3), dpi=100)
        try:
            ax.plot([2.2, 2.4, 2.6, 2.8], [8.8, 9.0, 9.2, 9.4],
                    label="data")
            ax.set_xlim(0, 3)
            ax.set_ylim(0, 10)
            ax.legend(loc=loc)
            svg = fig.savefig(format="svg").decode()
        finally:
            plt.close(fig)
        match = re.search(
            r'<text[^>]*>\s*(?:<tspan[^>]*>)?\s*data\s*(?:</tspan>)?\s*</text>',
            svg,
        )
        assert match is not None
        x = re.search(r'\sx="([0-9.]+)"', match.group(0))
        assert x is not None
        return float(x.group(1))

    assert legend_x("best") < 200.0
    assert legend_x("upper right") > 200.0


def test_imshow_alpha_keeps_opacity():
    fig, ax = plt.subplots(figsize=(4, 3), dpi=100)
    try:
        values = np.linspace(0, 1, 64).reshape(8, 8)
        ax.imshow(values, cmap="viridis", alpha=0.5)
        svg = fig.savefig(format="svg").decode()
    finally:
        plt.close(fig)

    if plt.backend_name() != "ruviz":
        return
    cells = [
        tag for tag in re.findall(r"<rect[^>]*>", svg)
        if 'fill="rgba(' in tag
    ]
    assert cells, "ruviz should draw translucent heatmap cells"
    for tag in cells:
        rgba = tag.split('fill="rgba(', 1)[1].split(")", 1)[0]
        alpha = float(rgba.rsplit(",", 1)[1])
        assert abs(alpha - 0.5) < 0.01, tag


def test_large_imshow_uses_embedded_image():
    size = 160
    values = (np.arange(size * size) % 7).reshape(size, size)
    fig, ax = plt.subplots(figsize=(4, 3), dpi=100)
    try:
        ax.imshow(values, cmap="viridis")
        svg = fig.savefig(format="svg").decode()
    finally:
        plt.close(fig)

    assert "<image" in svg
    assert len(svg) < 200_000
    if plt.backend_name() == "ruviz":
        assert len(re.findall(r"<rect[^>]*>", svg)) < 20


def test_heatmap_threshold_uses_cells_up_to_128_by_128():
    if plt.backend_name() != "ruviz":
        return

    def render(height, width):
        values = (np.arange(height * width) % 7).reshape(height, width)
        return _render_svg(
            lambda ax: ax.imshow(values, cmap="viridis", interpolation="nearest")
        )

    at_threshold = render(128, 128)
    assert not re.findall(r"<image[^>]*>", at_threshold)
    assert len(re.findall(r"<rect[^>]*>", at_threshold)) >= 128 * 128

    above_threshold = render(129, 128)
    assert len(re.findall(r"<image[^>]*>", above_threshold)) == 1
    assert len(re.findall(r"<rect[^>]*>", above_threshold)) < 20


def test_small_imshow_cells_do_not_leave_a_seam():
    if plt.backend_name() != "ruviz":
        return

    fig, ax = plt.subplots(figsize=(4, 3), dpi=100)
    try:
        ax.imshow(np.array([[0.0, 1.0]]), cmap="gray", interpolation="nearest")
        svg = fig.savefig(format="svg").decode()
        png = fig.savefig(format="png")
    finally:
        plt.close(fig)

    # Each cell must switch off anti-aliasing, or the half-covered boundary
    # pixel shows the white background as a pale line.
    cells = [
        tag
        for tag in re.findall(r"<rect[^>]*>", svg)
        if 'fill="#' in tag and "opacity=" not in tag and "stroke=" not in tag
    ]
    assert len(cells) == 2, cells
    for tag in cells:
        assert 'shape-rendering="crispEdges"' in tag, tag

    clip = re.search(
        r'<clipPath[^>]*>\s*<rect x="([0-9.]+)" y="([0-9.]+)" '
        r'width="([0-9.]+)" height="([0-9.]+)"',
        svg,
    )
    assert clip, svg[:400]
    left, _, area_width, _ = (float(value) for value in clip.groups())

    width, height, rows = decode_png_rgba(png)
    middle = rows[height // 2]
    blended = []
    for x in range(int(left) + 2, int(left + area_width) - 2):
        r, g, b, _alpha = middle[4 * x:4 * x + 4]
        if 0 < r < 255:
            blended.append((x, r, g, b))
    assert not blended, blended[:5]


def test_contour_color_and_linewidth_overrides():
    coords = np.linspace(0.0, 1.0, 5)
    z = np.array([
        [0, 1, 0, 1, 0],
        [1, 0, 1, 0, 1],
        [0, 1, 0, 1, 0],
        [1, 0, 1, 0, 1],
        [0, 1, 0, 1, 0],
    ], dtype=float)
    fig, ax = plt.subplots(figsize=(4, 3), dpi=100)
    try:
        ax.contour(coords, coords, z, levels=[0.25, 0.75],
                   colors=["red", "blue"], linewidths=[2, 4])
        svg = fig.savefig(format="svg").decode()
    finally:
        plt.close(fig)

    scale = 100.0 / 72.0 if plt.backend_name() == "ruviz" else 1.0
    polylines = re.findall(r"<polyline[^>]*>", svg)
    for color, width in (("#FF0000", 2.0), ("#0000FF", 4.0)):
        tags = [tag for tag in polylines if f'stroke="{color}"' in tag]
        assert tags, color
        for tag in tags:
            match = re.search(r'stroke-width="([0-9.]+)"', tag)
            assert match is not None
            assert abs(float(match.group(1)) - width * scale) < 0.05

    fig, ax = plt.subplots(figsize=(4, 3), dpi=100)
    try:
        ax.contourf(coords, coords, z, levels=[0.25, 0.5, 0.75],
                    colors=["red", "blue"])
        svg = fig.savefig(format="svg").decode()
    finally:
        plt.close(fig)
    polygons = re.findall(r"<polygon[^>]*>", svg)
    for color in ("#FF0000", "#0000FF"):
        assert any(f'fill="{color}"' in tag for tag in polygons), color


GEOMETRY_TOLERANCE = 0.01
_PLOTTERS_GEOMETRY = json.loads(
    Path(__file__).with_name("ruviz_plotters_geometry.json").read_text(encoding="utf-8")
)


def _attr(tag, name):
    match = re.search(rf'\s{name}="([^"]+)"', tag)
    assert match is not None, tag
    return float(match.group(1))


def _plot_area(svg):
    clip = re.search(
        r'<clipPath[^>]*>\s*<rect x="([0-9.]+)" y="([0-9.]+)" '
        r'width="([0-9.]+)" height="([0-9.]+)"',
        svg,
    )
    if clip:
        x, y, width, height = (float(value) for value in clip.groups())
        return x, y, width, height
    white = re.findall(
        r'<rect x="([0-9.]+)" y="([0-9.]+)" width="([0-9.]+)" '
        r'height="([0-9.]+)"[^>]*fill="#FFFFFF"[^>]*stroke="none"',
        svg,
    )
    boxes = [
        tuple(float(value) for value in box)
        for box in white
        if float(box[0]) > 0 or float(box[1]) > 0
    ]
    assert boxes, "plotters plot area not found"
    x, y, width, height = boxes[0]
    return x, y, width, height


def _point_fractions(x, y, area):
    left, top, width, height = area
    return [(x - left) / width, (y - top) / height]


def _box_fractions(x, y, width, height, area):
    left, top, area_width, area_height = area
    return [
        (x - left) / area_width,
        (y - top) / area_height,
        width / area_width,
        height / area_height,
    ]


def _points(tag):
    points = re.search(r'\spoints="([^"]+)"', tag)
    assert points is not None, tag
    return [
        tuple(float(value) for value in pair.split(","))
        for pair in points.group(1).split()
    ]


def _assert_geometry(actual, expected, label):
    assert len(actual) == len(expected), f"{label}: shapes differ: {actual}"
    for index, (got, want) in enumerate(zip(actual, expected)):
        assert len(got) == len(want), f"{label} shape {index}: {got} vs {want}"
        for axis, (got_value, want_value) in enumerate(zip(got, want)):
            assert abs(got_value - want_value) <= GEOMETRY_TOLERANCE, (
                f"{label} shape {index} value {axis} was {got_value:.4f}, "
                f"plotters reference is {want_value:.4f}"
            )


def _polyline_geometry(svg, color):
    area = _plot_area(svg)
    lines = [
        tag for tag in re.findall(r"<polyline[^>]*>", svg)
        if f'stroke="{color}"' in tag.lower()
    ]
    assert lines, f"{color} polyline not found"
    main = max(lines, key=lambda tag: len(_points(tag)))
    return [_point_fractions(x, y, area) for x, y in _points(main)]


def _bar_geometry(svg):
    area = _plot_area(svg)
    boxes = [
        (
            _attr(tag, "x"),
            _attr(tag, "y"),
            _attr(tag, "width"),
            _attr(tag, "height"),
        )
        for tag in re.findall(r"<rect[^>]*>", svg)
        if 'fill="#ff7f0e"' in tag.lower()
    ]
    boxes.sort()
    return [
        _box_fractions(x, y, width, height, area)
        for x, y, width, height in boxes
    ]


def _scatter_geometry(svg):
    area = _plot_area(svg)
    markers = [
        (_attr(tag, "cx"), _attr(tag, "cy"))
        for tag in re.findall(r"<circle[^>]*>", svg)
        if 'fill="#1f77b4"' in tag.lower()
    ]
    markers.sort()
    return [_point_fractions(x, y, area) for x, y in markers]


def _image_geometry(svg):
    area = _plot_area(svg)
    return [
        _box_fractions(
            _attr(tag, "x"),
            _attr(tag, "y"),
            _attr(tag, "width"),
            _attr(tag, "height"),
            area,
        )
        for tag in re.findall(r"<image[^>]*>", svg)
    ]


def _render_svg(draw):
    fig, ax = plt.subplots(figsize=(4, 3), dpi=100)
    try:
        draw(ax)
        return fig.savefig(format="svg").decode()
    finally:
        plt.close(fig)


# Reference values come from the plotters backend, so these tests also run
# against plotters to keep the fixture aligned with the default backend.
def test_line_geometry_matches_plotters():
    def draw(ax):
        ax.plot([0, 5, 10], [-1, 0, 1], color="#1f77b4", linewidth=2)
        ax.set_xlim(0, 10)
        ax.set_ylim(-1, 1)

    svg = _render_svg(draw)
    _assert_geometry(
        _polyline_geometry(svg, "#1f77b4"), _PLOTTERS_GEOMETRY["line"], "line"
    )


def test_step_geometry_matches_plotters():
    def draw(ax):
        ax.step([0, 2, 4, 6], [0, 2, 1, 3], where="post",
                color="#d62728", linewidth=2)
        ax.set_xlim(0, 6)
        ax.set_ylim(0, 3)

    svg = _render_svg(draw)
    _assert_geometry(
        _polyline_geometry(svg, "#d62728"), _PLOTTERS_GEOMETRY["step"], "step"
    )


def test_log_scale_geometry_matches_plotters():
    def draw(ax):
        ax.plot([1, 10, 100], [1, 10, 100], color="#2ca02c", linewidth=2)
        ax.set_xscale("log")
        ax.set_yscale("log")
        ax.set_xlim(1, 100)
        ax.set_ylim(1, 100)

    svg = _render_svg(draw)
    _assert_geometry(
        _polyline_geometry(svg, "#2ca02c"),
        _PLOTTERS_GEOMETRY["log_line"],
        "log_line",
    )


def test_bar_geometry_matches_plotters():
    def draw(ax):
        ax.bar([1, 3, 5], [2, 4, 3], width=1.0, color="#ff7f0e")
        ax.set_xlim(0, 6)
        ax.set_ylim(0, 5)

    svg = _render_svg(draw)
    _assert_geometry(_bar_geometry(svg), _PLOTTERS_GEOMETRY["bars"], "bars")


def test_scatter_geometry_matches_plotters():
    def draw(ax):
        ax.scatter([1, 4, 5], [2, 4, 1], s=[40, 100, 60])
        ax.set_xlim(0, 6)
        ax.set_ylim(0, 5)

    svg = _render_svg(draw)
    _assert_geometry(
        _scatter_geometry(svg), _PLOTTERS_GEOMETRY["scatter"], "scatter"
    )


def test_image_geometry_matches_plotters():
    values = (np.arange(200 * 200) % 256).astype(float) / 255.0

    def draw(ax):
        ax.imshow(values.reshape(200, 200), cmap="viridis",
                  extent=(2, 6, 1, 4))
        ax.set_xlim(0, 8)
        ax.set_ylim(0, 5)

    svg = _render_svg(draw)
    _assert_geometry(_image_geometry(svg), _PLOTTERS_GEOMETRY["image"], "image")


def _embedded_raster(svg):
    match = re.search(r'<image[^>]*href="data:image/png;base64,([^"]+)"', svg)
    assert match is not None, "embedded PNG not found"
    width, height, rows = decode_png_rgba(base64.b64decode(match.group(1)))
    return np.array(rows, dtype=int).reshape(height, width, 4)


def test_large_imshow_raster_matches_plotters():
    values = np.zeros((160, 160))
    values[:80, :80] = 0.0
    values[:80, 80:] = 2.0
    values[80:, :80] = 4.0
    values[80:, 80:] = 6.0

    def draw(ax):
        ax.imshow(values, cmap="viridis", alpha=0.5, vmin=1, vmax=5,
                  extent=(2, 6, 1, 4), interpolation="nearest")
        ax.set_xlim(0, 8)
        ax.set_ylim(0, 5)

    raster = _embedded_raster(_render_svg(draw))
    height, width = raster.shape[:2]
    reference = _PLOTTERS_GEOMETRY["image_raster"]
    assert np.all(raster[..., 3] == reference["alpha"])
    for name, (fy, fx) in {
        "top_left": (0.25, 0.25),
        "top_right": (0.25, 0.75),
        "bottom_left": (0.75, 0.25),
        "bottom_right": (0.75, 0.75),
    }.items():
        got = raster[int(fy * height), int(fx * width), :3]
        want = np.array(reference[name])
        assert np.max(np.abs(got - want)) <= 3, f"{name}: got {got}, expected {want}"


def test_large_dense_scatter_rasterizes_visible_markers():
    if plt.backend_name() != "ruviz":
        return
    rng = np.random.default_rng(1234)
    x = rng.random(4200)
    y = rng.random(4200)
    for marker in ("o", "s"):
        fig, ax = plt.subplots(figsize=(4, 3), dpi=100)
        try:
            ax.scatter(x, y, s=36, c="red", marker=marker)
            svg = fig.savefig(format="svg").decode()
            png = fig.savefig(format="png")
        finally:
            plt.close(fig)

        assert svg.count("<image") == 1, marker
        assert len(re.findall(r"<circle[^>]*>", svg)) < 10, marker
        raster = _embedded_raster(svg)
        visible = (raster[..., 3] > 0) & (raster[..., 0] > 150)
        assert int(visible.sum()) > 500, (marker, int(visible.sum()))

        width, height, rows = decode_png_rgba(png)
        assert (width, height) == (400, 300)
        red = sum(
            1
            for row in rows
            for offset in range(0, len(row), 4)
            if row[offset] > 150
            and row[offset + 1] < 100
            and row[offset + 2] < 100
        )
        assert red > 500, (marker, red)


def test_dense_line_is_simplified_without_losing_extrema():
    if plt.backend_name() != "ruviz":
        return
    count = 40_000
    x = np.linspace(0.0, 10.0, count)
    y = np.sin(x) + 0.05 * np.sin(997.0 * x)
    fig, ax = plt.subplots(figsize=(4, 3), dpi=100)
    try:
        ax.plot(x, y, color="#1f77b4", linewidth=1.0)
        ax.set_xlim(0.0, 10.0)
        ax.set_ylim(-1.5, 1.5)
        svg = fig.savefig(format="svg").decode()
    finally:
        plt.close(fig)

    lines = [
        tag
        for tag in re.findall(r"<polyline[^>]*>", svg)
        if 'stroke="#1f77b4"' in tag.lower()
    ]
    assert lines
    main = max(lines, key=lambda tag: len(_points(tag)))
    points = _points(main)
    assert 50 <= len(points) < count // 4, len(points)

    geometry = _polyline_geometry(svg, "#1f77b4")
    assert geometry[0][0] <= 0.01 and geometry[-1][0] >= 0.99
    assert min(fy for _, fy in geometry) <= 1.0 / 6.0 + 0.02
    assert max(fy for _, fy in geometry) >= 5.0 / 6.0 - 0.02


def test_hexbin_emits_one_path_per_colour_with_a_hexagon_per_cell():
    if plt.backend_name() != "ruviz":
        return
    rng = np.random.default_rng(321)
    x = rng.random(300)
    y = rng.random(300)
    fig, ax = plt.subplots(figsize=(4, 3), dpi=100)
    try:
        handle = ax.hexbin(x, y, gridsize=6, cmap="viridis", mincnt=1)
        band = ax._panel()["bands"][0]
        svg = fig.savefig(format="svg").decode()
    finally:
        plt.close(fig)

    cells = int(band["cells"])
    assert cells == handle.get_offsets().shape[0] > 0
    colours = [
        band["cell_colors"][i * 6:(i + 1) * 6].upper()
        for i in range(cells)
    ]
    paths = re.findall(r"<path d=\"([^\"]+)\" fill=\"#([0-9A-Fa-f]{6})\"", svg)
    assert len(paths) == len(set(colours)), (len(paths), len(set(colours)))
    total = 0
    for data, colour in paths:
        assert colour.upper() in colours
        hexagons = [part for part in data.split("M") if part]
        total += len(hexagons)
        for hexagon in hexagons:
            assert hexagon.count("L") == 5, hexagon
            assert hexagon.endswith("Z")
    assert total == cells, (total, cells)


def test_dense_filled_contours_use_raster_overlay():
    if plt.backend_name() != "ruviz":
        return
    coords = np.linspace(-2.0, 2.0, 150)
    xx, yy = np.meshgrid(coords, coords)
    z = np.exp(-(xx ** 2 + yy ** 2)) + 0.25 * np.sin(3 * xx) * np.cos(3 * yy)
    fig, ax = plt.subplots(figsize=(4, 3), dpi=100)
    try:
        ax.contourf(coords, coords, z, levels=6, cmap="viridis")
        svg = fig.savefig(format="svg").decode()
        png = fig.savefig(format="png")
    finally:
        plt.close(fig)

    assert svg.count("<image") == 1
    assert len(re.findall(r"<polygon[^>]*>", svg)) < 10
    raster = _embedded_raster(svg)
    opaque = raster[..., 3] > 200
    assert int(opaque.sum()) > 1000
    colors = np.unique(raster[opaque][:, :3], axis=0)
    assert len(colors) >= 4, len(colors)

    width, height, rows = decode_png_rgba(png)
    assert (width, height) == (400, 300)
    nonwhite = sum(
        1
        for row in rows
        for offset in range(0, len(row), 4)
        if min(row[offset:offset + 3]) < 245
    )
    assert nonwhite > 1000


def test_panel_cache_reuses_fragment_and_invalidates_on_change():
    if plt.backend_name() != "ruviz":
        return
    fig, ax = plt.subplots(figsize=(4, 3), dpi=100)
    try:
        ax.plot([0, 1], [0, 1], color="red")
        ax.set_title("cache-first")
        panels = fig._render_panels(100.0, False)
        options = fig._savefig_options(
            "svg", 100.0, None, False, None, None, None
        )
        size = (400, 300)
        first = plt._render(size, fig.grid, panels, options).decode()
        assert "cache-first" in first

        # The same panel key and geometry reuse the cached fragment.
        panels[0]["title"] = "cache-second"
        cached = plt._render(size, fig.grid, panels, options).decode()
        assert "cache-first" in cached
        assert "cache-second" not in cached

        # A changed panel gets a new fingerprint and invalidates the fragment.
        ax.set_title("cache-third")
        refreshed = fig._render_panels(100.0, False)
        assert refreshed[0]["cache_key"] != panels[0]["cache_key"]
        fresh = plt._render(size, fig.grid, refreshed, options).decode()
        assert "cache-third" in fresh
        assert "cache-first" not in fresh
    finally:
        plt.close(fig)


def test_large_title_in_a_small_panel_is_drawn_in_the_svg():
    # A 24-point title does not fit the space above a small subplot with a
    # colorbar. The panel is drawn again without the native title and the
    # title goes into the SVG, instead of stopping with
    # "Cannot fit plot title". Only ruviz draws the native title there.
    if plt.backend_name() != "ruviz":
        return
    fig, axs = plt.subplots(2, 2, layout="constrained", figsize=(6.4, 4.8), dpi=100)
    try:
        for ax in axs.flat:
            pcm = ax.pcolormesh([[0.0, 1.0], [1.0, 0.0]], cmap="RdBu_r")
            ax.set_title("Title", fontsize=24)
            fig.colorbar(pcm, ax=ax, pad=0.02)
        svg = fig.savefig(format="svg").decode()
    finally:
        plt.close(fig)
    assert svg.count(">Title<") == 4

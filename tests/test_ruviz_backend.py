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
        fig, ax = plt.subplots(figsize=(4, 3), dpi=100)
        try:
            ax.imshow(values, cmap="viridis", interpolation="nearest")
            return fig.savefig(format="svg").decode()
        finally:
            plt.close(fig)

    at_threshold = render(128, 128)
    assert not re.findall(r"<image[^>]*>", at_threshold)
    assert len(re.findall(r"<rect[^>]*>", at_threshold)) >= 128 * 128

    above_threshold = render(129, 128)
    assert len(re.findall(r"<image[^>]*>", above_threshold)) == 1
    assert len(re.findall(r"<rect[^>]*>", above_threshold)) < 20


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


def _embedded_png(svg):
    tag = re.search(r"<image[^>]*>", svg)
    assert tag is not None, "embedded image not found"
    href = re.search(r'data:image/png;base64,([^"\']+)', tag.group(0))
    assert href is not None, tag.group(0)
    return base64.b64decode(href.group(1))


def _decoded_raster(svg, path):
    path.write_bytes(_embedded_png(svg))
    image = plt.imread(str(path))
    assert image.ndim == 3 and image.shape[2] == 4, image.shape
    return np.rint(image * 255.0).astype(int)


def test_large_imshow_raster_matches_plotters(tmp_path):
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

    raster = _decoded_raster(_render_svg(draw), tmp_path / "embedded.png")
    height, width = raster.shape[:2]
    reference = _PLOTTERS_GEOMETRY["image_raster"]
    assert np.all(np.abs(raster[..., 3] - reference["alpha"]) <= 1)
    for name, (fy, fx) in {
        "top_left": (0.25, 0.25),
        "top_right": (0.25, 0.75),
        "bottom_left": (0.75, 0.25),
        "bottom_right": (0.75, 0.75),
    }.items():
        got = raster[int(fy * height), int(fx * width)]
        want = np.array(reference[name])
        assert np.max(np.abs(got - want)) <= 3, f"{name}: got {got}, expected {want}"

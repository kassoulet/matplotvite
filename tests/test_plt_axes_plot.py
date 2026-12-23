"""Axes plot families: lines, bars, histograms, errors and fills."""

import datetime
import io
import re

import matplotvite as plt
import numpy as np
import pytest
from plt_helpers import _has_alpha, _stroke_width_matches
from png_utils import decode_png_rgba


def test_series_are_clipped_to_the_axes_limits():
    """A line outside xlim/ylim stops at the spine instead of crossing the margins."""
    plt.figure((4, 3), dpi=100)
    plt.plot([-1, 2], [-5, 10], color="red", linewidth=4)
    plt.xlim(0, 1)
    plt.ylim(0, 5)
    width, height, rows = decode_png_rgba(plt.savefig(format="png"))

    def red(x, y):
        i = x * 4
        return rows[y][i] > 170 and rows[y][i + 1] < 90 and rows[y][i + 2] < 90

    painted = [(x, y) for y in range(height) for x in range(width) if red(x, y)]
    assert painted, "the clipped line vanished entirely"
    xs = [x for x, _ in painted]
    ys = [y for _, y in painted]
    # The axes margins are about 25 px wide on plotters and a few pixels at
    # least on ruviz; an unclipped series paints into them.
    if plt.backend_name() == "ruviz":
        band_x, band_y = 4, 4
    else:
        band_x, band_y = width // 20, height // 20
    assert min(xs) >= band_x and max(xs) <= width - band_x
    assert min(ys) >= band_y and max(ys) <= height - band_y


def test_constant_series(tmp_path):
    plt.figure(); plt.plot([1, 2, 3], [5, 5, 5]); plt.savefig(tmp_path / "c.png")
    assert (tmp_path / "c.png").stat().st_size > 0


def test_single_subplots_returns_axes_and_pyplot_targets_current(tmp_path):
    fig, ax = plt.subplots()
    assert isinstance(ax, plt.Axes)
    second = plt.subplot(1, 2, 2)
    assert second in fig.axes
    plt.title("via pyplot"); ax.plot([1, 2]); plt.savefig(tmp_path / "s.svg")
    assert "via pyplot" in (tmp_path / "s.svg").read_text(encoding="utf-8")


def test_subplot_three_digit_shorthand():
    # `subplot(121)` means a 1x2 grid, first cell (matplotlib's shorthand).
    fig = plt.figure()
    ax = plt.subplot(121)
    ax.plot([0, 1], [1, 0])
    plt.subplot(122).plot([0, 1], [0, 1])
    assert fig.grid == (1, 2)
    assert [a.pos for a in fig.axes] == [0, 1]


def test_errorbar_bars_and_caps(tmp_path):
    plt.figure((4, 3))
    plt.errorbar([1, 2, 3], [1, 4, 9], yerr=[0.5, 1.0, 1.5], capsize=3, label="err")
    plt.legend()
    p = tmp_path / "eb.svg"
    plt.savefig(p)
    s = p.read_text(encoding="utf-8")
    assert "err" in s
    if plt.backend_name() == "ruviz":
        assert s.upper().count("#1F77B4") >= 9
    else:
        assert s.count("<polyline") >= 9


def test_errorbar_asymmetric_xerr_png(tmp_path):
    plt.figure()
    plt.errorbar([1, 2], [3, 4], yerr=[[0.1, 0.2], [0.3, 0.4]], xerr=0.2, ecolor="red", fmt="o")
    p = tmp_path / "eb2.png"
    plt.savefig(p)
    assert p.read_bytes()[:8] == b"\x89PNG\r\n\x1a\n"


def test_errorbar_rejects_bad_yerr():
    plt.figure()
    with pytest.raises(ValueError):
        plt.errorbar([1, 2], [3, 4], yerr=[1, 2, 3])


def test_fill_between_color_does_not_advance_the_cycle():
    fig, ax = plt.subplots()
    ax.fill_between([0, 1], [0, 1], color="red")
    ax.plot([0, 1], [1, 0])
    assert ax.lines[-1]["color"] == plt.rcParams["axes.prop_cycle"].by_key()["color"][0]


def test_scatter_colors_and_markers(tmp_path):
    plt.figure()
    plt.scatter([0, 1, 2], [0, 1, 4], c=["red", "green", "blue"], marker="^", alpha=0.6)
    p = tmp_path / "sc2.png"
    plt.savefig(p)
    assert p.read_bytes()[:8] == b"\x89PNG\r\n\x1a\n"


def test_scatter_rejects_bad_sizes():
    plt.figure()
    with pytest.raises(ValueError):
        plt.scatter([1, 2], [1, 2], s=[1, 2, 3])


def test_scatter_scalar_size_is_not_expanded():
    plt.figure()
    handle = plt.scatter([1, 2, 3], [1, 2, 3], s=25)
    assert handle.get_sizes().tolist() == [25.0]
    array_handle = plt.scatter([1, 2, 3], [1, 2, 3], s=[10, 20, 30])
    assert array_handle.get_sizes().tolist() == [10.0, 20.0, 30.0]


def test_scatter_stroke_and_dot_markers(tmp_path):
    plt.figure((4, 3))
    plt.scatter([1, 2], [1, 2], marker="x", c="black")
    plt.scatter([1, 2], [2, 1], marker="+", c="red")
    plt.scatter([3], [1.5], marker=".", c="blue")
    p = tmp_path / "mk.svg"
    plt.savefig(p)
    s = p.read_text(encoding="utf-8")
    assert s.count("<polyline") >= 4 and s.count("<circle") >= 1


def test_scatter_single_value_c_and_negative_sizes(tmp_path):
    plt.figure()
    plt.scatter([1, 2, 3], [3, 2, 1], c=0.5, s=-4)
    plt.savefig(tmp_path / "sc3.png")
    assert (tmp_path / "sc3.png").read_bytes()[:8] == b"\x89PNG\r\n\x1a\n"


def test_scatter_rejects_bad_c():
    plt.figure()
    with pytest.raises(ValueError):
        plt.scatter([1, 2], [1, 2], c=["red", "green", "blue"])


def test_scatter_alpha_reaches_the_svg(tmp_path):
    plt.figure()
    plt.scatter([1], [1], alpha=0.4)
    p = tmp_path / "alpha.svg"
    plt.savefig(p)
    assert _has_alpha(p.read_text(encoding="utf-8"), 0.4)


def test_errorbar_fmt_line_and_xerr_only(tmp_path):
    plt.figure((4, 3))
    plt.errorbar([1, 2], [1, 2], xerr=0.3, fmt="r--")
    p = tmp_path / "ebx.svg"
    plt.savefig(p)
    s = p.read_text(encoding="utf-8")
    assert "#FF0000" in s.upper()
    if plt.backend_name() == "ruviz":
        assert s.upper().count("#FF0000") >= 5
    else:
        assert s.count("<polyline") >= 3  # two bars plus the connecting line


def test_errorbar_negative_errors_are_absolute(tmp_path):
    out = []
    for i, err in enumerate(([0.5, 1.0], [-0.5, -1.0])):
        plt.figure((4, 3))
        plt.errorbar([1, 2], [3, 4], yerr=err)
        p = tmp_path / f"eb{i}.svg"
        plt.savefig(p)
        out.append(p.read_text(encoding="utf-8"))
    assert out[0] == out[1]


def test_mixed_subplots_render(tmp_path):
    fig, axs = plt.subplots(1, 2, figsize=(8, 3))
    x = np.linspace(-2, 2, 20)
    axs[0].contourf(x, x, np.exp(-(x[None, :] ** 2 + x[:, None] ** 2)), levels=4)
    axs[1].scatter(x, x ** 2, s=25, c=x)
    axs[1].errorbar(x, x ** 2, yerr=0.5, fmt="")
    p = tmp_path / "mix.png"
    fig.savefig(p)
    assert p.read_bytes()[:8] == b"\x89PNG\r\n\x1a\n"


def test_matplotlib_compat_module_namespaces():
    assert plt.transforms.Affine2D is plt.Affine2D
    assert plt.transforms.Bbox is plt.Bbox
    assert plt.path.Path is plt.Path
    assert plt.cbook.flatten([[1], [2, [3]]]) == [1, 2, 3]
    assert plt.font_manager.FontProperties(size=12).get_size() == 12
    assert plt.CapStyle.round == "round" and plt.JoinStyle.miter == "miter"
    assert plt.same_color("red", "#ff0000")
    assert plt.dates.YearLocator is not None and plt.ticker.FixedFormatter is plt.FixedFormatter


def test_fill_draws_a_polygon_per_xy_group(tmp_path):
    plt.rcdefaults()
    fig, ax = plt.subplots()
    ax.fill([0, 1, 2], [0, 1, 0], [0, 1, 2], [2, 3, 2])
    # Matplotlib treats each x, y pair as its own polygon with the next cycle colour.
    assert len(ax.bands) == 2
    assert ax.bands[0]["color"] != ax.bands[1]["color"]
    ax.fill([0, 1], [0, 1], "red")
    assert len(ax.bands) == 3 and ax.bands[2]["color"] == "#ff0000"
    with pytest.raises(TypeError):
        ax.fill([0, 1], [0, 1], [2, 3])
    p = tmp_path / "fill-groups.png"
    plt.savefig(p)
    assert p.read_bytes()[:8] == b"\x89PNG\r\n\x1a\n"


def test_pyplot_backend_registry_and_sca():
    fig, ax = plt.subplots()
    assert plt.get_backend() == "agg"
    plt.switch_backend("svg")
    assert plt.get_backend() == "svg"
    plt.switch_backend("agg")
    labels = plt.get_figlabels()
    assert fig.get_label() in labels
    other = plt.figure()
    assert len(plt.get_figlabels()) == len(labels) + 1
    plt.sca(ax)
    assert plt.gcf() is fig
    assert plt.gcf().gca() is ax
    plt.close(other)
    with pytest.raises(ValueError):
        plt.sca(object())


def test_add_axes_rectangle_is_the_plotting_area(tmp_path):
    if plt.backend_name() != "plotters":
        pytest.skip("ruviz lays out add_axes with the default panel margins")
    cases = [([0.1, 0.1, 0.8, 0.8], (40, 30, 320, 240), False),
             ([0.2, 0.2, 0.6, 0.6], (80, 60, 240, 180), False),
             # A title sits above the axes box, like matplotlib, rather than
             # taking a caption band out of it.
             ([0.1, 0.1, 0.8, 0.8], (40, 30, 320, 240), True)]
    for index, (rect, expected, titled) in enumerate(cases):
        fig = plt.figure((4, 3))
        ax = fig.add_axes(rect)
        ax.set_facecolor("red")
        ax.plot([0, 1], [0, 1])
        if titled:
            ax.set_title("Title")
        p = tmp_path / f"plot_area_{index}.svg"
        fig.savefig(p)
        match = re.search(
            r'<rect x="(\d+)" y="(\d+)" width="(\d+)" height="(\d+)" '
            r'opacity="1" fill="#FF0000"',
            p.read_text(encoding="utf-8"),
        )
        assert match is not None
        x, y, w, h = (int(v) for v in match.groups())
        for actual, wanted in zip((x, y, w, h), expected):
            assert abs(actual - wanted) <= 2


def test_add_axes_reserves_a_band_for_its_axis_labels():
    """A labelled `add_axes` panel keeps the descriptions clear of the ticks."""
    fig = plt.figure((4, 3), dpi=100)
    ax = fig.add_axes((0.2, 0.3, 0.5, 0.5))
    ax.plot([0, 1], [0, 1])
    plain = ax._render_bounds(100)
    ax.set_ylabel("y label")
    ax.set_xlabel("x label")
    labelled = ax._render_bounds(100)
    x, y, w, h = ax.get_position().bounds
    # The outer panel canvas always leaves room for labels around the axes
    # rectangle, and a label does not move the axes box.
    assert plain[0] <= x and plain[1] <= y
    assert plain[0] + plain[2] >= x + w and plain[1] + plain[3] >= y + h
    assert labelled == pytest.approx(plain)


def test_add_axes_axis_labels_do_not_overlap_the_tick_labels():
    """The x and y descriptions sit outside the tick labels, not on them."""
    fig = plt.figure((4, 3), dpi=100)
    ax = fig.add_axes((0.2, 0.3, 0.5, 0.5))
    ax.plot([0, 1], [0, 1])
    # The axes rectangle in pixels: 0.2-0.7 across and 0.3-0.8 up.
    left, right, top, bottom = 80, 280, 60, 210

    def ink_bands():
        """Ink groups below and beside the axes box, as (first, last) pairs."""
        width, height, rows = decode_png_rgba(fig.savefig(format="png"))

        def ink(row, col):
            i = col * 4
            return min(rows[row][i], rows[row][i + 1], rows[row][i + 2]) < 160

        def bands(positions):
            groups = []
            for value in positions:
                if groups and value - groups[-1][-1] <= 2:
                    groups[-1].append(value)
                else:
                    groups.append([value])
            return [(group[0], group[-1]) for group in groups]

        below = bands([y for y in range(bottom + 1, height)
                       if any(ink(y, col) for col in range(left, right))])
        aside = bands([col for col in range(left)
                       if any(ink(y, col) for y in range(top, bottom))])
        return below, aside

    bare_below, bare_aside = ink_bands()
    ax.set_xlabel("x label")
    ax.set_ylabel("y label")
    below, aside = ink_bands()
    # Each description adds a band of its own, split from the tick labels by a
    # blank gap. A drawn-on-the-tick-labels regression merges them again.
    assert len(below) >= len(bare_below) + 1, (
        "the x label is drawn on the tick labels")
    assert len(aside) >= len(bare_aside) + 1, (
        "the y label is drawn on the tick labels")
    # And each one starts at least one text height past the tick labels.
    assert below[-1][1] >= bare_below[-1][1] + 8
    assert aside[0][0] <= bare_aside[0][0] - 12


def test_svg_gid_after_creation_and_pie_wedges():
    import xml.etree.ElementTree as ET

    from matplotvite.offsetbox import Shadow

    if plt.backend_name() != "plotters":
        pytest.skip("ruviz does not emit SVG ids for artists")
    fig, ax = plt.subplots()
    line, = ax.plot([0, 1], [0, 1])
    line.set_gid("moved-line")
    pie = ax.pie([1, 2, 3])
    pie.wedges[1].set_gid("wedge")
    shadow = Shadow(pie.wedges[1], -0.01, -0.01)
    shadow.set_gid("wedge-shadow")
    ax.add_patch(shadow)
    _, ids = ET.XMLID(fig.savefig(None, format="svg"))
    assert ids["moved-line"].tag.endswith("g")
    assert ids["wedge"].tag.endswith("g")
    assert ids["wedge-shadow"].tag.endswith("g")


def test_plot_linestyles_and_width(tmp_path):
    plt.figure((4, 3))
    plt.plot([0, 1, 2], [0, 1, 0], linestyle="--", linewidth=5)
    p = tmp_path / "dash.svg"
    plt.savefig(p)
    s = p.read_text(encoding="utf-8")
    assert _stroke_width_matches(s, 5)
    if plt.backend_name() == "ruviz":
        assert "stroke-dasharray" in s
    else:
        assert s.count("<polyline") > 5  # the dash pattern splits the line


def test_custom_dash_patterns_render(tmp_path):
    fig, ax = plt.subplots()
    ax.plot([0, 2], [0, 2], linestyle=(0, (3, 3)), lw=5, label="custom")
    ax.grid(True, linestyle=(0, (2, 4)))
    ax.legend()
    assert ax.lines[0]["linestyle"] == "custom:0:3.0,3.0"
    p = tmp_path / "custom.svg"
    fig.savefig(p)
    s = p.read_text(encoding="utf-8")
    if plt.backend_name() == "ruviz":
        assert 'stroke-dasharray="20.833,20.833"' in s
        assert 'stroke-dasharray="15.00 15.00"' in s
    else:
        assert s.count("<polyline") > 5
    plt.close(fig)


def test_dash_offset_pattern_renders(tmp_path):
    fig, ax = plt.subplots()
    ax.plot([0, 1], [1, 1], linestyle=(5, (3, 3)), lw=2)
    assert ax.lines[0]["linestyle"] == "custom:5:3.0,3.0"
    p = tmp_path / "offset.svg"
    fig.savefig(p)
    s = p.read_text(encoding="utf-8")
    if plt.backend_name() == "ruviz":
        assert "stroke-dasharray" in s
    else:
        assert s.count("<polyline") > 1  # the dash pattern splits the line
    plt.close(fig)


def test_plot_markers_and_colors(tmp_path):
    plt.figure((4, 3))
    plt.plot([0, 1], [0, 1], marker="o", markersize=10, markerfacecolor="red")
    plt.plot([0, 1], [1, 0], marker="x", markeredgecolor="blue")
    p = tmp_path / "markers.svg"
    plt.savefig(p)
    s = p.read_text(encoding="utf-8").upper()
    assert s.count("<CIRCLE") >= 2
    assert "#FF0000" in s and "#0000FF" in s


def test_plot_fmt_string(tmp_path):
    plt.figure()
    plt.plot([0, 1, 2], [2, 1, 0], "g--")
    p = tmp_path / "fmt.svg"
    plt.savefig(p)
    s = p.read_text(encoding="utf-8").upper()
    assert "#008000" in s
    if plt.backend_name() == "ruviz":
        assert "STROKE-DASHARRAY" in s
    else:
        assert s.count("<POLYLINE") > 3


def test_plot_alpha_and_bad_drawstyle(tmp_path):
    plt.figure()
    plt.plot([0, 1], [0, 1], alpha=0.3)
    p = tmp_path / "alpha.svg"
    plt.savefig(p)
    assert _has_alpha(p.read_text(encoding="utf-8"), 0.3)
    with pytest.raises(ValueError):
        plt.plot([0, 1], [0, 1], drawstyle="steps-middle")
    # Repeated data sets are valid; a dangling numeric third arg is not.
    assert len(plt.plot([1], [2], [3], [4])) == 2
    with pytest.raises(TypeError):
        plt.plot([1], [2], [3])


def test_plot_implicit_x_uses_indices():
    fig, ax = plt.subplots()
    line = ax.plot([4, 7, 2])[0]
    assert np.asarray(line.get_xdata()).tolist() == [0.0, 1.0, 2.0]
    assert ax.get_xlim() == pytest.approx((-0.1, 2.1))
    assert ax.get_ylim() == pytest.approx((1.75, 7.25))

    fig, ax = plt.subplots()
    line = ax.plot(np.array([3, 5]), "r--")[0]
    assert np.asarray(line.get_xdata()).tolist() == [0.0, 1.0]
    assert ax.get_ylim() == pytest.approx((2.9, 5.1))


def test_hue_splits_lines_points_and_bars_by_group():
    values = np.array(["a", "b", "a", "b"])
    fig, ax = plt.subplots()
    lines = ax.plot([0, 1, 2, 3], [1, 2, 3, 4], hue=values)
    assert [line["label"] for line in ax.lines] == ["a", "b"]
    assert ax.lines[0]["color"] != ax.lines[1]["color"]
    assert len(lines) == 2

    fig, ax = plt.subplots()
    groups = ax.scatter([0, 1, 2, 3], [1, 2, 3, 4], hue=values)
    assert len(ax.scatter_pts) == 2 and len(groups) == 2
    assert [group["label"] for group in ax.scatter_pts] == ["a", "b"]
    assert [len(group["x"]) for group in ax.scatter_pts] == [2, 2]

    fig, ax = plt.subplots()
    bars = ax.bar([0, 1, 2, 3], [1, 2, 3, 4], hue=values)
    assert len(ax.bars) == 2 and len(bars) == 2
    assert [bar["label"] for bar in ax.bars] == ["a", "b"]
    assert [len(bar["height"]) for bar in ax.bars] == [2, 2]
    # The bars stay where they were: hue does not move them side by side.
    assert np.allclose(ax.bars[0]["left"], [0.0 - 0.4, 2.0 - 0.4])


def _cycle_colours(count):
    """The first `count` colours of the default axes cycle."""
    return [colour.lower() for colour in
            plt.rcParams["axes.prop_cycle"].by_key()["color"][:count]]


def _text_count(svg, label):
    """How many SVG text elements hold exactly `label`."""
    return sum(
        1 for body in re.findall(r"<text\b[^>]*>(.*?)</text>", svg, flags=re.S)
        if re.sub(r"<[^>]+>", "", body).strip() == label
    )


def test_plot_hue_draws_one_legend_entry_per_group_in_cycle_order(tmp_path):
    groups = np.array(["alpha", "beta", "alpha", "beta"])
    fig, ax = plt.subplots()
    ax.plot([0, 1, 2, 3], [1, 2, 3, 4], hue=groups)
    # The groups take the first cycle colours in the order they appear.
    assert [line["color"] for line in ax.lines] == _cycle_colours(2)
    out = tmp_path / "plot_hue.svg"
    fig.savefig(out)
    svg = out.read_text(encoding="utf-8")
    assert _text_count(svg, "alpha") == 1
    assert _text_count(svg, "beta") == 1


def test_scatter_hue_draws_one_legend_entry_per_group_in_cycle_order(tmp_path):
    groups = np.array(["alpha", "beta", "alpha", "beta"])
    fig, ax = plt.subplots()
    ax.scatter([0, 1, 2, 3], [1, 2, 3, 4], hue=groups)
    assert [group["colors"][0] for group in ax.scatter_pts] == _cycle_colours(2)
    out = tmp_path / "scatter_hue.svg"
    fig.savefig(out)
    svg = out.read_text(encoding="utf-8")
    assert _text_count(svg, "alpha") == 1
    assert _text_count(svg, "beta") == 1


def test_bar_hue_draws_one_legend_entry_per_group_in_cycle_order(tmp_path):
    groups = np.array(["alpha", "beta", "alpha", "beta"])
    fig, ax = plt.subplots()
    ax.bar([0, 1, 2, 3], [1, 2, 3, 4], hue=groups)
    assert [bar["colors"][0] for bar in ax.bars] == _cycle_colours(2)
    out = tmp_path / "bar_hue.svg"
    fig.savefig(out)
    svg = out.read_text(encoding="utf-8")
    assert _text_count(svg, "alpha") == 1
    assert _text_count(svg, "beta") == 1


def test_hue_names_the_variable_in_the_legend_title(tmp_path):
    pd = pytest.importorskip("pandas")
    frame = pd.DataFrame({"x": [0, 1, 2, 3], "y": [1, 2, 3, 4],
                          "g": ["a", "b", "a", "b"]})
    fig, ax = plt.subplots()
    ax.plot("x", "y", data=frame, hue="g")
    assert ax.legend_title == "g"
    out = tmp_path / "hue_title.svg"
    fig.savefig(out)
    svg = out.read_text(encoding="utf-8")
    assert "g" in svg and "a" in svg and "b" in svg


def test_hue_rejects_a_short_column():
    fig, ax = plt.subplots()
    with pytest.raises(ValueError, match="one value per"):
        ax.plot([0, 1], [0, 1], hue=["a"])
    fig, ax = plt.subplots()
    with pytest.raises(ValueError, match="one value per"):
        ax.bar([0, 1], [1, 2], hue=["a"])
    fig, ax = plt.subplots()
    with pytest.raises(ValueError, match="one value per"):
        ax.scatter([0, 1], [0, 1], hue=["a"])


def test_style_splits_lines_by_linestyle_in_one_colour():
    values = np.array(["a", "b", "a", "b"])
    fig, ax = plt.subplots()
    lines = ax.plot([0, 1, 2, 3], [1, 2, 3, 4], style=values)
    assert [line["label"] for line in ax.lines] == ["a", "b"]
    assert [line["linestyle"] for line in ax.lines] == ["-", "--"]
    # Style alone keeps one colour: the dash pattern tells the groups apart.
    assert ax.lines[0]["color"] == ax.lines[1]["color"]
    assert len(lines) == 2


def test_style_splits_points_by_marker():
    values = np.array(["a", "b", "a", "b"])
    fig, ax = plt.subplots()
    groups = ax.scatter([0, 1, 2, 3], [1, 2, 3, 4], style=values)
    assert [group["marker"] for group in ax.scatter_pts] == ["o", "s"]
    assert [group["label"] for group in ax.scatter_pts] == ["a", "b"]
    assert len(groups) == 2


def test_style_splits_bars_by_alpha():
    values = np.array(["a", "b", "a", "b"])
    fig, ax = plt.subplots()
    containers = ax.bar([0, 1, 2, 3], [1, 2, 3, 4], style=values)
    assert [container.get_label() for container in containers] == ["a", "b"]
    # The faint group is drawn first, so the opaque group is never covered.
    assert [bar["alpha"] for bar in ax.bars] == [0.75, 1.0]
    assert [len(bar["height"]) for bar in ax.bars] == [2, 2]


def test_hue_and_style_share_one_legend(tmp_path):
    hue = np.array(["red", "blue", "red", "blue"])
    style = np.array(["solid", "solid", "dashed", "dashed"])
    fig, ax = plt.subplots()
    ax.plot([0, 1, 2, 3], [1, 2, 3, 4], hue=hue, style=style)
    assert [line["label"] for line in ax.lines] == [
        "red, solid", "red, dashed", "blue, solid", "blue, dashed"]
    assert [line["linestyle"] for line in ax.lines] == ["-", "--", "-", "--"]
    # The two red lines share the red colour, and the two blue lines the blue.
    assert ax.lines[0]["color"] == ax.lines[1]["color"]
    assert ax.lines[2]["color"] == ax.lines[3]["color"]
    assert ax.lines[0]["color"] != ax.lines[2]["color"]
    out = tmp_path / "hue_style.svg"
    fig.savefig(out)
    svg = out.read_text(encoding="utf-8")
    assert _text_count(svg, "red, solid") == 1
    assert _text_count(svg, "blue, dashed") == 1


def test_style_reads_a_column_and_titles_the_legend():
    pd = pytest.importorskip("pandas")
    frame = pd.DataFrame({"x": [0, 1, 2, 3], "y": [1, 2, 3, 4],
                          "g": ["a", "b", "a", "b"]})
    fig, ax = plt.subplots()
    ax.plot("x", "y", data=frame, style="g")
    assert ax.legend_title == "g"


def test_style_rejects_a_short_column():
    fig, ax = plt.subplots()
    with pytest.raises(ValueError, match="one value per"):
        ax.plot([0, 1], [0, 1], style=["a"])


def test_plot_multiple_data_sets_and_line_handles():
    plt.figure()
    lines = plt.plot([0, 1], [1, 0], [0, 1], [0, 1], "r--")
    assert len(lines) == 2
    assert lines[1].get_color() == "#ff0000" and lines[1].get_linestyle() == "--"
    lines[0].set_color("green")
    lines[0].set_label("first")
    lines[0].set_data([0, 2], [2, 0])
    entry = plt.gca().lines[0]
    assert entry["color"] == "#008000" and entry["label"] == "first"
    assert list(entry["x"]) == [0.0, 2.0]
    # y-only plots and their fmt shorthand still produce a single handle.
    line, = plt.plot([3, 1, 2], "o")
    assert line.get_marker() == "o"


def test_plot_step_drawstyles(tmp_path):
    for style in ("steps", "steps-pre", "steps-mid", "steps-post"):
        plt.figure()
        plt.plot([0, 1, 2], [0, 2, 1], drawstyle=style)
        p = tmp_path / f"{style}.png"
        plt.savefig(p)
        assert p.read_bytes()[:8] == b"\x89PNG\r\n\x1a\n"


def test_bar_renders_rectangles(tmp_path):
    plt.figure((4, 3))
    plt.bar([1, 2, 3], [3, 1, 2], width=0.5, color="red", edgecolor="black")
    p = tmp_path / "bar.svg"
    plt.savefig(p)
    s = p.read_text(encoding="utf-8").upper()
    assert s.count("<RECT") >= 4  # background plus one per bar
    assert "#FF0000" in s


def test_barh_and_per_bar_colors(tmp_path):
    plt.figure()
    plt.barh([1, 2], [3, 4], height=0.4, color=["red", "green"])
    p = tmp_path / "barh.png"
    plt.savefig(p)
    assert p.read_bytes()[:8] == b"\x89PNG\r\n\x1a\n"


def test_bar_yerr_and_validation(tmp_path):
    plt.figure()
    plt.bar([1, 2], [3, 4], yerr=0.5, capsize=0)
    p = tmp_path / "bar_err.svg"
    plt.savefig(p)
    s = p.read_text(encoding="utf-8")
    if plt.backend_name() == "ruviz":
        assert s.upper().count("#1F77B4") >= 8
    else:
        assert s.count("<polyline") >= 2
    with pytest.raises(ValueError):
        plt.bar([1, 2], [1, 2], align="middle")
    with pytest.raises(ValueError):
        plt.bar([1, 2], [1, 2, 3])


def test_bar_updates_limits():
    plt.figure()
    ax = plt.gca()
    ax.bar([2], [5], width=2, bottom=1)
    assert ax.get_xlim() == pytest.approx((0.9, 3.1))
    # The bar baseline is a sticky edge, as in Matplotlib, so it sits on the axis.
    assert ax.get_ylim() == pytest.approx((1.0, 6.25))


def test_fill_between_polygon(tmp_path):
    x = np.linspace(0, 2 * np.pi, 25)
    plt.figure()
    plt.fill_between(x, np.sin(x), 0.5, color="tab:blue", alpha=0.35)
    p = tmp_path / "fb.svg"
    plt.savefig(p)
    s = p.read_text(encoding="utf-8").upper()
    assert s.count("<POLYGON") >= 1
    assert "#1F77B4" in s
    lo, hi = plt.gca().get_ylim()
    assert lo <= 0.5 and hi >= 1.0
    assert len(re.findall(r'<polygon[^>]*points="', p.read_text(encoding="utf-8"))) == 1


def test_fill_between_where_splits_runs(tmp_path):
    x = np.arange(10.0)
    plt.figure()
    plt.fill_between(x, x, 0, where=(x > 2) & (x < 6), color="red")
    p = tmp_path / "fbw.svg"
    plt.savefig(p)
    pts = re.findall(r'<polygon[^>]*points="([^"]+)"', p.read_text(encoding="utf-8"))
    assert len(pts) == 1
    assert len(pts[0].split()) == 6  # x = 3, 4, 5 forward, then the three back
    with pytest.raises(ValueError):
        plt.fill_between(x, x, 0, where=np.ones(3, dtype=bool))


def test_fill_and_fill_betweenx(tmp_path):
    plt.figure()
    plt.fill([0, 1, 1, 0], [0, 0, 1, 1], color="green")
    plt.figure()
    plt.fill_betweenx([1, 2, 3], [0, 0.5, 0], 1.5, color="red")
    p = tmp_path / "fills.png"
    plt.savefig(p)
    assert p.read_bytes()[:8] == b"\x89PNG\r\n\x1a\n"
    with pytest.raises(TypeError):
        plt.fill([0, 1], [0, 1], 3)


def test_hist_counts_and_edges(tmp_path):
    rng = np.random.default_rng(7)
    data = rng.normal(size=200)
    plt.figure()
    counts, edges, handles = plt.hist(data, bins=8, color="#ff7f0e")
    assert counts.sum() == 200
    assert len(edges) == 9 and len(handles) == 8
    assert np.allclose(np.diff(edges), edges[1] - edges[0])
    p = tmp_path / "hist.svg"
    plt.savefig(p)
    s = p.read_text(encoding="utf-8").upper()
    assert s.count("<RECT") >= 9  # background plus one per bin
    assert "#FF7F0E" in s


def test_hist_orientation_density_and_validation(tmp_path):
    rng = np.random.default_rng(11)
    data = rng.random(100)
    plt.figure()
    counts, edges, _ = plt.hist(data, bins=5, density=True)
    assert np.isclose(counts.sum() * (edges[1] - edges[0]), 1.0)
    plt.figure()
    ax = plt.gca()
    ax.hist(data, bins=4, orientation="horizontal", cumulative=True, color="green")
    p = tmp_path / "histh.png"
    plt.savefig(p)
    assert p.read_bytes()[:8] == b"\x89PNG\r\n\x1a\n"
    # `barstacked` is Matplotlib's stacked-bar spelling; it draws like `bar`.
    plt.figure()
    counts, edges, _ = plt.hist([data, data * 0.5], bins=4, histtype="barstacked")
    assert len(counts) == 2 and np.all(counts[0] >= 0)


def test_step_and_stairs(tmp_path):
    plt.figure()
    ax = plt.gca()
    ax.step([0, 1, 2, 3], [1, 2, 0, 3], where="post", color="red")
    ax.step([0, 1, 2, 3], [1, 2, 0, 3], where="mid", label="mid")
    ax.step([0, 1, 2, 3], [1, 2, 0, 3], where="pre", label="pre")
    ax.stairs([1, 2, 1], edges=[0, 1, 2, 3], fill=True, color="green", alpha=0.25)
    # A filled stairs is a patch: the face takes the colour and alpha, and it
    # does not also register an outline line.
    assert len(ax.bands) == 1
    assert ax.bands[0]["color"] == "#008000"
    assert ax.bands[0]["alpha"] == 0.25
    # Every `where` style must register a line (mid is its own polyline).
    assert [line["drawstyle"] for line in ax.lines[:3]] == [
        "steps-post", "steps-post", "steps-pre"]
    p = tmp_path / "step.svg"
    plt.savefig(p)
    s = p.read_text(encoding="utf-8").upper()
    assert s.count("<POLYGON") >= 1
    with pytest.raises(ValueError):
        ax.step([0, 1], [0, 1], where="sideways")
    with pytest.raises(ValueError):
        ax.stairs([1, 2], edges=[0, 1])


def test_stairs_patch_keywords_baseline_and_nan_runs():
    # A `stairs` is a StepPatch, so patch properties such as `hatch` are
    # accepted; the renderer has no hatching, so they draw nothing.
    fig, ax = plt.subplots()
    ax.stairs([1.0, 2.0, 1.0], [0.0, 1.0, 2.0, 3.0], hatch="//", baseline=1.0)
    # Matplotlib pins the baseline, so autoscaling adds no margin below it.
    assert ax.get_ylim()[0] == 1.0
    # The outline starts and ends on the baseline, as Matplotlib's path does.
    assert ax.lines[0]["y"][0] == 1.0 and ax.lines[0]["y"][0] == ax.lines[0]["y"][-1]
    # A NaN value breaks the staircase into one run per finite stretch.
    fig2, ax2 = plt.subplots()
    ax2.stairs([1.0, np.nan, 2.0], [0.0, 1.0, 2.0, 3.0])
    assert len(ax2.lines) == 2
    fig3, ax3 = plt.subplots()
    ax3.stairs([1.0, np.nan, 2.0], [0.0, 1.0, 2.0, 3.0], fill=True)
    assert len(ax3.bands) == 2
    # A filled `stairs` without `color=` takes the next patch colour, so the
    # band always has one; a missing colour fails the renderer's extraction.
    fig4, ax4 = plt.subplots()
    ax4.stairs([1.0, 2.0], [0.0, 1.0, 2.0], fill=True)
    assert ax4.bands[0]["color"] and ax4.bands[0]["color"] != "none"
    fig4.savefig(io.BytesIO(), format="png")
    assert fig is not None and fig2 is not None and fig3 is not None


def test_pyplot_registry_allocates_unique_numbers_from_threads():
    from concurrent.futures import ThreadPoolExecutor

    plt.close("all")
    try:
        with ThreadPoolExecutor(max_workers=8) as pool:
            figures = list(pool.map(lambda _: plt.figure(), range(24)))
        numbers = sorted(figure.number for figure in figures)
        assert numbers == list(range(1, 25))
        assert plt.get_fignums() == numbers
    finally:
        plt.close("all")


def test_pyplot_current_figure_belongs_to_the_thread_that_created_it():
    from concurrent.futures import ThreadPoolExecutor

    plt.close("all")
    try:
        def draw(seed):
            plt.figure()
            plt.plot([0, 1], [seed, seed + 1])
            return plt.gcf().number

        with ThreadPoolExecutor(max_workers=4) as pool:
            numbers = list(pool.map(draw, range(24)))
        assert len(set(numbers)) == 24
        assert plt.get_fignums() == sorted(numbers)
        for number in numbers:
            fig = plt.figure(number)
            assert sum(len(ax.lines) for ax in fig.axes) == 1
    finally:
        plt.close("all")


def test_pyplot_current_figure_ignores_a_number_reused_by_another_thread():
    import threading

    plt.close("all")
    try:
        mine = plt.figure()
        other = {}

        def work():
            plt.close("all")
            other["fig"] = plt.figure()          # takes number 1 again
            other["fig"].add_subplot(111).plot([0, 1], [0, 1])

        thread = threading.Thread(target=work)
        thread.start()
        thread.join()
        assert other["fig"] is not mine
        assert other["fig"].number == mine.number
        plt.close()                               # must not close the other figure
        assert plt.get_fignums() == [other["fig"].number]
        plt.plot([0, 1], [1, 0])
        current = plt.gcf()
        assert current is not mine and current is not other["fig"]
        assert len(current.axes[0].lines) == 1
        assert len(other["fig"].axes[0].lines) == 1
    finally:
        plt.close("all")


def test_stem_plot(tmp_path):
    plt.figure()
    ax = plt.gca()
    ax.stem([1, 3, 2], linefmt="r-", markerfmt="bo", basefmt="-")
    p = tmp_path / "stem.svg"
    plt.savefig(p)
    s = p.read_text(encoding="utf-8").upper()
    assert "#FF0000" in s and "#0000FF" in s
    assert s.count("<CIRCLE") >= 3
    with pytest.raises(ValueError):
        ax.stem([1, 2], [1])
    ax.stem([1], [2], orientation="horizontal")
    with pytest.raises(ValueError):
        ax.stem([1], orientation="sideways")
    with pytest.raises(TypeError):
        ax.stem([1], [2], [3])


def test_stackplot_layers(tmp_path):
    x = np.arange(4.0)
    plt.figure()
    ax = plt.gca()
    ax.stackplot(x, [1, 1, 1, 1], [1, 2, 1, 2], colors=["red", "green"])
    p = tmp_path / "stack.svg"
    plt.savefig(p)
    s = p.read_text(encoding="utf-8").upper()
    assert "#FF0000" in s and "#008000" in s
    assert s.count("<POLYGON") >= 2
    # Positive stacks meet the axis at zero, like bars.
    assert ax.get_ylim()[0] == 0.0
    negative = plt.figure()
    negative.gca().stackplot(x, [-1, -1, -1, -1])
    assert negative.gca().get_ylim()[1] == 0.0
    ax.stackplot(x, [1, 1, 1, 1], baseline="sym")
    wiggle = plt.figure()
    wiggle.gca().stackplot(x, [1, 1, 1, 1], baseline="wiggle")
    lo, hi = wiggle.gca().get_ylim()
    assert lo < 0.0 < hi
    with pytest.raises(ValueError):
        ax.stackplot(x, [1, 2])


def test_eventplot_and_broken_barh(tmp_path):
    plt.figure()
    ax = plt.gca()
    ax.eventplot([[0.5, 1.5], [1.0]], colors=["red", "green"], linelengths=0.8)
    ax.broken_barh([(0, 1), (2, 0.5)], (2, 0.5), colors="blue")
    p = tmp_path / "events.svg"
    plt.savefig(p)
    s = p.read_text(encoding="utf-8").upper()
    assert "#FF0000" in s and "#008000" in s and "#0000FF" in s
    assert s.count("<POLYLINE") >= 3
    assert s.count("<RECT") >= 3  # background plus two bars
    lo, hi = ax.get_ylim()
    assert lo <= 0.5 and hi >= 2.5
    with pytest.raises(ValueError):
        ax.eventplot([[1]], orientation="diagonal")


def test_errorbar_markers_and_stem_horizontal(tmp_path):
    plt.figure()
    ax = plt.gca()
    ax.errorbar([1, 2], [1, 2], yerr=0.2, fmt="ro")
    ax.stem([1, 2], [3, 4], orientation="horizontal")
    p = tmp_path / "em.svg"
    plt.savefig(p)
    s = p.read_text(encoding="utf-8").upper()
    assert s.count("<CIRCLE") >= 4  # two errorbar markers plus two stem markers
    with pytest.raises(ValueError):
        ax.stem([1], orientation="diagonal")


def test_line_widths_and_broken_barh_style(tmp_path):
    plt.figure()
    ax = plt.gca()
    ax.hlines([1], 0, 2, linewidths=4, colors="red")
    ax.eventplot([[1]], linewidths=5, colors="green")
    ax.broken_barh([(0, 1)], (2, 1), colors="blue", edgecolor="red", alpha=0.5)
    p = tmp_path / "lw.svg"
    plt.savefig(p)
    s = p.read_text(encoding="utf-8")
    assert _stroke_width_matches(s, 4) and _stroke_width_matches(s, 5)


def test_hist_step_and_bottom(tmp_path):
    plt.figure()
    ax = plt.gca()
    counts, edges, _ = ax.hist(np.arange(20.0), bins=5, histtype="stepfilled",
                               color="red")
    assert counts.sum() == 20 and len(edges) == 6
    filled = tmp_path / "hfilled.svg"
    plt.savefig(filled)
    assert "<POLYGON" in filled.read_text(encoding="utf-8").upper()
    plt.figure()
    ax = plt.gca()
    ax.hist(np.arange(20.0), bins=5, histtype="step", color="green", bottom=2)
    stepped = tmp_path / "hstep.svg"
    plt.savefig(stepped)
    assert "<POLYLINE" in stepped.read_text(encoding="utf-8").upper()
    assert "#008000" in stepped.read_text(encoding="utf-8").upper()
    plt.figure()
    ax = plt.gca()
    ax.hist(np.arange(5.0), bins=5, bottom=1.0)
    bottomed = tmp_path / "hbottom.svg"
    plt.savefig(bottomed)
    assert "<RECT" in bottomed.read_text(encoding="utf-8").upper()  # bars are rectangles
    lo, _ = ax.get_ylim()
    assert 0.5 < lo < 1.5  # bars offset by bottom=1.0


def test_stackplot_sym_baseline(tmp_path):
    x = np.arange(3.0)
    plt.figure()
    ax = plt.gca()
    ax.stackplot(x, [1, 1, 1], [2, 2, 2], colors=["red", "green"], baseline="sym")
    lo, hi = ax.get_ylim()
    assert lo < 0 < hi
    p = tmp_path / "sym.svg"
    plt.savefig(p)
    assert "<POLYGON" in p.read_text(encoding="utf-8").upper()
    ax.stackplot(x, [1, 1, 1], baseline="wiggle")
    lo, hi = ax.get_ylim()
    assert lo < 0.0 < hi


def test_pandas_dataframe_and_series_input():
    pd = pytest.importorskip("pandas")

    df = pd.DataFrame({"x": [1, 2, 3], "y": [3, 1, 2]})
    plt.figure()
    plt.plot(x="x", y="y", data=df)
    assert plt.gca().lines[0]["label"] == "y"
    plt.figure()
    plt.plot("x", "y", data=df)
    assert plt.gca().lines[0]["label"] == "y"
    plt.figure()
    plt.scatter("x", "y", data=df)
    assert plt.gca().scatter_pts[0]["label"] == ""

    series = pd.Series([2, 4, 3], name="temp")
    plt.figure()
    plt.plot(series)
    assert plt.gca().lines[0]["label"] == "temp"

    indexed = pd.DataFrame({"y": [3, 1, 2]},
                           index=pd.date_range("2023-01-01", periods=3, freq="D"))
    plt.figure()
    plt.plot("y", data=indexed)
    ax = plt.gca()
    assert ax._x_date
    assert ax._panel()["ticks"]["xticklabels"][0].startswith("2023-")


def test_module_level_plot_aliases_and_testing_units():
    fig, ax = plt.subplots()
    ax.plot([0, 1], [0, 1])
    twin = plt.twinx(ax)
    assert twin._twin_of is ax
    assert plt.FormatStrFormatter("%08.2lf")(1.25) == "00001.25"
    assert plt.testing.km == 1.0 and plt.testing.sec == 1.0
    assert plt.testing.day.convert("sec") == 86400.0
    assert float(plt.testing.Epoch("ET", dt=datetime.datetime(2009, 4, 27))) > 0.0


def test_subplots_squeeze_false_keeps_array():
    fig, axs = plt.subplots(1, 1, squeeze=False)
    assert axs.shape == (1, 1)
    assert axs[0, 0].get_figure() is fig


def test_scatter_marker_png_covers_its_points_area():
    fig, ax = plt.subplots(figsize=(1, 1), dpi=100)
    ax.set_xlim(0, 1)
    ax.set_ylim(0, 1)
    ax.axis("off")
    ax.scatter([0.5], [0.5], s=4, color="blue")
    width, _, rows = decode_png_rgba(fig.savefig(format="png"))
    xs = [x for row in rows for x in range(width)
          if min(row[x * 4], row[x * 4 + 1], row[x * 4 + 2]) < 250]
    # Matplotlib draws s=4 as a 5 px disc (2 pt face plus the 1 pt face-coloured
    # edge); integer plotters circles used to render a bare 2x2 block.
    assert xs and max(xs) - min(xs) + 1 >= 4


def test_pyplot_subplot_accepts_subplotspec():
    fig = plt.figure()
    gs = fig.add_gridspec(1, 2)
    ax = plt.subplot(gs[0, 1])
    assert ax.get_figure() is fig
    assert ax.get_position().x0 > 0.4


def test_hist2d_rejects_oversized_edge_arrays():
    with pytest.raises(ValueError, match="too many edges"):
        plt.hist2d([0, 1], [0, 1], bins=[np.arange(100_002), np.arange(3)])


def test_matplotlib_namespace_and_cycler_shims():
    assert plt.rcParams["axes.prop_cycle"].by_key()["color"]
    assert plt.colors.to_rgb("red") == (1.0, 0.0, 0.0)
    assert plt.mpatches.ArrowStyle.CurveFilledB() is not None
    assert plt.gridspec.GridSpecFromSubplotSpec(1, 1) is not None
    assert plt.mticker.NullLocator() is not None
    assert plt.NullLocator() is not None
    assert plt.cycler(color=["red", "green"]).by_key()["color"] == ["red", "green"]
    assert plt.MouseEvent("motion_notify_event", plt.figure().canvas, 0, 0)._process() is None
    assert plt.gcf().canvas.manager.key_press_handler_id is None
    assert plt.mtransforms.offset_copy(None) is not None
    assert plt.path_effects.withStroke(linewidth=1) is not None
    line = plt.Line2D([0, 1], [1, 0])
    line.set_path_effects([plt.path_effects.withStroke()])
    assert line.get_zorder() == 2


def test_gallery_2d_data_and_stacked_hist():
    import datetime as dt

    fig, ax = plt.subplots()
    x, y = np.meshgrid(np.arange(3), np.arange(2))
    ax.pcolormesh(x, y, np.arange(6).reshape(2, 3))
    dates = np.array([dt.date(2020, 1, 1), dt.date(2020, 1, 2),
                      dt.date(2020, 1, 3)])
    ax.contour(dates, np.arange(3), np.arange(9).reshape(3, 3))

    ax.hist((np.arange(3), np.arange(5)), stacked=True)
    ax.plot("a", "a", "o", data={"a": [1]})
    ax.hexbin("x", "y", data={"x": [0, 1], "y": [0, 1]})
    ax.hist2d("x", "y", data={"x": [0, 1], "y": [0, 1]})
    assert ax.bars


def test_gallery_collection_and_pie_handles():
    fig, ax = plt.subplots()
    pc = plt.mcollections.PathCollection([plt.mpath.Path.unit_circle()])
    ax.add_collection(pc)
    ax.add_patch(plt.Annulus((0, 0), (0.5, 0.3), 0.1))

    pie = ax.pie([1, 2])
    assert pie.wedges and pie.texts is not None
    legend = ax.legend()
    assert legend.legendPatch is not None


def test_hist_overlays_ragged_datasets_and_barstacked(tmp_path):
    plt.rcdefaults()
    rng = np.random.default_rng(3)
    plt.figure()
    counts, edges, handles = plt.hist(
        [rng.normal(size=50), rng.normal(size=20)], bins=4)
    # Different sample sizes are drawn as overlaid histograms, one per data set.
    assert len(counts) == 2 and len(handles) == 2
    assert counts[0].sum() == 50 and counts[1].sum() == 20
    plt.figure()
    stacked, _, _ = plt.hist([rng.normal(size=10), rng.normal(size=10)],
                             bins=3, histtype="barstacked")
    assert len(stacked) == 2
    p = tmp_path / "hist.png"
    plt.savefig(p)
    assert p.read_bytes()[:8] == b"\x89PNG\r\n\x1a\n"


def test_stem_and_specgram_return_matplotlib_containers(tmp_path):
    plt.rcdefaults()
    plt.figure()
    markerline, stemlines, baseline = plt.stem([1.0, 2.0, 0.5])
    assert markerline is not None and baseline is not None
    stemlines.set_linewidth(3)
    assert stemlines[0].get_linewidth() == 3.0
    fig, ax = plt.subplots()
    ax.plot(np.sin(np.linspace(0, 20, 512)))
    pxx, freqs, bins, image = ax.specgram(range(512), NFFT=64, noverlap=32, Fs=100)
    assert pxx.shape == (33, 15) and freqs.shape == (33,) and bins.shape == (15,)
    # Matplotlib rejects an overlap that is not smaller than NFFT.
    with pytest.raises(ValueError):
        ax.specgram(range(512), NFFT=64, Fs=100)
    assert image is not None
    p = tmp_path / "specgram.png"
    plt.savefig(p)
    assert p.read_bytes()[:8] == b"\x89PNG\r\n\x1a\n"


def test_specgram_follows_mlab_defaults():
    """The window, `pad_to`, `sides` and the time bins follow `mlab.specgram`."""
    plt.rcdefaults()
    Fs = 100.0
    x = np.cos(2 * np.pi * 10 * np.arange(512) / Fs)
    fig, ax = plt.subplots()
    spectrum, freqs, bins, image = ax.specgram(
        x, NFFT=64, Fs=Fs, noverlap=32, pad_to=128,
        mode="magnitude", scale="linear")
    # One-sided rows of a 129-point FFT, times at the centre of each window.
    assert spectrum.shape == (65, 15)
    assert freqs[0] == 0.0 and freqs[-1] == pytest.approx(50.0)
    assert bins[:3] == pytest.approx([0.32, 0.64, 0.96])
    # The Hann window's one-sided amplitude scale puts a unit cosine at 0.5.
    peak = int(np.argmax(spectrum[:, 0]))
    assert freqs[peak] == pytest.approx(10.15625)
    assert spectrum[peak, 0] == pytest.approx(0.49690252, abs=1e-6)
    # The default dB scale shows 20*log10 of a magnitude spectrum.
    _, _, _, db_image = ax.specgram(
        x, NFFT=64, Fs=Fs, noverlap=32, pad_to=128, mode="magnitude")
    db = np.asarray(db_image._e["data"])
    assert db.shape == (65, 15)
    assert db[peak, 0] == pytest.approx(20 * np.log10(0.49690252), abs=1e-4)
    # `sides="twosided"` keeps the whole 129-point spectrum, centred on zero.
    two, two_freqs, _, _ = ax.specgram(
        x, NFFT=64, Fs=Fs, noverlap=32, pad_to=128, sides="twosided")
    assert two.shape == (128, 15) and two_freqs[0] < 0.0 < two_freqs[-1]
    # `noverlap` must be smaller than NFFT, as in Matplotlib.
    with pytest.raises(ValueError):
        ax.specgram(x, NFFT=64, Fs=Fs)


def test_fill_between_returns_a_collection(tmp_path):
    """`fill_between` returns a collection, as Matplotlib does."""
    fig, ax = plt.subplots()
    fill = ax.fill_between([0, 1, 2, 3, 4], 0.0, 1.0,
                           where=[True, True, False, True, True],
                           label="band", alpha=0.5)
    assert fill is not None
    # One path per run, so `where` shows in the handle too.
    assert len(fill.get_paths()) == 2
    assert fill.get_label() == "band"
    assert fill.get_alpha() == pytest.approx(0.5)
    assert np.allclose(fill.get_facecolor()[0], (0.1215686, 0.4666667, 0.7058824, 1.0))
    fill.set_alpha(0.8)
    fill.set_facecolor("red")
    assert fill.get_alpha() == pytest.approx(0.8)
    assert np.allclose(fill.get_facecolor()[0], (1.0, 0.0, 0.0, 1.0))
    svg = fig.savefig(format="svg").decode().upper()
    assert "#FF0000" in svg
    # No runs still gives a collection, with no paths.
    empty = ax.fill_between([0, 1], 0.0, 1.0, where=[False, False])
    assert empty.get_paths() == []


def test_scatter_handle_reports_and_sets_its_colour(tmp_path):
    """A scatter handle reports RGBA colours and accepts `set_color`."""
    fig, ax = plt.subplots()
    dots = ax.scatter([0, 1], [1, 0], c="red")
    assert np.allclose(dots.get_facecolor(), [[1.0, 0.0, 0.0, 1.0]])
    dots.set_color("blue")
    assert np.allclose(dots.get_facecolor(), [[0.0, 0.0, 1.0, 1.0]])
    svg = fig.savefig(format="svg").decode().upper()
    assert "#0000FF" in svg
    assert "#FF0000" not in svg
    # A stem's marker line is a scatter handle, so it takes `set_color` too.
    fig2, ax2 = plt.subplots()
    markerline = ax2.stem([0.5, 1.0]).markerline
    assert markerline.set_color("green") is markerline
    r, g, b, a = markerline.get_facecolor()[0]
    assert (r, b, a) == (0.0, 0.0, 1.0) and g > 0.4


def test_polar_bar_handles_report_their_box():
    """A polar bar reports the theta/r box Matplotlib's rectangle reports."""
    fig, ax = plt.subplots(subplot_kw={"projection": "polar"})
    bar = ax.bar([0.5], [1.0], width=0.4, bottom=0.5)[0]
    assert bar.get_x() == pytest.approx(0.3)
    assert bar.get_y() == pytest.approx(0.5)
    assert bar.get_width() == pytest.approx(0.4)
    assert bar.get_height() == pytest.approx(1.0)
    negative = ax.bar([0.5], [-1.0])[0]
    assert negative.get_y() == pytest.approx(0.0)
    assert negative.get_height() == pytest.approx(-1.0)
    edge = ax.bar([0.5], [1.0], width=0.4, align="edge")[0]
    assert edge.get_x() == pytest.approx(0.5)
    # The wedge still draws as its curved polygon, not as a rectangle.
    svg = fig.savefig(format="svg").decode()
    if plt.backend_name() == "ruviz":
        # ruviz rasterises the curved wedge into coloured cells.
        assert "#1F77B4" in svg and svg.count("<rect") > 10
    else:
        assert "<polygon" in svg


def test_polar_bars_and_theta_limits_clip_to_the_wedge():
    fig, ax = plt.subplots(figsize=(4, 4), subplot_kw={"projection": "polar"})
    ax.set_thetalim(0.0, np.pi / 2)
    bars = ax.bar([0.0, np.pi], [0.8, 0.8], width=np.pi / 2,
                  color=["red", "blue"], linewidth=0)
    assert len(bars) == 1
    assert isinstance(bars.patches[0], plt.Polygon)
    ax.plot([0.0, np.pi, 2 * np.pi], [1.0, 1.0, 1.0], color="red", linewidth=5)
    width, height, rows = decode_png_rgba(fig.savefig(format="png"))
    red = sum(rows[y][x * 4] > 150 and rows[y][x * 4 + 1] < 100
              and rows[y][x * 4 + 2] < 100
              for y in range(height) for x in range(width))
    blue = sum(rows[y][x * 4 + 2] > 120 and rows[y][x * 4] < 100
               for y in range(height) for x in range(width))
    assert red > 50
    assert blue < 5


def test_polar_bar_label_marks_each_wedge():
    fig, ax = plt.subplots(subplot_kw={"projection": "polar"})
    container = ax.bar([0.0, np.pi / 2], [1.0, 2.0], width=0.4)
    assert ax.bar_label(container) == ["1", "2"]
    first, second = ax.texts[0][:2], ax.texts[1][:2]
    assert np.hypot(*first) == pytest.approx(1.0)
    assert np.hypot(*second) == pytest.approx(2.0)
    # A container of other artists says what it needs, instead of raising an
    # AttributeError from the bar internals.
    with pytest.raises(TypeError, match="needs bar handles"):
        ax.bar_label([object()])
    plt.close(fig)


def test_polar_bar_linewidths_accept_one_value_per_wedge(tmp_path):
    fig, ax = plt.subplots(subplot_kw={"projection": "polar"})
    bars = ax.bar([0.0, np.pi / 2], [1.0, 1.0], width=np.pi / 4,
                  color=["red", "blue"], edgecolor="black",
                  linewidth=[2, 4])
    assert [patch.get_linewidth() for patch in bars.patches] == [2.0, 4.0]
    out = tmp_path / "polar_linewidths.png"
    fig.savefig(out)
    assert out.read_bytes()[:8] == b"\x89PNG\r\n\x1a\n"


def test_categorical_y_axes_for_barh_and_broken_barh():
    plt.rcdefaults()
    fig, ax = plt.subplots()
    ax.barh({"Tom": 3, "Dick": 5, "Harry": 2}.keys(),
            [3, 5, 2])
    panel = ax._panel()
    assert panel["ticks"]["yticklabels"] == ["Tom", "Dick", "Harry"]
    fig, ax = plt.subplots()
    ax.broken_barh([(110, 10), (150, 10)], ("CPU 1", 0.4), align="center")
    assert ax._panel()["ticks"]["yticklabels"] == ["CPU 1"]


def test_eventplot_accepts_a_2d_array_and_stackplot_dict_values():
    plt.rcdefaults()
    fig, ax = plt.subplots()
    ax.eventplot(np.array([[1, 2, 3], [4, 5, 6]]))
    assert len(ax.lines) == 6
    fig, ax = plt.subplots()
    years = np.arange(4)
    ax.stackplot(years, {"a": [1, 2, 3, 4], "b": [4, 3, 2, 1]}.values(),
                 labels={"a": 1, "b": 2}.keys())
    assert len(ax.bands) == 2


def test_eventplot_reads_labeled_data_and_keeps_plain_style_names():
    plt.rcdefaults()
    data = {"pos": [[1.0, 2.0], [3.0]],
            "c": ["red", "green"],
            "lo": [0.0, 1.0]}
    fig, ax = plt.subplots()
    # The default linestyle is the string 'solid', not a key of `data`.
    collections = ax.eventplot("pos", colors="c", lineoffsets="lo", data=data)
    assert len(collections) == 2
    assert len(ax.lines) == 3
    assert ax.lines[0]["color"] in {"red", "#ff0000"}
    assert ax.lines[2]["color"] in {"green", "#008000"}


def test_scatter_accepts_a_norm():
    plt.rcdefaults()
    plt.figure()
    handle = plt.scatter([0, 1], [0, 1], c=[1.0, 100.0],
                         norm=plt.colors.LogNorm(vmin=1.0, vmax=100.0))
    assert handle._e["values"].tolist() == pytest.approx([0.0, 1.0])


def test_grouped_bar_returns_one_container_per_series():
    plt.rcdefaults()
    fig, ax = plt.subplots()
    data = {"Bill Depth": (18.35, 18.43, 14.98),
            "Bill Length": (38.79, 48.83, 47.50)}
    result = ax.grouped_bar(data, tick_labels=("Adelie", "Chinstrap", "Gentoo"),
                            group_spacing=1)
    assert len(result.bar_containers) == 2
    assert [len(c) for c in result.bar_containers] == [3, 3]
    assert [c.get_label() for c in result.bar_containers] == [
        "Bill Depth", "Bill Length"]
    for container in result.bar_containers:
        ax.bar_label(container, padding=3)
    # Matplotlib centres the groups on 0, 1, 2 and sizes the bars so that the
    # two bars and one bar width of `group_spacing` fill each unit.
    assert list(ax.get_xticks()) == pytest.approx([0.0, 1.0, 2.0])
    lefts = [patch.get_x() for c in result.bar_containers for patch in c]
    assert lefts == pytest.approx([-1 / 3, 2 / 3, 5 / 3, 0.0, 1.0, 2.0])


def test_registered_unit_converter_is_used_by_plot(tmp_path):
    """Plots convert registered unit objects and apply their axis info."""
    from matplotvite import units

    class Foo:
        def __init__(self, value): self._value = value
        def value(self, unit=None): return self._value

    class FooConverter(units.ConversionInterface):
        @staticmethod
        def axisinfo(unit, axis):
            return units.AxisInfo(label="foo")

        @staticmethod
        def default_units(x, axis): return None

        @staticmethod
        def convert(obj, unit, axis):
            return [item.value(unit) for item in obj]

    units.registry[Foo] = FooConverter()
    try:
        fig, ax = plt.subplots()
        line, = ax.plot([Foo(1), Foo(2)], [3, 4])
        assert line.get_xdata().tolist() == [1.0, 2.0]
        assert ax.get_xlabel() == "foo"
        fig.savefig(tmp_path / "units.png")
    finally:
        units.registry.pop(Foo, None)

"""Joint plots: layout, shared limits and the scatter/hist kinds."""

import re

import matplotvite as plt
import numpy as np
import pytest
from png_utils import decode_png_rgba


@pytest.fixture(autouse=True)
def _close_figures():
    yield
    plt.close("all")


def _data(n=60, seed=3):
    rng = np.random.default_rng(seed)
    return rng.normal(size=n), rng.normal(size=n) * 2.0 + 1.0


def _overlaps(a, b):
    return a.x0 < b.x1 and b.x0 < a.x1 and a.y0 < b.y1 and b.y0 < a.y1


def _room_ink(grid):
    """Dark pixels inside the reserved legend area."""
    width, height, rows = decode_png_rgba(grid.savefig(None, format="png"))
    pos = grid.ax_legend.get_position()
    left, right = int(pos.x0 * width), int(pos.x1 * width)
    top, bottom = int((1.0 - pos.y1) * height), int((1.0 - pos.y0) * height)
    return sum(1 for row in rows[top:bottom]
               for i in range(left * 4, right * 4, 4)
               if min(row[i], row[i + 1], row[i + 2]) < 200)


def test_jointgrid_places_a_joint_axes_and_two_marginals():
    x, y = _data()
    grid = plt.JointGrid(x, y)
    assert len(grid.figure.axes) == 4
    joint = grid.ax_joint.get_position()
    top = grid.ax_marg_x.get_position()
    right = grid.ax_marg_y.get_position()
    # The top marginal spans the joint width and sits above it; the right
    # marginal spans the joint height and sits beside it.
    assert top.x0 == pytest.approx(joint.x0)
    assert top.x1 == pytest.approx(joint.x1)
    assert right.y0 == pytest.approx(joint.y0)
    assert right.y1 == pytest.approx(joint.y1)
    assert top.y0 >= joint.y1
    assert right.x0 >= joint.x1
    assert grid.figure is plt.gcf()


def test_jointplot_returns_a_grid_and_draws_scatter_with_histograms():
    x, y = _data()
    grid = plt.jointplot(x, y)
    assert isinstance(grid, plt.JointGrid)
    assert len(grid.ax_joint.scatter_pts) == 1
    assert grid.ax_marg_x.bars and grid.ax_marg_y.bars


def test_jointplot_shares_limits_between_the_panels():
    x, y = _data()
    grid = plt.jointplot(x, y)
    assert grid.ax_joint.get_xlim() == pytest.approx(grid.ax_marg_x.get_xlim())
    assert grid.ax_joint.get_ylim() == pytest.approx(grid.ax_marg_y.get_ylim())
    grid.ax_joint.set_xlim(0.0, 1.0)
    assert grid.ax_marg_x.get_xlim() == (0.0, 1.0)
    grid.ax_marg_y.set_ylim(-1.0, 1.0)
    assert grid.ax_joint.get_ylim() == (-1.0, 1.0)


def test_jointplot_hist_kind_bins_both_columns():
    x, y = _data()
    grid = plt.jointplot(x, y, kind="hist")
    assert grid.ax_joint.images
    assert grid.ax_marg_x.bars and grid.ax_marg_y.bars


def test_jointplot_reserves_room_for_a_figure_legend():
    x, y = _data()
    grid = plt.jointplot(x, y)
    room = grid.ax_legend.get_position()
    joint = grid.ax_joint.get_position()
    top = grid.ax_marg_x.get_position()
    right = grid.ax_marg_y.get_position()
    # The room is the empty corner: above the right marginal, right of the
    # joint and level with the top marginal.
    assert grid.ax_legend._axis_off
    assert room.y0 >= right.y1
    assert room.x0 >= top.x1
    assert room.y1 == pytest.approx(top.y1)
    panels = [joint, top, right]
    assert not any(_overlaps(room, panel) for panel in panels)
    # It stays empty until a legend goes into it.
    assert _room_ink(grid) == 0
    grid.ax_legend.plot([], [], label="group", color="red")
    grid.ax_legend.legend(loc="upper left")
    assert _room_ink(grid) > 0
    svg = grid.savefig(None, format="svg").decode()
    assert "group" in svg and 'stroke="#FF0000"' in svg
    assert not any(_overlaps(grid.ax_legend.get_position(), panel)
                   for panel in panels)


def _dark_bands(grid, threshold=120):
    """Rows of the reserved room that hold dark text pixels, grouped in bands."""
    width, height, rows = decode_png_rgba(grid.savefig(None, format="png"))
    pos = grid.ax_legend.get_position()
    left, right = int(pos.x0 * width), int(pos.x1 * width)
    top, bottom = int((1.0 - pos.y1) * height), int((1.0 - pos.y0) * height)

    def has_ink(j):
        row = rows[j]
        return any(min(row[i], row[i + 1], row[i + 2]) < threshold
                   for i in range(left * 4, right * 4, 4))

    bands = []
    for j in range(top, bottom):
        if not has_ink(j):
            continue
        if bands and bands[-1][1] == j - 1:
            bands[-1][1] = j
        else:
            bands.append([j, j])
    return bands, left, right


def test_a_wide_legend_stays_inside_its_room():
    """A wide label wraps into the reserved room instead of running off."""
    x, y = _data()
    grid = plt.jointplot(x, y)
    label = "alpha group"
    grid.ax_legend.plot([], [], label=label, color="red")
    grid.ax_legend.legend(loc="upper left")
    bands, _, right = _dark_bands(grid)
    width, _, rows = decode_png_rgba(grid.savefig(None, format="png"))
    # The box keeps its room: no text in the gap between the room and the edge.
    assert not any(min(row[i], row[i + 1], row[i + 2]) < 120
                   for row in rows for i in range(right * 4, width * 4, 4))
    # The label stays visible rather than being cut short, so both words
    # still reach the drawing. plotters wraps it onto a second line; ruviz's
    # narrower text fits it on one.
    assert len(bands) >= (1 if plt.backend_name() == "ruviz" else 2)
    svg = grid.savefig(None, format="svg").decode()
    assert "alpha" in svg and "group" in svg


def test_jointplot_splits_the_points_by_hue():
    x, y = _data()
    hue = np.array(["a"] * 40 + ["b"] * 20)
    grid = plt.jointplot(x, y, hue=hue)
    groups = grid.ax_joint.scatter_pts
    assert len(groups) == 2
    # Each group holds its own points, not the whole set.
    assert np.array_equal(groups[0]["x"], x[hue == "a"])
    assert np.array_equal(groups[1]["y"], y[hue == "b"])
    assert [group["label"] for group in groups] == ["a", "b"]
    # Each group takes the next colour of the axes cycle.
    colours = [group["colors"][0] for group in groups]
    assert colours[0] != colours[1]


def test_hue_groups_get_one_room_legend_entry_each():
    x, y = _data()
    hue = np.array(["a"] * 40 + ["b"] * 20)
    grid = plt.jointplot(x, y, hue=hue)
    assert [line["label"] for line in grid.ax_legend.lines] == ["a", "b"]
    assert _room_ink(grid) > 0
    # Every entry stays inside the room, with no text past the figure edge.
    bands, _, right = _dark_bands(grid)
    width, _, rows = decode_png_rgba(grid.savefig(None, format="png"))
    assert bands
    assert not any(min(row[i], row[i + 1], row[i + 2]) < 120
                   for row in rows for i in range(right * 4, width * 4, 4))
    svg = grid.savefig(None, format="svg").decode()
    colours = [group["colors"][0].upper() for group in grid.ax_joint.scatter_pts]
    for colour in colours:
        assert colour.lstrip("#") in svg


def test_jointplot_reads_the_hue_column():
    x, y = _data()
    hue = np.array(["a"] * 30 + ["b"] * 30)
    grid = plt.jointplot("x", "y", data={"x": x, "y": y, "g": hue}, hue="g")
    assert [group["label"] for group in grid.ax_joint.scatter_pts] == ["a", "b"]
    assert sum(len(group["x"]) for group in grid.ax_joint.scatter_pts) == 60


def test_hue_palette_takes_the_group_colours_from_a_colormap():
    x, y = _data()
    hue = np.array(["a"] * 20 + ["b"] * 20 + ["c"] * 20)
    grid = plt.jointplot(x, y, hue=hue, palette="viridis")
    colours = [group["colors"][0] for group in grid.ax_joint.scatter_pts]
    # The ends and the middle of viridis, one per group, in group order.
    assert colours == ["#440154", "#21918c", "#fde725"]
    assert [line["color"] for line in grid.ax_legend.lines] == colours


def test_palette_leaves_the_colour_cycle_alone():
    x, y = _data()
    hue = np.array(["a"] * 30 + ["b"] * 30)
    grid = plt.jointplot(x, y, hue=hue, palette="viridis")
    # A later plain plot still starts at the first cycle colour.
    line = grid.ax_joint.plot([0, 1], [0, 1])[0]
    assert line["color"] == plt.rcParams["axes.prop_cycle"].by_key()["color"][0]


def test_palette_rejects_an_unknown_name_and_needs_hue():
    x, y = _data()
    hue = np.array(["a"] * 30 + ["b"] * 30)
    with pytest.raises(ValueError, match="colormap"):
        plt.jointplot(x, y, hue=hue, palette="not-a-colormap")
    with pytest.raises(ValueError, match="palette needs hue"):
        plt.jointplot(x, y, palette="viridis")


def test_numeric_hue_labels_stay_compact():
    x, y = _data()
    hue = np.array([1.0] * 30 + [2.0] * 30)
    grid = plt.jointplot(x, y, hue=hue)
    assert [group["label"] for group in grid.ax_joint.scatter_pts] == ["1", "2"]


def test_hue_leaves_out_points_with_a_missing_value():
    x = np.array([1.0, 2.0, 3.0, 4.0])
    y = np.array([1.0, 2.0, 3.0, 4.0])
    hue = np.array(["a", "b", None, "a"], dtype=object)
    grid = plt.jointplot(x, y, hue=hue)
    assert [len(group["x"]) for group in grid.ax_joint.scatter_pts] == [2, 1]


def test_hue_rejects_a_hist_joint_and_a_short_column():
    x, y = _data()
    with pytest.raises(ValueError, match="hue"):
        plt.jointplot(x, y, hue=np.array(["a", "b"]))
    with pytest.raises(ValueError, match="hue works"):
        plt.jointplot(x, y, kind="hist", hue=np.array(["a"] * 60))


def test_jointplot_rejects_an_unknown_kind():
    x, y = _data()
    with pytest.raises(ValueError, match="kind"):
        plt.jointplot(x, y, kind="raincloud")
    with pytest.raises(ValueError, match="kind"):
        plt.jointplot(x, y, marginal_kind="hex")
    with pytest.raises(ValueError, match="kind"):
        plt.JointGrid(x, y).plot_marginals("hex")


def test_jointplot_kde_marginals_draw_curves():
    x, y = _data()
    grid = plt.jointplot(x, y, marginal_kind="kde")
    assert not grid.ax_marg_x.bars and not grid.ax_marg_y.bars
    assert grid.ax_marg_x.lines and grid.ax_marg_y.lines
    # Each curve is plotted along the data axis the marginal shares with the
    # joint, and rises from a zero baseline on its density axis.
    curve_x = np.asarray(grid.ax_marg_x.lines[0]["x"])
    assert curve_x.min() == pytest.approx(grid.x.min())
    assert curve_x.max() == pytest.approx(grid.x.max())
    assert grid.ax_marg_x.get_ylim()[0] == pytest.approx(0.0)
    curve_y = np.asarray(grid.ax_marg_y.lines[0]["y"])
    assert curve_y.min() == pytest.approx(grid.y.min())
    assert curve_y.max() == pytest.approx(grid.y.max())
    assert grid.ax_marg_y.get_xlim()[0] == pytest.approx(0.0)


def test_kde_marginals_take_the_kde_options():
    x, y = _data()
    grid = plt.jointplot(x, y, marginal_kind="kde",
                         marginal_kws={"points": 40, "color": "red",
                                       "bw_method": "silverman"})
    curve = grid.ax_marg_x.lines[0]
    assert len(curve["x"]) == 40
    assert curve["color"] == "#ff0000"


def test_marginals_share_the_joint_ticks():
    x, y = _data()
    grid = plt.jointplot(x, y)
    assert np.array_equal(grid.ax_marg_x.get_xticks(), grid.ax_joint.get_xticks())
    assert np.array_equal(grid.ax_marg_y.get_yticks(), grid.ax_joint.get_yticks())
    grid.ax_joint.set_xticks([0.0, 1.0])
    assert np.array_equal(grid.ax_marg_x.get_xticks(), [0.0, 1.0])
    assert np.array_equal(grid.ax_marg_y.get_yticks(), grid.ax_joint.get_yticks())
    # Re-linking stays safe, and does not replace the joint's ticks.
    grid.set_tick_grid()
    assert np.array_equal(grid.ax_marg_x.get_xticks(), [0.0, 1.0])


def test_marginal_ticks_follow_a_later_limit_change():
    x, y = _data()
    grid = plt.jointplot(x, y)
    before_x = np.asarray(grid.ax_marg_x.get_xticks()).copy()
    grid.ax_joint.set_xlim(0.0, 10.0)
    grid.ax_joint.set_ylim(-5.0, 5.0)
    # No set_tick_grid call: the marginals read the joint's ticks themselves.
    assert np.array_equal(grid.ax_marg_x.get_xticks(), grid.ax_joint.get_xticks())
    assert np.array_equal(grid.ax_marg_y.get_yticks(), grid.ax_joint.get_yticks())
    assert not np.array_equal(grid.ax_marg_x.get_xticks(), before_x)
    assert grid.ax_marg_x.get_xticks().min() >= 0.0
    # Ticks set on a marginal itself still win over the borrowed list.
    joint_ticks = np.asarray(grid.ax_joint.get_xticks()).copy()
    grid.ax_marg_x.set_xticks([1.0, 2.0])
    assert np.array_equal(grid.ax_marg_x.get_xticks(), [1.0, 2.0])
    assert np.array_equal(grid.ax_joint.get_xticks(), joint_ticks)


def test_jointplot_reads_data_columns_and_labels():
    x, y = _data()
    grid = plt.jointplot("a", "b", data={"a": x, "b": y})
    assert grid.ax_joint.get_xlabel() == "a"
    assert grid.ax_joint.get_ylabel() == "b"
    assert np.allclose(grid.x, x)


def test_jointplot_drops_pairs_with_a_missing_value():
    x = np.array([1.0, 2.0, np.nan, 4.0])
    y = np.array([1.0, np.nan, 3.0, 4.0])
    grid = plt.jointplot(x, y)
    assert grid.x.size == 2 and grid.y.size == 2
    assert np.array_equal(grid.x, [1.0, 4.0])


def test_jointplot_honours_explicit_limits():
    x, y = _data()
    grid = plt.jointplot(x, y, xlim=(0.0, 1.0), ylim=(0.0, 2.0))
    assert grid.ax_joint.get_xlim() == (0.0, 1.0)
    assert grid.ax_marg_x.get_xlim() == (0.0, 1.0)
    assert grid.ax_marg_y.get_ylim() == (0.0, 2.0)


def test_jointplot_hides_marginal_tick_labels_unless_asked():
    x, y = _data()
    quiet = plt.jointplot(x, y)
    assert quiet.ax_marg_x.hide_xticklabels
    assert quiet.ax_marg_y.hide_yticklabels
    loud = plt.jointplot(x, y, marginal_ticks=True)
    assert not loud.ax_marg_x.hide_xticklabels
    assert not loud.ax_marg_y.hide_yticklabels


def _face_box(grid):
    """Pixel box of the joint plotting area, read from its face patch."""
    match = re.search(
        r'<rect x="(-?\d+)" y="(-?\d+)" width="(\d+)" height="(\d+)" '
        r'opacity="1" fill="#FF0000"',
        grid.savefig(None, format="svg").decode(),
    )
    assert match is not None
    return tuple(int(v) for v in match.groups())


def test_jointplot_keeps_its_layout_when_the_joint_gets_an_aspect():
    """A fixed aspect shrinks the joint box around its rectangle."""
    x, y = _data()
    grid = plt.jointplot(x, y)
    grid.ax_joint.set_facecolor("red")
    before = grid.ax_joint.get_position().bounds
    plain_panel = grid.ax_joint._render_bounds(100)
    plain = _face_box(grid)
    grid.ax_joint.set_aspect("equal")
    assert grid.ax_joint.get_aspect() == 1.0
    assert grid.ax_joint.get_position().bounds == before
    # The exact panel must not fall back to the roomier legacy margins.
    assert grid.ax_joint._render_bounds(100) == pytest.approx(plain_panel)
    box = _face_box(grid)
    assert box[2] <= plain[2] and box[3] <= plain[3]
    # Only the axis that misses the aspect shrinks, and the box stays centred
    # on the rectangle, so the marginals keep sharing its span.
    assert box[2] == plain[2] or box[3] == plain[3]
    assert abs((box[0] - plain[0])
               - (plain[0] + plain[2] - box[0] - box[2])) <= 2
    assert abs((box[1] - plain[1])
               - (plain[1] + plain[3] - box[1] - box[3])) <= 2
    # Nothing may vanish from the figure.
    width, height, rows = decode_png_rgba(grid.savefig(None, format="png"))

    def ink(top, bottom, left, right):
        return sum(1 for row in rows[top:bottom]
                   for i in range(left * 4, right * 4, 4)
                   if min(row[i], row[i + 1], row[i + 2]) < 200)

    assert ink(0, int(height * 0.2), 0, width) > 0, "the top marginal did not draw"
    assert ink(int(height * 0.2), height, int(width * 0.85), width) > 0, (
        "the right marginal did not draw")
    assert ink(int(height * 0.3), int(height * 0.7), int(width * 0.2), int(width * 0.6)) > 0


def test_jointplot_saves_a_png_and_draws_the_top_marginal():
    x, y = _data(200)
    grid = plt.jointplot(x, y)
    data = grid.savefig(None, format="png")
    assert data[:8] == b"\x89PNG\r\n\x1a\n"
    height, rows = decode_png_rgba(data)[1:]
    band = rows[: max(1, int(height * 0.2))]
    ink = sum(1 for row in band for i in range(0, len(row), 4)
              if min(row[i], row[i + 1], row[i + 2]) < 200)
    assert ink > 0, "the top marginal did not draw"


def test_jointplot_hex_kind_bins_into_hexagons():
    x, y = _data()
    grid = plt.jointplot(x, y, kind="hex", joint_kws={"gridsize": 8})
    cells = [band for band in grid.ax_joint.bands if "cells" in band]
    assert len(cells) == 1
    assert cells[0]["cells"] > 0


def test_jointplot_kde_kind_draws_bivariate_contours():
    x, y = _data()
    grid = plt.jointplot(x, y, kind="kde",
                         joint_kws={"points": 30, "levels": 5})
    assert len(grid.ax_joint.contours) == 1
    entry = grid.ax_joint.contours[0]
    assert not entry["filled"]
    assert np.asarray(entry["z"]).shape == (30, 30)
    assert float(np.max(entry["z"])) > 0.0
    filled = plt.jointplot(x, y, kind="kde",
                           joint_kws={"fill": True, "points": 20})
    assert filled.ax_joint.contours[0]["filled"]
    assert len(filled.ax_joint.contours[0]["levels"]) >= 2


def test_jointplot_reg_kind_fits_a_line_with_a_confidence_band():
    x, y = _data()
    grid = plt.jointplot(x, y, kind="reg",
                         joint_kws={"line_kws": {"label": "fit"}})
    assert len(grid.ax_joint.scatter_pts) == 1
    assert len(grid.ax_joint.lines) == 1
    assert len(grid.ax_joint.bands) == 1
    line = grid.ax_joint.lines[0]
    assert line["label"] == "fit"
    slope, intercept = np.polyfit(x, y, 1)
    xs, ys = np.asarray(line["x"]), np.asarray(line["y"])
    assert xs.min() == pytest.approx(x.min())
    assert xs.max() == pytest.approx(x.max())
    assert np.allclose(ys, intercept + slope * xs)
    band = grid.ax_joint.bands[0]
    assert band["alpha"] == pytest.approx(0.25)
    # The band spans the same x range and is symmetric around the fit.
    bx = np.asarray(band["x"])
    by = np.asarray(band["y"])
    half = len(bx) // 2
    assert np.allclose(bx[:half], bx[half:][::-1])
    assert np.all(by[:half] <= ys + 1e-12)
    assert np.all(by[half:][::-1] >= ys - 1e-12)


def test_jointplot_reg_kind_takes_ci_and_rejects_bad_levels():
    x, y = _data()
    plain = plt.jointplot(x, y, kind="reg", joint_kws={"ci": None})
    assert not plain.ax_joint.bands
    assert len(plain.ax_joint.lines) == 1
    with pytest.raises(ValueError, match="ci"):
        plt.jointplot(x, y, kind="reg", joint_kws={"ci": 150})


def test_jointplot_hist_still_rejects_hue_and_kde_needs_two_points():
    with pytest.raises(ValueError, match="hue works"):
        plt.jointplot([1.0, 2.0], [1.0, 2.0], kind="kde",
                      hue=np.array(["a", "b"]))
    with pytest.raises(ValueError, match="two points"):
        plt.jointplot([1.0], [2.0], kind="kde")

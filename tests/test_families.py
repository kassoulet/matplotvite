"""Regression and density plot families."""
from __future__ import annotations

import matplotvite as plt
import numpy as np
import pytest


@pytest.fixture(autouse=True)
def _close_figures():
    yield
    plt.close("all")


def _regression_data(seed=0):
    rng = np.random.default_rng(seed)
    x = np.linspace(0.0, 4.0, 30)
    y = 2.0 * x + 1.0 + rng.normal(scale=0.4, size=x.size)
    return x, y


def test_regplot_draws_scatter_line_and_band_in_one_colour():
    x, y = _regression_data()
    fig, ax = plt.subplots()
    result = plt.regplot(x, y, ax=ax, color="red", label="fit")
    assert result is ax
    assert len(ax.scatter_pts) == 1 and len(ax.lines) == 1 and len(ax.bands) == 1
    assert ax.scatter_pts[0]["colors"] == ["#ff0000"]
    line = ax.lines[0]
    assert line["color"] == "#ff0000" and line["label"] == "fit"
    xs = np.asarray(line["x"], dtype=float)
    ys = np.asarray(line["y"], dtype=float)
    slope, intercept = np.polyfit(xs, ys, 1)
    assert slope == pytest.approx(2.0, abs=0.1)
    assert intercept == pytest.approx(1.0, abs=0.25)
    # The line spans the padded current x limits by default, so it runs
    # beyond the data range on both sides.
    assert xs.min() < x.min() and xs.max() > x.max()
    band = ax.bands[0]
    assert band["color"] == "#ff0000"
    band_x = np.asarray(band["x"], dtype=float)
    assert band_x.min() <= x.min() and band_x.max() >= x.max()
    fig.savefig(format="png")


def test_regplot_truncate_and_named_columns():
    data = {"a": np.arange(6.0), "b": 3.0 * np.arange(6.0) - 2.0}
    ax = plt.regplot("a", "b", data=data, truncate=True)
    xs = np.asarray(ax.lines[0]["x"], dtype=float)
    assert xs.min() == 0.0 and xs.max() == 5.0
    ys = np.asarray(ax.lines[0]["y"], dtype=float)
    assert ys[0] == pytest.approx(-2.0)
    assert ys[-1] == pytest.approx(13.0)
    # No explicit ax: the helper creates and returns the current axes.
    assert ax is plt.gca()


def test_regplot_options_hide_parts_and_style_artists():
    x, y = _regression_data()
    fig, ax = plt.subplots()
    plt.regplot(x, y, ax=ax, ci=None, scatter=False, line_kws={"linewidth": 3})
    assert len(ax.bands) == 0 and len(ax.scatter_pts) == 0
    assert ax.lines[0]["linewidth"] == 3
    fig, ax = plt.subplots()
    plt.regplot(x, y, ax=ax, fit_reg=False, marker="s",
                scatter_kws={"s": 15})
    assert len(ax.lines) == 0 and len(ax.bands) == 0
    assert ax.scatter_pts[0]["marker"] == "s"
    assert ax.scatter_pts[0]["sizes"][0] == 15


def test_kdeplot_univariate_curve_and_options():
    rng = np.random.default_rng(1)
    x = rng.normal(size=120)
    fig, ax = plt.subplots()
    result = plt.kdeplot(x, ax=ax, color="red", label="density", points=50)
    assert result is ax and len(ax.lines) == 1
    line = ax.lines[0]
    assert line["color"] == "#ff0000" and line["label"] == "density"
    grid = np.asarray(line["x"], dtype=float)
    density = np.asarray(line["y"], dtype=float)
    assert len(grid) == 50 and grid.min() == pytest.approx(x.min())
    assert grid.max() == pytest.approx(x.max())
    assert np.trapezoid(density, grid) == pytest.approx(1.0, abs=0.02)
    assert density.min() >= 0.0
    fig.savefig(format="png")
    plt.close("all")

    filled = plt.kdeplot(x, fill=True, cumulative=True, color="blue")
    assert len(filled.bands) == 1 and len(filled.lines) == 1
    assert filled.bands[0]["color"] == "#0000ff"
    curve = np.asarray(filled.lines[0]["y"], dtype=float)
    assert curve[0] == 0.0 and curve[-1] == pytest.approx(1.0)
    assert np.all(np.diff(curve) >= -1e-9)
    assert filled is plt.gca()
    plt.close("all")


def test_kdeplot_hue_groups_and_legend():
    rng = np.random.default_rng(2)
    data = {"v": rng.normal(size=80),
            "g": ["a" if index % 2 == 0 else "b" for index in range(80)]}
    ax = plt.kdeplot("v", data=data, hue="g", palette=["red", "blue"])
    assert [(line["label"], line["color"]) for line in ax.lines] == [
        ("a", "#ff0000"), ("b", "#0000ff")]
    assert ax.get_legend() is not None
    plt.close("all")


def test_kdeplot_bivariate_contours_and_fill():
    rng = np.random.default_rng(3)
    x = rng.normal(size=60)
    y = 0.5 * x + rng.normal(size=60)
    ax = plt.kdeplot(x, y, points=20, levels=4)
    assert len(ax.contours) == 1
    entry = ax.contours[0]
    assert not entry["filled"]
    assert np.asarray(entry["z"]).shape == (20, 20)
    assert float(np.max(entry["z"])) > 0.0
    assert len(entry["levels"]) == 4
    plt.close("all")

    filled = plt.kdeplot(x, y, fill=True, points=15)
    assert filled.contours[0]["filled"]
    plt.close("all")

    hue = np.where(np.arange(60) % 2 == 0, "a", "b")
    split = plt.kdeplot(x, y, hue=hue, points=12, legend=False)
    assert len(split.contours) == 2
    plt.close("all")


def test_kdeplot_validates_inputs():
    with pytest.raises(ValueError, match="needs x data"):
        plt.kdeplot(None)
    with pytest.raises(ValueError, match="same length"):
        plt.kdeplot([1.0, 2.0, 3.0], [1.0, 2.0])
    with pytest.raises(ValueError, match="one value per point"):
        plt.kdeplot([1.0, 2.0, 3.0], hue=["a", "b"])
    with pytest.raises(ValueError, match="univariate"):
        plt.kdeplot([1.0, 2.0, 3.0], [1.0, 2.0, 4.0], cumulative=True)
    with pytest.raises(ValueError, match="two points"):
        plt.kdeplot([1.0], [2.0])


def test_lineplot_estimates_repeated_x_and_draws_ci_band():
    rng = np.random.default_rng(4)
    x = np.repeat(np.arange(5.0), 8)
    y = 2.0 * x + rng.normal(size=x.size)
    fig, ax = plt.subplots()
    result = plt.lineplot(x, y, ax=ax, color="red", label="mean", seed=7)
    assert result is ax and len(ax.lines) == 1 and len(ax.bands) == 1
    line = ax.lines[0]
    assert line["label"] == "mean" and line["color"] == "#ff0000"
    xs = np.asarray(line["x"], dtype=float)
    ys = np.asarray(line["y"], dtype=float)
    assert xs.tolist() == [0.0, 1.0, 2.0, 3.0, 4.0]
    for index, value in enumerate(xs):
        assert ys[index] == pytest.approx(y[x == value].mean())
    band = ax.bands[0]
    assert band["color"] == "#ff0000" and band["alpha"] == pytest.approx(0.2)
    band_y = np.asarray(band["y"], dtype=float)
    assert band_y.min() < ys.min() and band_y.max() > ys.max()
    # The same seed gives the same bootstrap band.
    fig2, ax2 = plt.subplots()
    plt.lineplot(x, y, ax=ax2, color="red", seed=7)
    assert np.asarray(ax2.bands[0]["y"]).tolist() == band_y.tolist()
    # Median estimates, unsorted x order and a hidden band.
    fig3, ax3 = plt.subplots()
    plt.lineplot([2.0, 1.0, 2.0, 1.0], [4.0, 1.0, 8.0, 5.0], ax=ax3,
                 estimator="median", sort=False, errorbar=None)
    assert np.asarray(ax3.lines[0]["x"]).tolist() == [2.0, 1.0]
    assert np.asarray(ax3.lines[0]["y"]).tolist() == [6.0, 3.0]
    assert len(ax3.bands) == 0


def test_lineplot_hue_style_palette_and_legend():
    x = np.repeat(np.arange(4.0), 6)
    y = np.tile(np.arange(6.0), 4)
    data = {
        "x": x,
        "y": y,
        "group": ["a" if index % 2 == 0 else "b" for index in range(x.size)],
        "kind": ["s1" if index % 3 == 0 else "s2" for index in range(x.size)],
    }
    fig, ax = plt.subplots()
    plt.lineplot("x", "y", data=data, hue="group", style="kind",
                 palette=["red", "blue"], ax=ax, seed=1)
    assert len(ax.lines) == 4 and len(ax.bands) == 4
    labels = {line["label"] for line in ax.lines}
    assert labels == {"a, s1", "a, s2", "b, s1", "b, s2"}
    assert {line["color"] for line in ax.lines} == {"#ff0000", "#0000ff"}
    assert len({line["linestyle"] for line in ax.lines}) == 2
    assert ax.legend_title == "group"
    # Missing values are dropped before grouping, and x defaults to the index.
    fig2, ax2 = plt.subplots()
    plt.lineplot(y=[1.0, 3.0, 5.0], ax=ax2, errorbar=None)
    assert np.asarray(ax2.lines[0]["x"]).tolist() == [0.0, 1.0, 2.0]
    assert np.asarray(ax2.lines[0]["y"]).tolist() == [1.0, 3.0, 5.0]


def test_lineplot_errorbar_modes_and_validation():
    x = np.repeat([0.0, 1.0], 4)
    y = np.array([0.0, 2.0, 4.0, 6.0, 10.0, 12.0, 14.0, 16.0])
    fig, ax = plt.subplots()
    plt.lineplot(x, y, ax=ax, errorbar=("sd", 1.0))
    line_y = np.asarray(ax.lines[0]["y"], dtype=float)
    band_y = np.asarray(ax.bands[0]["y"], dtype=float)
    assert line_y.tolist() == [3.0, 13.0]
    assert band_y.max() - band_y.min() > 4.0
    fig2, ax2 = plt.subplots()
    plt.lineplot(x, y, ax=ax2, ci=90, n_boot=50, seed=0)
    assert len(ax2.bands) == 1
    with pytest.raises(ValueError, match="same length"):
        plt.lineplot([1.0, 2.0], [1.0])
    with pytest.raises(ValueError, match="needs y data"):
        plt.lineplot([1.0, 2.0])
    with pytest.raises(ValueError, match="unsupported estimator"):
        plt.lineplot(x, y, estimator="nope")
    with pytest.raises(ValueError, match="unsupported errorbar"):
        plt.lineplot(x, y, errorbar="nope")
    with pytest.raises(ValueError, match="unsupported err_style"):
        plt.lineplot(x, y, err_style="bars")
    with pytest.raises(ValueError, match="hue must have one value"):
        plt.lineplot(x, y, hue=["a"])


def _categorical_data(seed=5):
    rng = np.random.default_rng(seed)
    return {
        "cat": np.repeat(["A", "B"], 12),
        "val": np.concatenate([
            rng.normal(loc=0.0, scale=1.0, size=12),
            rng.normal(loc=2.0, scale=0.7, size=12),
        ]),
        "grp": np.tile(["x", "y"], 12),
    }


def test_violinplot_long_form_groups_inner_marks_and_orientation():
    data = _categorical_data()
    fig, ax = plt.subplots()
    result = plt.violinplot(data=data, x="cat", y="val", hue="grp",
                            palette=["red", "blue"], saturation=1.0,
                            inner="quart", ax=ax)
    assert result is ax and len(ax.bands) == 4
    assert len(ax.lines) > len(ax.bands)
    assert {band["color"] for band in ax.bands} == {"#ff0000", "#0000ff"}
    assert ax.legend_title == "grp"
    assert ax.get_legend() is not None
    assert [label.get_text() if hasattr(label, "get_text") else label
            for label in ax.get_xticklabels()] == ["A", "B"]
    # Split violins use two halves and horizontal orientation puts bodies on
    # the x axis with categories on y.
    fig2, ax2 = plt.subplots()
    plt.violinplot(x=data["cat"], y=data["val"], hue=data["grp"],
                   split=True, ax=ax2)
    assert len(ax2.bands) == 4
    fig3, ax3 = plt.subplots()
    plt.violinplot(x=data["val"], y=data["cat"], orientation="horizontal",
                   ax=ax3)
    assert len(ax3.bands) == 2
    # Classic Matplotlib-style datasets still return the body dictionary, and
    # wide-form data draws one violin per column.
    fig4, ax4 = plt.subplots()
    out = ax4.violinplot([1.0, 2.0, 3.0])
    assert len(out["bodies"]) == 1
    fig5, ax5 = plt.subplots()
    plt.violinplot(data={"a": [1.0, 2.0, 3.0, 4.0],
                         "b": [2.0, 3.0, 4.0, 5.0]}, ax=ax5)
    assert len(ax5.bands) == 2


def test_violinplot_inner_modes_and_validation():
    data = _categorical_data(6)
    for inner in ("box", "quart", "point", "stick", None):
        fig, ax = plt.subplots()
        plt.violinplot(data=data, x="cat", y="val", inner=inner, ax=ax)
        assert len(ax.bands) == 2
    fig, ax = plt.subplots()
    plt.violinplot(data=data, x="cat", y="val", hue="grp", split=True,
                   fill=False, ax=ax)
    assert len(ax.bands) == 0
    with pytest.raises(ValueError, match="split violins require"):
        plt.violinplot(x=["a", "a", "b", "b"], y=[1.0, 2.0, 3.0, 4.0],
                       hue=["g1", "g2", "g3", "g3"], split=True)
    with pytest.raises(ValueError, match="unsupported inner"):
        plt.violinplot(data=data, x="cat", y="val", inner="nope")
    with pytest.raises(ValueError, match="width must be positive"):
        plt.violinplot(data=data, x="cat", y="val", width=0)
    with pytest.raises(ValueError, match="hue must have one value"):
        plt.violinplot(x=["a", "b"], y=[1.0, 2.0], hue=["g1"])
    with pytest.raises(ValueError, match="needs one numeric"):
        plt.violinplot(x=["a", "b"], y=["c", "d"])


def test_stripplot_jitter_hue_dodge_and_horizontal():
    data = _categorical_data(7)
    fig, ax = plt.subplots()
    result = plt.stripplot(data=data, x="cat", y="val", hue="grp",
                           palette=["red", "blue"], dodge=True, ax=ax, seed=3)
    assert result is ax and len(ax.scatter_pts) == 4
    assert {entry["colors"][0] for entry in ax.scatter_pts} == {"#ff0000", "#0000ff"}
    assert ax.legend_title == "grp" and ax.get_legend() is not None
    labels = [line for line in ax.scatter_pts if line.get("label")]
    assert {entry["label"] for entry in labels} == {"x", "y"}
    xs_first = np.asarray(ax.scatter_pts[0]["x"], dtype=float)
    assert np.ptp(xs_first) > 0.0
    # Same seed reproduces the jitter; jitter=False puts every point on the
    # category centre.
    fig2, ax2 = plt.subplots()
    plt.stripplot(x=data["cat"], y=data["val"], hue=data["grp"],
                  dodge=True, ax=ax2, seed=3)
    assert np.asarray(ax2.scatter_pts[0]["x"]).tolist() == xs_first.tolist()
    fig3, ax3 = plt.subplots()
    plt.stripplot(x=data["cat"], y=data["val"], jitter=False, ax=ax3)
    assert set(np.asarray(ax3.scatter_pts[0]["x"], dtype=float)) == {0.0}
    fig4, ax4 = plt.subplots()
    plt.stripplot(x=data["val"], y=data["cat"], ax=ax4, jitter=False)
    assert len(ax4.scatter_pts) == 2


def test_swarmplot_spreads_duplicates_and_validates():
    x = ["a", "a", "a", "b", "b"]
    y = [1.0, 1.0, 2.0, 3.0, 3.0]
    fig, ax = plt.subplots()
    result = plt.swarmplot(x=x, y=y, ax=ax)
    assert result is ax and len(ax.scatter_pts) == 2
    offsets = np.asarray(ax.scatter_pts[0]["x"], dtype=float)
    assert np.ptp(offsets) > 0.0
    assert np.all(np.abs(offsets) <= 0.5)
    fig2, ax2 = plt.subplots()
    plt.swarmplot(x=x, y=y, ax=ax2)
    assert np.asarray(ax2.scatter_pts[0]["x"]).tolist() == offsets.tolist()
    fig3, ax3 = plt.subplots()
    plt.swarmplot(x=x, y=y, hue=["u", "v", "u", "v", "u"],
                  dodge=True, palette=["red", "blue"], ax=ax3)
    assert len(ax3.scatter_pts) == 4
    with pytest.raises(ValueError, match="same length"):
        plt.swarmplot(x=["a", "b"], y=[1.0])
    with pytest.raises(ValueError, match="x must be numeric"):
        plt.stripplot(x=["a", "b"])


def test_heatmap_draws_image_labels_annotations_and_grid():
    values = np.array([[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]])
    fig, ax = plt.subplots()
    result = plt.heatmap(values, annot=True, fmt=".1f", cmap="viridis",
                         linewidths=0.5, ax=ax, xticklabels=["a", "b", "c"],
                         yticklabels=["r1", "r2"])
    assert result is ax and len(ax.images) == 1
    assert [t.get_text() for t in ax.get_xticklabels()] == ["a", "b", "c"]
    assert [t.get_text() for t in ax.get_yticklabels()] == ["r1", "r2"]
    assert [t.get_text() for t in ax.texts] == [
        "1.0", "2.0", "3.0", "4.0", "5.0", "6.0"]
    # Two rows and three columns: 3 horizontal + 4 vertical cell borders.
    assert len(ax.lines) == 7
    fig.savefig(format="png")
    plt.close("all")


def test_heatmap_mask_center_robust_and_colorbar():
    values = np.array([[1.0, 2.0], [3.0, 100.0]])
    mask = np.array([[False, True], [False, False]])
    fig, ax = plt.subplots()
    plt.heatmap(values, mask=mask, annot=True, fmt=".0f", center=0.0,
                cbar=False, square=True, ax=ax)
    assert ax.images[0].get_clim() == (-100.0, 100.0)
    assert len(ax.patches) == 1
    assert [t.get_text() for t in ax.texts] == ["1", "3", "100"]
    assert ax._colorbar is None
    fig.savefig(format="png")
    plt.close("all")

    fig, ax = plt.subplots()
    plt.heatmap(values, robust=True, cbar=True, ax=ax)
    lo, hi = ax.images[0].get_clim()
    assert hi < 100.0 and lo >= 1.0
    assert ax._colorbar is not None
    plt.close("all")


def test_heatmap_annot_array_labels_and_validation():
    values = np.array([[1.0, 2.0], [3.0, 4.0]])
    fig, ax = plt.subplots()
    plt.heatmap(values, annot=[["a", "b"], ["c", "d"]],
                xticklabels=False, yticklabels=False, ax=ax)
    assert [t.get_text() for t in ax.texts] == ["a", "b", "c", "d"]
    assert len(ax.get_xticks()) == 0 and len(ax.get_yticks()) == 0
    plt.close("all")

    class Frame:
        def __init__(self):
            self.columns = ["A", "B"]
            self.index = ["r1", "r2"]

        def __array__(self, dtype=None, copy=None):
            return np.asarray(values, dtype=dtype)

    fig, ax = plt.subplots()
    plt.heatmap(Frame(), cbar=False, ax=ax)
    assert [t.get_text() for t in ax.get_xticklabels()] == ["A", "B"]
    assert [t.get_text() for t in ax.get_yticklabels()] == ["r1", "r2"]
    plt.close("all")

    with pytest.raises(ValueError, match="2-D array"):
        plt.heatmap([1.0, 2.0])
    with pytest.raises(ValueError, match="mask must have the same shape"):
        plt.heatmap(values, mask=[[True]])
    with pytest.raises(ValueError, match="annot must be a bool"):
        plt.heatmap(values, annot=[["a"]])
    with pytest.raises(ValueError, match="xticklabels must have 2 labels"):
        plt.heatmap(values, xticklabels=["only"])


def test_barplot_estimates_hue_dodge_and_error_bars():
    data = _categorical_data(8)
    fig, ax = plt.subplots()
    result = plt.barplot(data=data, x="cat", y="val", hue="grp",
                         palette=["red", "blue"], saturation=1.0,
                         ax=ax, seed=1)
    assert result is ax and len(ax.bars) == 4 and len(ax.errors) == 4
    centres = [float(bar["left"][0] + bar["width"][0] / 2.0)
               for bar in ax.bars]
    assert centres == pytest.approx([-0.2, 0.2, 0.8, 1.2])
    assert {bar["colors"][0] for bar in ax.bars} == {"#ff0000", "#0000ff"}
    for index, (cat, grp) in enumerate(
            [("A", "x"), ("A", "y"), ("B", "x"), ("B", "y")]):
        mask = (data["cat"] == cat) & (data["grp"] == grp)
        assert ax.bars[index]["height"][0] == pytest.approx(
            data["val"][mask].mean())
        entry = ax.errors[index]
        assert entry[0][0] == pytest.approx(centres[index])
        assert entry[1][0] == pytest.approx(ax.bars[index]["height"][0])
        assert entry[2][0] > 0.0 and entry[3][0] > 0.0
    assert ax.legend_title == "grp" and ax.get_legend() is not None
    assert [label.get_text() if hasattr(label, "get_text") else label
            for label in ax.get_xticklabels()] == ["A", "B"]
    # Repeated x values are reduced to their estimate; dodge=False stacks the
    # hue groups on the category centre, and sd errors are symmetric.
    fig2, ax2 = plt.subplots()
    plt.barplot(x=["a", "a", "b", "b", "a"], y=[1.0, 3.0, 5.0, 9.0, 6.0],
                estimator="median", errorbar=("sd", 1.0), ax=ax2)
    assert [bar["height"][0] for bar in ax2.bars] == pytest.approx([3.0, 7.0])
    first_error = ax2.errors[0]
    expected = float(np.std([1.0, 3.0, 6.0], ddof=1))
    assert first_error[2][0] == pytest.approx(expected)
    assert first_error[3][0] == pytest.approx(expected)
    fig3, ax3 = plt.subplots()
    plt.barplot(data=data, x="cat", y="val", hue="grp", dodge=False,
                errorbar=None, ax=ax3)
    centres = [float(bar["left"][0] + bar["width"][0] / 2.0)
               for bar in ax3.bars]
    assert centres == pytest.approx([0.0, 0.0, 1.0, 1.0])
    assert len(ax3.errors) == 0
    fig4, ax4 = plt.subplots()
    plt.barplot(data=data, x="val", y="cat", orient="h", ax=ax4)
    assert len(ax4.bars) == 2 and ax4.bars[0]["vertical"] is False
    fig.savefig(format="png")


def test_barplot_validates_inputs():
    data = _categorical_data(9)
    with pytest.raises(ValueError, match="width must be positive"):
        plt.barplot(data=data, x="cat", y="val", width=0)
    with pytest.raises(ValueError, match="gap must be non-negative"):
        plt.barplot(data=data, x="cat", y="val", gap=-0.1)
    with pytest.raises(ValueError, match="unsupported errorbar"):
        plt.barplot(data=data, x="cat", y="val", errorbar="nope")
    with pytest.raises(ValueError, match="unsupported estimator"):
        plt.barplot(data=data, x="cat", y="val", estimator="nope")
    with pytest.raises(ValueError, match="hue must have one value"):
        plt.barplot(x=["a", "b"], y=[1.0, 2.0], hue=["g1"])


def test_pointplot_lines_markers_error_bars_and_orientation():
    data = _categorical_data(10)
    fig, ax = plt.subplots()
    result = plt.pointplot(data=data, x="cat", y="val", hue="grp",
                           palette=["red", "blue"], saturation=1.0,
                           dodge=True, ax=ax, seed=2, capsize=0.2)
    assert result is ax and len(ax.lines) == 2 and len(ax.errors) == 2
    labels = [line["label"] for line in ax.lines]
    assert labels == ["x", "y"]
    assert {line["color"] for line in ax.lines} == {"#ff0000", "#0000ff"}
    for line in ax.lines:
        assert line["marker"] == "o" and line["linestyle"] == "-"
    for index, line in enumerate(ax.lines):
        grp = ("x", "y")[index]
        assert np.asarray(line["x"], dtype=float).tolist() == pytest.approx(
            [-0.2 + index * 0.4, 0.8 + index * 0.4])
        for cat in ("A", "B"):
            mask = (data["cat"] == cat) & (data["grp"] == grp)
            assert float(line["y"][0 if cat == "A" else 1]) == pytest.approx(
                data["val"][mask].mean())
        entry = ax.errors[index]
        assert len(entry[0]) == 2
        assert np.all(np.asarray(entry[2]) > 0.0)
        assert entry[7] == pytest.approx(0.2 * 1.4)
    assert ax.legend_title == "grp" and ax.get_legend() is not None
    # No hue: one line, no error bars when hidden, marker/linestyle options.
    fig2, ax2 = plt.subplots()
    plt.pointplot(x=["a", "a", "b", "b"], y=[2.0, 4.0, 5.0, 9.0],
                  errorbar=None, marker="s", linestyle="--", label="est",
                  ax=ax2)
    assert len(ax2.lines) == 1 and len(ax2.errors) == 0
    line = ax2.lines[0]
    assert line["label"] == "est" and line["marker"] == "s"
    assert line["linestyle"] == "--"
    assert np.asarray(line["y"], dtype=float).tolist() == [3.0, 7.0]
    # Horizontal orientation puts the numeric estimates on x.
    fig3, ax3 = plt.subplots()
    plt.pointplot(data=data, x="val", y="cat", orient="h",
                  errorbar=("se", 1.0), ax=ax3)
    line = ax3.lines[0]
    assert np.asarray(line["y"], dtype=float).tolist() == [0.0, 1.0]
    assert len(ax3.errors) == 1
    fig.savefig(format="png")
    with pytest.raises(ValueError, match="unsupported errorbar"):
        plt.pointplot(data=data, x="cat", y="val", errorbar="nope")
    with pytest.raises(ValueError, match="unsupported estimator"):
        plt.pointplot(data=data, x="cat", y="val", estimator="nope")


def test_histplot_statistics_stacking_dodge_and_fill():
    x = [0.5, 1.5, 2.5, 3.5, 1.5, 2.5, 3.5, 3.7]
    hue = ["a"] * 4 + ["b"] * 4
    options = dict(x="val", hue="group", data={"val": x, "group": hue},
                   bins=4, binrange=(0, 4), palette=["red", "blue"])
    fig, ax = plt.subplots()
    result = plt.histplot(**options, ax=ax)
    assert result is ax and len(ax.bars) == 2
    assert [bar["colors"][0] for bar in ax.bars] == ["#ff0000", "#0000ff"]
    assert [bar["height"].tolist() for bar in ax.bars] == [
        [1.0, 1.0, 1.0, 1.0], [0.0, 1.0, 1.0, 2.0]]
    assert ax.legend_title == "group" and ax.get_legend() is not None
    assert ax.get_ylabel() == "Count"
    fig2, ax2 = plt.subplots()
    plt.histplot(**options, stat="density", ax=ax2)
    widths = np.asarray(ax2.bars[0]["width"], dtype=float)
    total_area = sum(float(np.sum(np.asarray(bar["height"]) * widths))
                     for bar in ax2.bars)
    assert total_area == pytest.approx(1.0)
    fig3, ax3 = plt.subplots()
    plt.histplot(**options, stat="probability", common_norm=False, ax=ax3)
    assert sum(float(np.sum(bar["height"])) for bar in ax3.bars) == 2.0
    fig4, ax4 = plt.subplots()
    plt.histplot(**options, stat="percent", cumulative=True, ax=ax4)
    assert [bar["height"][-1] for bar in ax4.bars] == pytest.approx(
        [50.0, 50.0])
    # Stacking puts the second group on top of the first, and fill makes every
    # bin reach height 1.
    fig5, ax5 = plt.subplots()
    plt.histplot(x=x, hue=hue, bins=4, binrange=(0, 4), multiple="stack",
                 ax=ax5)
    assert np.asarray(ax5.bars[1]["bottom"]).tolist() == [
        1.0, 1.0, 1.0, 1.0]
    fig6, ax6 = plt.subplots()
    plt.histplot(x=x, hue=hue, bins=4, binrange=(0, 4), multiple="fill",
                 ax=ax6)
    tops = np.asarray(ax6.bars[0]["bottom"]) + np.asarray(ax6.bars[0]["height"])
    tops += np.asarray(ax6.bars[1]["height"])
    assert tops == pytest.approx([1.0, 1.0, 1.0, 1.0])
    assert ax6.get_ylabel() == "Proportion"
    assert np.asarray(ax6.bars[0]["height"])[3] == pytest.approx(1.0 / 3.0)
    # Dodge places the hue bars side by side inside each bin.
    fig7, ax7 = plt.subplots()
    plt.histplot(x=x, hue=hue, bins=4, binrange=(0, 4), multiple="dodge",
                 shrink=1.0, ax=ax7)
    assert ax7.bars[0]["width"][0] == pytest.approx(0.5)
    left_a = float(ax7.bars[0]["left"][0])
    left_b = float(ax7.bars[1]["left"][0])
    assert left_b - left_a == pytest.approx(0.5)
    # Horizontal orientation and wide-form data work too.
    fig8, ax8 = plt.subplots()
    plt.histplot(y=[1.0, 2.0, 2.0, 3.0], bins=2, ax=ax8)
    assert len(ax8.bars) == 1 and ax8.bars[0]["vertical"] is False
    fig9, ax9 = plt.subplots()
    plt.histplot(data={"A": [1.0, 2.0, 2.0, 3.0], "B": [2.0, 3.0, 3.0, 4.0]},
                 bins=3, stat="probability", ax=ax9)
    assert len(ax9.bars) == 2 and ax9.get_legend() is not None
    fig.savefig(format="png")


def test_histplot_validates_inputs():
    with pytest.raises(ValueError, match="needs data, x or y"):
        plt.histplot()
    with pytest.raises(ValueError, match="not both x and y"):
        plt.histplot(x=[1.0, 2.0], y=[1.0, 2.0])
    with pytest.raises(ValueError, match="x must be numeric"):
        plt.histplot(x=["a", "b"])
    with pytest.raises(ValueError, match="unsupported stat"):
        plt.histplot(x=[1.0, 2.0], stat="nope")
    with pytest.raises(ValueError, match="unsupported element"):
        plt.histplot(x=[1.0, 2.0], element="step")
    with pytest.raises(ValueError, match="unsupported multiple"):
        plt.histplot(x=[1.0, 2.0], multiple="nope")
    with pytest.raises(ValueError, match="shrink must be in"):
        plt.histplot(x=[1.0, 2.0], shrink=0)
    with pytest.raises(ValueError, match="binwidth must be positive"):
        plt.histplot(x=[1.0, 2.0], binwidth=0)
    with pytest.raises(ValueError, match="binrange must be"):
        plt.histplot(x=[1.0, 2.0], binrange=(1.0, 1.0))
    with pytest.raises(ValueError, match="weights must match"):
        plt.histplot(x=[1.0, 2.0], weights=[1.0])
    with pytest.raises(ValueError, match="hue must have one value"):
        plt.histplot(x=[1.0, 2.0], hue=["a"])


def test_ecdfplot_statistics_hue_weights_and_orientation():
    x = [3.0, 1.0, 2.0, 2.0]
    fig, ax = plt.subplots()
    result = plt.ecdfplot(x=x, ax=ax)
    assert result is ax and len(ax.lines) == 1
    line = ax.lines[0]
    assert np.asarray(line["x"], dtype=float).tolist() == [1.0, 2.0, 2.0, 3.0]
    assert np.asarray(line["y"], dtype=float).tolist() == pytest.approx(
        [0.25, 0.5, 0.75, 1.0])
    assert line["linestyle"] == "-"
    for stat, last in (("count", 4.0), ("percent", 100.0),
                       ("probability", 1.0)):
        fig2, ax2 = plt.subplots()
        plt.ecdfplot(x=x, stat=stat, ax=ax2)
        assert float(ax2.lines[0]["y"][-1]) == pytest.approx(last)
    fig3, ax3 = plt.subplots()
    plt.ecdfplot(x=x, complementary=True, ax=ax3)
    ys = np.asarray(ax3.lines[0]["y"], dtype=float)
    assert ys[-1] == pytest.approx(0.0) and ys[0] == pytest.approx(0.75)
    fig4, ax4 = plt.subplots()
    plt.ecdfplot(x=[1.0, 2.0], weights=[1.0, 3.0], ax=ax4)
    assert np.asarray(ax4.lines[0]["y"], dtype=float).tolist() == pytest.approx(
        [0.25, 1.0])
    # Hue groups get one coloured labelled curve and a legend.
    fig5, ax5 = plt.subplots()
    plt.ecdfplot(data={"x": [1.0, 2.0, 3.0, 2.0, 3.0, 4.0],
                       "grp": ["a", "a", "a", "b", "b", "b"]},
                 x="x", hue="grp", stat="count",
                 palette=["red", "blue"], ax=ax5)
    assert len(ax5.lines) == 2
    assert [line["label"] for line in ax5.lines] == ["a", "b"]
    assert [line["color"] for line in ax5.lines] == ["#ff0000", "#0000ff"]
    assert ax5.legend_title == "grp" and ax5.get_legend() is not None
    assert float(ax5.lines[0]["y"][-1]) == pytest.approx(3.0)
    # y= numeric draws a horizontal curve, and wide-form data draws one per
    # column.
    fig6, ax6 = plt.subplots()
    plt.ecdfplot(y=[1.0, 2.0, 3.0], ax=ax6)
    assert np.asarray(ax6.lines[0]["x"], dtype=float).tolist() == pytest.approx(
        [1.0 / 3.0, 2.0 / 3.0, 1.0])
    assert np.asarray(ax6.lines[0]["y"], dtype=float).tolist() == [1.0, 2.0, 3.0]
    fig7, ax7 = plt.subplots()
    plt.ecdfplot(data={"A": [1.0, 2.0], "B": [2.0, 3.0]}, ax=ax7)
    assert len(ax7.lines) == 2 and ax7.get_legend() is not None
    fig.savefig(format="png")
    with pytest.raises(ValueError, match="needs data, x or y"):
        plt.ecdfplot()
    with pytest.raises(ValueError, match="unsupported stat"):
        plt.ecdfplot(x=[1.0, 2.0], stat="density")
    with pytest.raises(ValueError, match="x must be numeric"):
        plt.ecdfplot(x=["a", "b"])
    with pytest.raises(ValueError, match="weights must match"):
        plt.ecdfplot(x=[1.0, 2.0], weights=[1.0, 2.0, 3.0])


def test_regplot_drops_non_finite_pairs_and_validates():
    x = np.array([0.0, 1.0, np.nan, 2.0, 3.0])
    y = np.array([1.0, 3.0, 5.0, np.nan, 7.0])
    ax = plt.regplot(x, y)
    assert len(ax.scatter_pts[0]["x"]) == 3
    with pytest.raises(ValueError, match="both x and y"):
        plt.regplot(x, None)
    with pytest.raises(ValueError, match="same length"):
        plt.regplot([1.0, 2.0], [1.0, 2.0, 3.0])
    with pytest.raises(ValueError, match="at least two finite points"):
        plt.regplot([1.0, np.nan], [2.0, 3.0])
    with pytest.raises(ValueError, match="ci must be between 0 and 100"):
        plt.regplot([1.0, 2.0, 3.0], [1.0, 2.0, 3.0], ci=150)

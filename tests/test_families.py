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

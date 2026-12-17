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

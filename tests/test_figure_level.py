"""Figure-level Seaborn wrappers: relplot, displot, catplot and pairplot."""
from __future__ import annotations

import matplotvite as plt
import numpy as np
import pytest


@pytest.fixture(autouse=True)
def _close_figures():
    yield
    plt.close("all")


def _plot_data(count=40):
    rng = np.random.default_rng(4)
    x = np.linspace(0.0, 4.0, count)
    return {
        "x": x,
        "y": 2.0 * x + rng.normal(scale=0.3, size=count),
        "row": ["a" if index % 2 == 0 else "b" for index in range(count)],
        "col": ["u" if index < count // 2 else "v" for index in range(count)],
        "hue": ["m" if index % 3 == 0 else "f" for index in range(count)],
        "cat": ["p", "q", "r", "s"] * (count // 4),
    }


def test_relplot_scatter_facets_hue_and_palette():
    data = _plot_data()
    grid = plt.relplot(data, x="x", y="y", hue="hue", col="col",
                       palette=["red", "blue"], height=2.0)
    assert isinstance(grid, plt.FacetGrid)
    assert len(grid._cells) == 2
    for ax in grid._cells:
        # One scatter entry per hue group, with the palette colour.
        assert len(ax.scatter_pts) == 2
        assert [entry["colors"] for entry in ax.scatter_pts] == [
            ["#ff0000"], ["#0000ff"]]
        assert {entry["label"] for entry in ax.scatter_pts} == {"m", "f"}
    assert grid.figure._figure_legend is not None
    assert grid.figure._figure_legend["labels"] == ["m", "f"]
    assert grid.figure._figure_legend["title"] == "hue"
    assert grid.figure.savefig(format="png")[:4] == b"\x89PNG"


def test_relplot_line_kind_estimates_band_and_legend_control():
    data = _plot_data()
    grid = plt.relplot(data, x="x", y="y", hue="hue", col="col",
                       kind="line", errorbar=None, height=2.0)
    for ax in grid._cells:
        assert len(ax.lines) == 2
        assert {line["label"] for line in ax.lines} == {"m", "f"}
    assert grid.figure._figure_legend is not None
    hidden = plt.relplot(data, x="x", y="y", hue="hue", kind="line",
                         legend=False, height=2.0)
    assert hidden.figure._figure_legend is None
    plt.close("all")


def test_relplot_validates_kind_and_legend():
    data = _plot_data()
    with pytest.raises(ValueError, match="unsupported kind"):
        plt.relplot(data, x="x", y="y", kind="area")
    with pytest.raises(ValueError, match="unsupported legend"):
        plt.relplot(data, x="x", y="y", legend="sometimes")
    with pytest.raises(ValueError, match="pass hue as an argument"):
        plt.relplot(data, x="x", y="y", facet_kws={"hue": "hue"})


def test_displot_hist_kde_and_ecdf_kinds():
    data = _plot_data()
    hist = plt.displot(data, x="x", hue="hue", col="col", height=2.0)
    assert len(hist._cells) == 2
    for ax in hist._cells:
        assert len(ax.bars) == 2
        assert {bar["label"] for bar in ax.bars} == {"m", "f"}
    assert hist.figure._figure_legend is not None

    stacked = plt.displot(data, x="x", hue="hue", multiple="stack",
                          stat="density", height=2.0)
    assert len(stacked._cells[0].bars) == 2
    plt.close("all")

    kde = plt.displot(data, x="x", hue="hue", row="row", kind="kde",
                      height=2.0)
    assert len(kde._cells) == 2
    assert all(len(ax.lines) == 2 for ax in kde._cells)
    assert kde.figure._figure_legend is not None

    ecdf = plt.displot(data, x="x", hue="hue", kind="ecdf",
                       complementary=True, height=2.0)
    assert len(ecdf._cells[0].lines) == 2
    assert ecdf.figure._figure_legend is not None
    with pytest.raises(ValueError, match="unsupported kind"):
        plt.displot(data, x="x", kind="bar")


def test_catplot_kinds_facets_and_legends():
    data = _plot_data()
    strip = plt.catplot(data, x="cat", y="y", hue="hue", col="col",
                        kind="strip", seed=1, height=2.0)
    assert len(strip._cells) == 2
    assert all(len(ax.scatter_pts) >= 2 for ax in strip._cells)
    assert strip.figure._figure_legend is not None

    swarm = plt.catplot(data, x="cat", y="y", kind="swarm", height=2.0)
    assert swarm.figure._figure_legend is None
    assert len(swarm._cells[0].scatter_pts) >= 1

    bar = plt.catplot(data, x="cat", y="y", hue="hue", kind="bar",
                      height=2.0)
    assert bar.figure._figure_legend is not None
    assert len(bar._cells[0].bars) >= 2

    point = plt.catplot(data, x="cat", y="y", hue="hue", kind="point",
                        height=2.0)
    assert point.figure._figure_legend is not None
    assert len(point._cells[0].lines) == 2

    violin = plt.catplot(data, x="cat", y="y", hue="hue", kind="violin",
                         height=2.0)
    assert violin.figure._figure_legend is not None
    assert len(violin._cells[0].bands) >= 2
    assert violin.figure.savefig(format="png")[:4] == b"\x89PNG"

    with pytest.raises(ValueError, match="unsupported kind"):
        plt.catplot(data, x="cat", y="y", kind="box")


def test_pairplot_scatter_diag_hue_and_corner():
    data = _plot_data()
    grid = plt.pairplot(data, vars=["x", "y"], height=2.0)
    assert isinstance(grid, plt.PairGrid)
    assert grid.axes.shape == (2, 2)
    # Off-diagonal scatter cells and histogram diagonals.
    assert len(grid.axes[0, 1].scatter_pts) == 1
    assert len(grid.axes[1, 0].scatter_pts) == 1
    assert len(grid.axes[0, 0].bars) == 1
    assert len(grid.axes[1, 1].bars) == 1
    grid.savefig(format="png")

    hued = plt.pairplot(data, vars=["x", "y"], hue="hue", palette=["red", "blue"],
                        height=2.0)
    # With hue, the default diagonal is a KDE curve and cells split by hue.
    assert len(hued.axes[0, 1].scatter_pts) == 2
    assert len(hued.axes[0, 0].lines) == 2
    assert hued.figure._figure_legend is not None

    corner = plt.pairplot(data, vars=["x", "y"], corner=True, height=2.0)
    assert corner.axes[0, 1]._axis_off
    assert not corner.axes[1, 0]._axis_off
    corner.savefig(format="png")


def test_pairplot_reg_kind_and_validation():
    data = _plot_data()
    grid = plt.pairplot(data, vars=["x", "y"], kind="reg", diag_kind="kde",
                        height=2.0)
    assert len(grid.axes[0, 1].lines) == 1
    assert len(grid.axes[0, 1].bands) >= 1
    assert len(grid.axes[0, 0].lines) == 1
    assert grid.figure.savefig(format="png")[:4] == b"\x89PNG"
    assert grid.figure._figure_legend is None

    with pytest.raises(ValueError, match="data is required"):
        plt.pairplot()
    with pytest.raises(ValueError, match="unsupported kind"):
        plt.pairplot(data, vars=["x", "y"], kind="hex")
    with pytest.raises(ValueError, match="unsupported diag_kind"):
        plt.pairplot(data, vars=["x", "y"], diag_kind="box")

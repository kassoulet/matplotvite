"""FacetGrid and PairGrid: small multiples over one shared figure."""
from __future__ import annotations

import matplotvite as plt
import numpy as np
import pytest


def _facet_data():
    return {
        "x": np.arange(6.0),
        "y": np.arange(6.0) ** 2,
        "row": ["a", "a", "a", "b", "b", "b"],
        "col": [1, 1, 2, 2, 1, 1],
        "hue": ["u", "v", "u", "v", "u", "v"],
    }


def test_facet_grid_splits_rows_and_columns():
    data = _facet_data()
    seen = []

    def draw(x, ax=None, **kwargs):
        seen.append(list(x))
        ax.plot(x, label=kwargs.get("label"))

    grid = plt.FacetGrid(data, row="row", col="col")
    grid.map(draw, "x")
    assert grid.axes.shape == (2, 2)
    assert len(grid.axes.flat) == 4
    # Row a has x[0:2] in col 1 and x[2] in col 2; row b has x[4:6]
    # in col 1 and x[3] in col 2.
    assert seen == [[0.0, 1.0], [2.0], [4.0, 5.0], [3.0]]
    assert all(len(ax.lines) == 1 for ax in grid.axes.flat)
    assert grid.axes[0, 0].get_title() == ""
    plt.close("all")


def test_facet_grid_titles_and_axis_labels():
    data = _facet_data()
    grid = plt.FacetGrid(data, row="row", col="col")
    grid.set_titles()
    assert [ax.get_title() for ax in grid._cells] == [
        "1 | a", "2 | a", "1 | b", "2 | b"]
    grid.set_titles("{col_var}={col_name} row {row_name}")
    assert grid.axes[0, 0].get_title() == "col=1 row a"
    grid.set_axis_labels("x label", "y label")
    # Only the bottom row carries the x label, and only the left column the y.
    assert grid.axes[1, 0].get_xlabel() == "x label"
    assert grid.axes[1, 1].get_xlabel() == "x label"
    assert grid.axes[0, 0].get_xlabel() == ""
    assert grid.axes[0, 0].get_ylabel() == "y label"
    assert grid.axes[0, 1].get_ylabel() == ""
    plt.close("all")


def test_facet_grid_col_wrap_hides_unused_cells():
    data = _facet_data()
    grid = plt.FacetGrid(data, col="col", col_wrap=1)
    assert grid.axes.ndim == 1 and len(grid.axes) == 2
    grid.set_axis_labels("wrapped x", "wrapped y")
    assert grid._cells[1].get_xlabel() == "wrapped x"
    assert grid._cells[0].get_xlabel() == ""
    plt.close("all")

    wide = plt.FacetGrid(data, col="hue", col_wrap=2)
    rows, cols = wide._grid.shape
    assert (rows, cols) == (1, 2)
    grid3 = plt.FacetGrid({"a": [1, 2, 3], "col": ["p", "q", "r"]},
                          col="col", col_wrap=2)
    assert grid3._grid[1][1]._axis_off
    plt.close("all")


def test_facet_grid_hue_map_and_legend():
    data = _facet_data()
    calls = []

    def draw(x, ax=None, color=None, label=None, **kwargs):
        calls.append((list(x), color, label))
        ax.plot(x, color=color, label=label)

    grid = plt.FacetGrid(data, col="col", hue="hue", palette=["red", "blue"])
    grid.map(draw, "x")
    # Two facets; each draws the u and v groups with the palette colours.
    assert [label for _x, _c, label in calls] == ["u", "v", "u", "v"]
    assert [colour for _x, colour, _label in calls] == [
        "#ff0000", "#0000ff", "#ff0000", "#0000ff"]
    assert grid.figure._figure_legend is not None
    grid.savefig(format="svg")
    plt.close("all")


def test_facet_grid_map_dataframe_and_set():
    data = _facet_data()
    grid = plt.FacetGrid(data, col="col")
    grid.map_dataframe(
        lambda data, ax=None, **kwargs: ax.plot(data["x"], data["y"], **kwargs))
    assert [len(ax.lines) for ax in grid._cells] == [1, 1]
    grid.set(xlim=(0, 5), ylim=(0, 10), title="facet")
    assert grid.axes[0].get_xlim() == (0.0, 5.0)
    assert grid.axes[1].get_ylim() == (0.0, 10.0)
    assert grid.axes[0].get_title() == "facet"
    assert grid.fig is grid.figure
    plt.close("all")


def test_facet_grid_validates_inputs():
    with pytest.raises(ValueError, match="col_wrap cannot be used with row"):
        plt.FacetGrid({"a": [1, 2], "r": ["x", "y"]}, row="r", col="r",
                      col_wrap=1)
    with pytest.raises(ValueError, match="row must have one value per row"):
        plt.FacetGrid({"a": [1, 2, 3], "r": ["x", "y"]}, row="r")
    with pytest.raises(ValueError, match="hue must have one value per row"):
        plt.FacetGrid({"a": [1, 2, 3], "h": ["x", "y"]}, hue="h")
    with pytest.raises(ValueError, match="col_wrap must be at least 1"):
        plt.FacetGrid({"a": [1, 2], "c": ["x", "y"]}, col="c", col_wrap=0)
    plt.close("all")


def test_pair_grid_diag_and_offdiag():
    data = {"a": np.array([1.0, 2.0, 3.0]), "b": np.array([2.0, 4.0, 5.0]),
            "c": np.array([3.0, 1.0, 2.0])}
    diag, offdiag = [], []

    def one(x, ax=None, **kwargs):
        diag.append((ax, list(x)))
        ax.hist(x, **kwargs)

    def two(x, y, ax=None, **kwargs):
        offdiag.append((list(x), list(y)))
        ax.plot(x, y, **kwargs)

    grid = plt.PairGrid(data)
    assert grid.axes.shape == (3, 3)
    grid.map_diag(one)
    grid.map_offdiag(two)
    assert len(diag) == 3 and len(offdiag) == 6
    assert diag[0][1] == [1.0, 2.0, 3.0]
    assert grid.axes[0, 0].get_xlabel() == ""
    assert grid.axes[2, 0].get_xlabel() == "a"
    assert grid.axes[0, 0].get_ylabel() == "a"
    assert grid.axes[2, 0].get_ylabel() == "c"
    grid.savefig(format="svg")
    plt.close("all")


def test_pair_grid_map_vars_lower_upper_and_hue():
    data = {"a": np.array([1.0, 2.0, 3.0]), "b": np.array([2.0, 4.0, 5.0]),
            "c": np.array([3.0, 1.0, 2.0])}
    grid = plt.PairGrid(data, x_vars=["a", "b"], y_vars=["b", "c"])
    calls = []
    grid.map(lambda x, y, ax=None, **kwargs: calls.append((ax, len(x), len(y))))
    assert len(calls) == 4 and all(c[1:] == (3, 3) for c in calls)
    assert grid.axes.shape == (2, 2)
    plt.close("all")

    lower = plt.PairGrid(data)
    lower.map_lower(lambda x, y, ax=None, **kwargs: ax.plot(x, y, **kwargs))
    # Lower triangle draws three cells; upper triangle draws the other three.
    drawn = [sum(len(ax.lines) for ax in row) for row in lower.axes]
    assert drawn == [0, 1, 2]
    upper = plt.PairGrid(data)
    upper.map_upper(lambda x, y, ax=None, **kwargs: ax.plot(x, y, **kwargs))
    assert [sum(len(ax.lines) for ax in row) for row in upper.axes] == [2, 1, 0]

    hue_calls = []

    def scatter(x, y, ax=None, color=None, label=None, **kwargs):
        hue_calls.append((len(x), color, label))
        ax.plot(x, y, color=color, label=label)

    hued = plt.PairGrid(data, hue=np.array(["p", "p", "q"]), vars=["a", "b"])
    hued.map_offdiag(scatter)
    assert len(hue_calls) == 4
    assert [call[1:] for call in hue_calls] == [
        ("#1f77b4", "p"), ("#ff7f0e", "q"),
        ("#1f77b4", "p"), ("#ff7f0e", "q")]
    assert hued.figure._figure_legend is not None
    plt.close("all")


def test_pair_grid_requires_data_and_matching_lengths():
    with pytest.raises(ValueError, match="data is required"):
        plt.PairGrid()
    with pytest.raises(ValueError, match="same length"):
        plt.PairGrid({"a": [1.0, 2.0], "b": [1.0]})
    with pytest.raises(ValueError, match="hue must have one value per row"):
        plt.PairGrid({"a": [1.0, 2.0], "b": [1.0, 2.0]}, hue=[1])
    plt.close("all")

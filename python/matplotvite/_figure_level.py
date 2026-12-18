"""Figure-level wrappers over FacetGrid and PairGrid.

`relplot`, `displot` and `catplot` build a facet grid and draw one family
plot per facet; `pairplot` builds a pairwise grid of scatter or regression
panels with histogram or density diagonals.
"""
from typing import Any, Callable, Optional

from ._facets import FacetGrid, PairGrid
from ._families import (
    barplot,
    ecdfplot,
    histplot,
    kdeplot,
    lineplot,
    pointplot,
    regplot,
    stripplot,
    swarmplot,
)


def _legend_out(legend: Any) -> bool:
    """Turn a Seaborn `legend=` argument into `legend_out`."""
    if legend is False or legend is None or legend == "none":
        return False
    if legend is True or legend in ("auto", "brief", "full"):
        return True
    raise ValueError(f"unsupported legend: {legend!r}")


def _facet_grid(data: Any, *, row: Any, col: Any, col_wrap: Any,
                sharex: Any, sharey: Any, height: Any, aspect: Any,
                row_order: Any, col_order: Any, legend_out: bool,
                facet_kws: Any, hue: Any = None,
                extra: Optional[dict[str, Any]] = None) -> FacetGrid:
    """Build the facet grid for a figure-level wrapper."""
    options = dict(facet_kws or {})
    if options.get("hue") is not None:
        raise ValueError("pass hue as an argument, not in facet_kws")
    options.pop("hue", None)
    explicit = {
        "row": row, "col": col, "col_wrap": col_wrap, "sharex": sharex,
        "sharey": sharey, "height": height, "aspect": aspect,
        "row_order": row_order, "col_order": col_order,
        "legend_out": legend_out,
    }
    options.update(explicit)
    if hue is not None:
        options["hue"] = hue
    if extra:
        options.update(extra)
    return FacetGrid(data, **options)


def _add_legend(grid: Any, hue: Any, legend_out: bool) -> Any:
    """One figure-level legend for the labelled artists of the grid."""
    if hue is not None and legend_out:
        options = {}
        if isinstance(hue, str):
            options["title"] = hue
        grid.add_legend(legend_out=True, **options)
    return grid


def _scatter_panel(x: Any = None, y: Any = None, data: Any = None,
                   ax: Any = None, **kwargs: Any) -> Any:
    """Draw one scatter panel from `data=` columns or arrays."""
    colour = kwargs.pop("color", None)
    if colour is not None and "c" not in kwargs:
        kwargs["c"] = colour
    return ax.scatter(x, y, data=data, **kwargs)


def _line_panel(x: Any = None, y: Any = None, data: Any = None,
                ax: Any = None, **kwargs: Any) -> Any:
    """Draw one line panel with the Seaborn `lineplot` statistics."""
    kwargs.setdefault("legend", False)
    return lineplot(x, y, data=data, ax=ax, **kwargs)


def _violin_panel(x: Any = None, y: Any = None, data: Any = None,
                  ax: Any = None, **kwargs: Any) -> Any:
    """Draw one long-form Seaborn violin panel."""
    return ax.violinplot(data=data, x=x, y=y, **kwargs)


def _pair_scatter(x: Any, y: Any, ax: Any = None, **kwargs: Any) -> Any:
    """Draw one pairwise scatter cell."""
    colour = kwargs.pop("color", None)
    if colour is not None and "c" not in kwargs:
        kwargs["c"] = colour
    return ax.scatter(x, y, **kwargs)


def relplot(data: Any = None, *, x: Any = None, y: Any = None, hue: Any = None,
            row: Any = None, col: Any = None, col_wrap: Any = None,
            kind: Any = "scatter", height: Any = 5.0, aspect: Any = 1.0,
            palette: Any = None, hue_order: Any = None, row_order: Any = None,
            col_order: Any = None, sharex: Any = True, sharey: Any = True,
            legend: Any = "auto", style: Any = None, markers: Any = None,
            dashes: Any = None, facet_kws: Any = None,
            **kwargs: Any) -> FacetGrid:
    """Draw a relational plot on a facet grid.

    `kind="scatter"` draws scatter panels and `kind="line"` draws the
    `lineplot` estimate with its confidence band. `x` and `y` name columns of
    `data`; `row`, `col` and `col_wrap` split the data into facets, and `hue`
    and `style` group the points or lines by value. `palette` sets the hue
    colours, `legend` controls the figure-level legend, and `facet_kws` is
    passed to `FacetGrid`. Other keyword arguments go to the panel plot.
    """
    if kind not in ("scatter", "line"):
        raise ValueError(f"unsupported kind: {kind!r}")
    out = _legend_out(legend)
    if kind == "scatter":
        grid = _facet_grid(
            data, row=row, col=col, col_wrap=col_wrap, sharex=sharex,
            sharey=sharey, height=height, aspect=aspect, row_order=row_order,
            col_order=col_order, legend_out=False, facet_kws=facet_kws,
            hue=hue, extra={"palette": palette} if palette is not None else None)
        options = dict(kwargs)
        if style is not None:
            options["style"] = style
        grid.map_dataframe(_scatter_panel, x=x, y=y, **options)
        return _add_legend(grid, hue, out)
    grid = _facet_grid(
        data, row=row, col=col, col_wrap=col_wrap, sharex=sharex,
        sharey=sharey, height=height, aspect=aspect, row_order=row_order,
        col_order=col_order, legend_out=out, facet_kws=facet_kws)
    options = dict(kwargs)
    if hue is not None or style is not None:
        options["hue"] = hue
        options["style"] = style
    if palette is not None:
        options["palette"] = palette
    if hue_order is not None and hue is not None:
        options["hue_order"] = hue_order
    if markers is not None:
        options["markers"] = markers
    if dashes is not None:
        options["dashes"] = dashes
    grid.map_dataframe(_line_panel, x=x, y=y, **options)
    return _add_legend(grid, hue, out)


def displot(data: Any = None, *, x: Any = None, y: Any = None, hue: Any = None,
            row: Any = None, col: Any = None, col_wrap: Any = None,
            kind: Any = "hist", height: Any = 5.0, aspect: Any = 1.0,
            palette: Any = None, hue_order: Any = None, row_order: Any = None,
            col_order: Any = None, sharex: Any = True, sharey: Any = True,
            legend: Any = "auto", facet_kws: Any = None,
            **kwargs: Any) -> FacetGrid:
    """Draw a distribution plot on a facet grid.

    `kind="hist"` draws `histplot` bars, `kind="kde"` draws `kdeplot` density
    curves or contours, and `kind="ecdf"` draws `ecdfplot` step curves. `x`
    and `y` name columns of `data`; `row`, `col` and `col_wrap` split the
    data into facets, and `hue` groups the samples by value. `palette`,
    `hue_order`, `legend` and `facet_kws` follow `relplot`; other keyword
    arguments go to the panel plot.
    """
    kinds: dict[Any, Callable[..., Any]] = {
        "hist": histplot, "kde": kdeplot, "ecdf": ecdfplot,
    }
    if kind not in kinds:
        raise ValueError(f"unsupported kind: {kind!r}")
    out = _legend_out(legend)
    grid = _facet_grid(
        data, row=row, col=col, col_wrap=col_wrap, sharex=sharex,
        sharey=sharey, height=height, aspect=aspect, row_order=row_order,
        col_order=col_order, legend_out=False, facet_kws=facet_kws)
    options = dict(kwargs)
    options["legend"] = False
    if hue is not None:
        options["hue"] = hue
    if palette is not None:
        options["palette"] = palette
    if hue_order is not None and kind in ("hist", "ecdf"):
        options["hue_order"] = hue_order
    grid.map_dataframe(kinds[kind], x=x, y=y, **options)
    return _add_legend(grid, hue, out)


def catplot(data: Any = None, *, x: Any = None, y: Any = None, hue: Any = None,
            row: Any = None, col: Any = None, col_wrap: Any = None,
            kind: Any = "strip", height: Any = 5.0, aspect: Any = 1.0,
            palette: Any = None, hue_order: Any = None, row_order: Any = None,
            col_order: Any = None, sharex: Any = True, sharey: Any = True,
            legend: Any = "auto", facet_kws: Any = None,
            **kwargs: Any) -> FacetGrid:
    """Draw a categorical plot on a facet grid.

    `kind` picks the panel plot: `"strip"` (`stripplot`), `"swarm"`
    (`swarmplot`), `"bar"` (`barplot`), `"point"` (`pointplot`) or `"violin"`
    (long-form `violinplot`). `x` names the category column and `y` the
    numeric column of `data`; `row`, `col` and `col_wrap` split the data into
    facets, and `hue` groups the categories by value with dodging. `palette`,
    `hue_order`, `legend` and `facet_kws` follow `relplot`; other keyword
    arguments go to the panel plot.
    """
    kinds: dict[Any, Callable[..., Any]] = {
        "strip": stripplot, "swarm": swarmplot, "bar": barplot,
        "point": pointplot, "violin": _violin_panel,
    }
    if kind not in kinds:
        raise ValueError(f"unsupported kind: {kind!r}")
    out = _legend_out(legend)
    grid = _facet_grid(
        data, row=row, col=col, col_wrap=col_wrap, sharex=sharex,
        sharey=sharey, height=height, aspect=aspect, row_order=row_order,
        col_order=col_order, legend_out=False, facet_kws=facet_kws)
    options = dict(kwargs)
    options["legend"] = False
    if hue is not None:
        options["hue"] = hue
    if palette is not None:
        options["palette"] = palette
    if hue_order is not None:
        options["hue_order"] = hue_order
    grid.map_dataframe(kinds[kind], x=x, y=y, **options)
    return _add_legend(grid, hue, out)


def pairplot(data: Any = None, *, hue: Any = None, vars: Any = None,
             x_vars: Any = None, y_vars: Any = None, kind: Any = "scatter",
             diag_kind: Any = "auto", markers: Any = None, height: Any = 2.5,
             aspect: Any = 1.0, palette: Any = None, hue_order: Any = None,
             dropna: Any = False, plot_kws: Any = None, diag_kws: Any = None,
             grid_kws: Any = None, corner: Any = False,
             **kwargs: Any) -> PairGrid:
    """Draw a pairwise grid of scatter or regression panels.

    Every off-diagonal cell plots one column pair (`i, j`): `kind="scatter"`
    draws points and `kind="reg"` draws `regplot`'s fit and confidence band.
    The diagonal draws one histogram per column (`diag_kind="hist"`) or a KDE
    curve (`diag_kind="kde"`); `"auto"` uses a KDE when `hue` is given and a
    histogram otherwise. `vars`, `x_vars` and `y_vars` pick the columns; `hue`
    colours groups in every cell, and `corner=True` hides the upper triangle.
    `plot_kws`, `diag_kws` and `grid_kws` style the panels, diagonal and
    `PairGrid`. Extra keyword arguments go to the off-diagonal plot.
    """
    if data is None:
        raise ValueError("data is required")
    if kind not in ("scatter", "reg"):
        raise ValueError(f"unsupported kind: {kind!r}")
    if diag_kind == "auto":
        diag_kind = "kde" if hue is not None else "hist"
    if diag_kind not in ("hist", "kde", None):
        raise ValueError(f"unsupported diag_kind: {diag_kind!r}")
    options = dict(grid_kws or {})
    explicit = {
        "hue": hue, "vars": vars, "x_vars": x_vars, "y_vars": y_vars,
        "height": height, "aspect": aspect, "palette": palette,
        "hue_order": hue_order,
    }
    options.update({key: value for key, value in explicit.items()
                    if value is not None or key == "hue"})
    grid = PairGrid(data, **options)
    off_options = dict(plot_kws or {})
    off_options.update(kwargs)
    off_func: Callable[..., Any] = (_pair_scatter if kind == "scatter"
                                    else regplot)
    diag_options = dict(diag_kws or {})
    if corner:
        grid.map_lower(off_func, **off_options)
    else:
        grid.map_offdiag(off_func, **off_options)
    if diag_kind == "hist":
        grid.map_diag(histplot, **diag_options)
    elif diag_kind == "kde":
        grid.map_diag(kdeplot, **diag_options)
    if corner:
        nrows, ncols = grid.axes.shape
        for row_index in range(nrows):
            for col_index in range(ncols):
                if col_index > row_index:
                    grid.axes[row_index][col_index].set_axis_off()
    return grid

"""Seaborn-style plot families: regression and density helpers."""
from typing import Any

import numpy as np

from ._plot_helpers import (
    _bivariate_kde,
    _column,
    _group_name,
    _hue_groups,
    _kde,
    _linear_fit,
    _mean_ci,
    _palette_colours,
)


def _draw_regression(ax: Any, x: Any, y: Any, *, color: Any = None,
                     label: Any = None, ci: Any = 95, scatter: Any = True,
                     marker: Any = "o", scatter_kws: Any = None,
                     line_kws: Any = None, fit_reg: Any = True,
                     truncate: Any = False, **scatter_extra: Any) -> Any:
    """Scatter points, an OLS line across `x` and an optional mean CI band."""
    if scatter:
        scatter_options = {**scatter_extra, **dict(scatter_kws or {})}
        scatter_options.setdefault("c", color)
        scatter_options.setdefault("marker", marker)
        ax.scatter(x, y, **scatter_options)
    if not fit_reg:
        return ax
    slope, intercept = _linear_fit(x, y)
    if truncate:
        xlo, xhi = float(x.min()), float(x.max())
    else:
        xlo, xhi = ax.get_xlim()
        if not (np.isfinite(xlo) and np.isfinite(xhi) and xhi > xlo):
            xlo, xhi = float(x.min()), float(x.max())
    if xhi <= xlo:
        xlo, xhi = xlo - 0.5, xhi + 0.5
    xs = np.linspace(xlo, xhi, 100)
    ys = intercept + slope * xs
    if ci not in (None, 0, False):
        half = _mean_ci(x, y, xs, ci)
        ax.fill_between(xs, ys - half, ys + half, color=color, alpha=0.25)
    line_options = dict(line_kws or {})
    line_options.setdefault("color", color)
    if label is not None:
        line_options.setdefault("label", label)
    ax.plot(xs, ys, **line_options)
    return ax


def regplot(x: Any = None, y: Any = None, data: Any = None, ax: Any = None,
            *, ci: Any = 95, color: Any = None, marker: Any = "o",
            scatter: Any = True, fit_reg: Any = True, truncate: Any = False,
            scatter_kws: Any = None, line_kws: Any = None, label: Any = None,
            **kwargs: Any) -> Any:
    """Scatter points with an ordinary least-squares fit and mean CI band.

    `x` and `y` name columns of `data` or pass arrays. The fit line is drawn
    across the current x limits (`truncate=True` keeps it to the data range),
    with a shaded confidence band for `ci` percent (`ci=None` hides it) and
    the scatter points in the same colour. `scatter_kws` and `line_kws` style
    the two artists, and other keyword arguments go to the scatter call. With
    `fit_reg=False` only the points are drawn. The drawing axes defaults to
    the current axes when `ax` is None.
    """
    xs = _column(x, data)
    ys = _column(y, data)
    if xs is None or ys is None:
        raise ValueError("regplot needs both x and y data")
    if xs.size != ys.size:
        raise ValueError("x and y must have the same length")
    keep = np.isfinite(xs) & np.isfinite(ys)
    xs, ys = xs[keep], ys[keep]
    if xs.size < 2:
        raise ValueError("regplot needs at least two finite points")
    if ax is None:
        from ._pyplot import gca
        ax = gca()
    colour = color if color is not None else ax._next_color()
    return _draw_regression(
        ax, xs, ys, color=colour, label=label, ci=ci, scatter=scatter,
        marker=marker, scatter_kws=scatter_kws, line_kws=line_kws,
        fit_reg=fit_reg, truncate=truncate, **kwargs)


def _kde_curve(ax: Any, values: Any, colour: Any, label: Any, *,
               fill: Any, cumulative: Any, points: Any, bw_method: Any,
               kwargs: Any) -> None:
    """One univariate density curve on `ax`."""
    grid, density = _kde(values, points=points, bw_method=bw_method)
    if cumulative:
        steps = np.diff(grid)
        accumulated = np.concatenate(([0.0], np.cumsum(
            0.5 * (density[1:] + density[:-1]) * steps)))
        total = float(accumulated[-1])
        density = accumulated / total if total > 0.0 else accumulated
    if fill:
        band_options = dict(kwargs)
        if label is not None:
            band_options["label"] = label
        ax.fill_between(grid, np.zeros_like(density), density,
                        color=colour, alpha=0.25, **band_options)
        line_options = dict(kwargs)
        line_options["color"] = colour
        ax.plot(grid, density, **line_options)
        return
    line_options = dict(kwargs)
    line_options["color"] = colour
    if label is not None:
        line_options["label"] = label
    ax.plot(grid, density, **line_options)


def _kde_contours(ax: Any, xs: Any, ys: Any, colour: Any, label: Any, *,
                  fill: Any, levels: Any, thresh: Any, points: Any,
                  bw_method: Any, kwargs: Any) -> None:
    """One bivariate density contour set on `ax`."""
    gx, gy, density = _bivariate_kde(xs, ys, points=points,
                                     bw_method=bw_method)
    contour_levels = levels
    if isinstance(levels, (int, np.integer)) and not isinstance(levels, bool):
        count = max(int(levels), 2)
        top = float(density.max())
        bottom = (float(thresh) * top if thresh else float(density.min()))
        contour_levels = np.linspace(bottom, top, count) if top > 0.0 else count
    options = dict(kwargs)
    options.setdefault("color", colour)
    if label is not None:
        options.setdefault("label", label)
    draw = ax.contourf if fill else ax.contour
    draw(gx, gy, density, levels=contour_levels, **options)


def kdeplot(x: Any = None, y: Any = None, data: Any = None, ax: Any = None,
            *, hue: Any = None, fill: Any = False, color: Any = None,
            palette: Any = None, levels: Any = 10, thresh: Any = 0.05,
            bw_method: Any = None, points: Any = 200, cumulative: Any = False,
            label: Any = None, legend: Any = True, **kwargs: Any) -> Any:
    """Draw one or more Gaussian kernel density curves or contour sets.

    With `x` only, the density of `x` is drawn as a line over its data range,
    or as a filled curve with `fill=True`; `cumulative=True` replaces the
    density with its cumulative integral, ending at 1. `bw_method` picks
    Scott's rule (default), Silverman's rule or a bandwidth factor, and
    `points` sets the grid size. With `y` too, `_bivariate_kde` draws density
    contours (`fill=True` fills them) at `levels` and drops regions below
    `thresh` of the peak.

    `hue` splits the data into coloured, labelled groups with one legend entry
    each; `palette` names a colormap for their colours, while `color` forces
    one colour for the whole plot. Column names given as strings are read from
    `data`. The drawing axes defaults to the current axes when `ax` is None.
    """
    xs = _column(x, data)
    ys = _column(y, data)
    if xs is None:
        raise ValueError("kdeplot needs x data")
    if ax is None:
        from ._pyplot import gca
        ax = gca()
    groups: list[tuple[Any, Any]]
    if hue is None:
        groups = [(None, None)]
    else:
        hue_values = _column(hue, data, numeric=False)
        if hue_values is None or hue_values.size != xs.size:
            raise ValueError("hue must have one value per point")
        groups = list(_hue_groups(hue_values))
        if not groups:
            raise ValueError("hue has no value to group by")
    if ys is not None:
        if ys.size != xs.size:
            raise ValueError("x and y must have the same length")
        if cumulative:
            raise ValueError("cumulative works with univariate kdeplot only")
        keep = np.isfinite(xs) & np.isfinite(ys)
        if hue is not None:
            groups = [(key, mask & keep) for key, mask in groups]
        xs, ys = xs[keep], ys[keep]
        colours = _kde_colours(ax, groups, palette, color)
        for (key, mask), colour in zip(groups, colours):
            group_x = xs if mask is None else xs[mask]
            group_y = ys if mask is None else ys[mask]
            group_label = None if key is None else _group_name(key)
            _kde_contours(ax, group_x, group_y, colour, group_label,
                          fill=fill, levels=levels, thresh=thresh,
                          points=points, bw_method=bw_method, kwargs=kwargs)
    else:
        colours = _kde_colours(ax, groups, palette, color)
        for (key, mask), colour in zip(groups, colours):
            values = xs if mask is None else xs[mask]
            group_label = label if key is None else _group_name(key)
            _kde_curve(ax, values, colour, group_label, fill=fill,
                       cumulative=cumulative, points=points,
                       bw_method=bw_method, kwargs=kwargs)
    if hue is not None and legend:
        ax.legend()
    return ax


def _kde_colours(ax: Any, groups: Any, palette: Any, color: Any) -> list[Any]:
    """One colour per group: `color`, the palette spread, or the cycle."""
    if color is not None:
        return [color for _ in groups]
    if palette is not None:
        return _palette_colours(palette, len(groups))
    return [ax._next_color() for _ in groups]

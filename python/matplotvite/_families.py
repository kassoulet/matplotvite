"""Seaborn-style plot families: regression and density helpers."""
from typing import Any

import numpy as np

from ._plot_helpers import _column, _linear_fit, _mean_ci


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

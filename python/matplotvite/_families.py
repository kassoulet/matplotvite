"""Seaborn-style plot families: regression and density helpers."""
import colorsys
from typing import Any

import numpy as np

from ._artists import Rectangle
from ._helpers import _norm_color, get_cmap
from ._plot_helpers import (
    _STYLE_LINESTYLES,
    _STYLE_MARKERS,
    _as_f64,
    _bivariate_kde,
    _column,
    _group_column,
    _group_name,
    _hue_groups,
    _hue_key,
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


def _line_estimate(values: Any, estimator: Any) -> float:
    """One point estimate for a set of y values at the same x."""
    if callable(estimator):
        return float(estimator(values))
    name = str(estimator).lower()
    if name == "mean":
        return float(np.mean(values))
    if name == "median":
        return float(np.median(values))
    if name == "sum":
        return float(np.sum(values))
    if name == "min":
        return float(np.min(values))
    if name == "max":
        return float(np.max(values))
    if name == "std":
        return float(np.std(values))
    raise ValueError(f"unsupported estimator: {estimator!r}")


def _line_errorbar(errorbar: Any, ci: Any) -> Any:
    """Normalize `errorbar=`/`ci=` to `(method, level)` or None."""
    if ci is not None:
        errorbar = ("ci", ci)
    if errorbar is None or errorbar is False:
        return None
    if isinstance(errorbar, (int, float)) and not isinstance(errorbar, bool):
        return ("ci", float(errorbar))
    if isinstance(errorbar, str):
        name = errorbar.lower()
        if name in ("none", "false"):
            return None
        if name in ("ci", "pi"):
            return (name, 95.0)
        if name in ("sd", "se"):
            return (name, 1.0)
        raise ValueError(f"unsupported errorbar: {errorbar!r}")
    if isinstance(errorbar, (tuple, list)) and len(errorbar) == 2:
        method = str(errorbar[0]).lower()
        if method not in ("ci", "pi", "sd", "se"):
            raise ValueError(f"unsupported errorbar: {errorbar!r}")
        level = float(errorbar[1])
        if method in ("ci", "pi") and not 0.0 < level < 100.0:
            raise ValueError(f"errorbar level must be between 0 and 100, got {level!r}")
        if method in ("sd", "se") and level <= 0.0:
            raise ValueError(f"errorbar level must be positive, got {level!r}")
        return (method, level)
    raise ValueError(f"unsupported errorbar: {errorbar!r}")


def _line_band(xs: Any, ys: Any, estimator: Any, spec: Any,
               n_boot: Any, rng: Any, sort: Any) -> tuple[Any, Any, Any, Any]:
    """Unique x values, their estimate and the lower/upper band values."""
    if sort:
        unique = np.unique(xs)
    else:
        unique = np.asarray(list(dict.fromkeys(xs.tolist())), dtype=float)
    method, level = spec
    estimates = []
    lowers = []
    uppers = []
    for x_value in unique:
        values = ys[xs == x_value]
        estimate = _line_estimate(values, estimator)
        estimates.append(estimate)
        if method in ("ci", "pi"):
            n = values.size
            if n < 2 or int(n_boot) <= 0:
                lowers.append(estimate)
                uppers.append(estimate)
                continue
            boots = np.empty(int(n_boot), dtype=float)
            for index in range(int(n_boot)):
                sample = values[rng.integers(0, n, size=n)]
                boots[index] = _line_estimate(sample, estimator)
            alpha = (100.0 - level) / 2.0
            lo, hi = np.percentile(boots, [alpha, 100.0 - alpha])
            lowers.append(float(lo))
            uppers.append(float(hi))
        else:
            n = values.size
            spread = float(np.std(values, ddof=1)) if n > 1 else 0.0
            if method == "se":
                spread /= np.sqrt(n)
            half = level * spread
            lowers.append(estimate - half)
            uppers.append(estimate + half)
    return unique, np.asarray(estimates), np.asarray(lowers), np.asarray(uppers)


def _line_groups(ax: Any, hue_values: Any, style_values: Any, count: int,
                 palette: Any, color: Any, hue: Any, style: Any,
                 hue_order: Any = None) -> tuple[list[Any], Any]:
    """Group plan `(label, colour, style_level, mask)` and legend title."""
    columns: dict[str, Any] = {}
    for name, values in (("hue", hue_values), ("style", style_values)):
        if values is None:
            continue
        if values.size != count:
            raise ValueError(f"{name} must have one value per data point")
        groups = _hue_groups(values)
        if not groups:
            raise ValueError(f"{name} has no value to group by")
        columns[name] = groups
    full = np.ones(count, dtype=bool)
    hue_groups = columns.get("hue") or [(None, full)]
    if hue_values is not None and hue_order is not None:
        by_key = dict(hue_groups)
        hue_groups = [(key, by_key[key]) for key in hue_order if key in by_key]
    style_groups = columns.get("style") or [(None, full)]
    if color is not None:
        hue_colours = [color for _ in hue_groups]
    elif palette is not None:
        hue_colours = _palette_colours(palette, len(hue_groups))
    else:
        hue_colours = [ax._next_color() for _ in hue_groups]
    plan = []
    for hue_index, (hue_key, hue_mask) in enumerate(hue_groups):
        for style_index, (style_key, style_mask) in enumerate(style_groups):
            mask = hue_mask & style_mask
            if not mask.any():
                continue
            label = ", ".join(_group_name(key) for key in (hue_key, style_key)
                             if key is not None)
            plan.append((label, hue_colours[hue_index], style_index, mask))
    title = next((argument for argument in (hue, style)
                  if isinstance(argument, str)), None)
    return plan, title


def lineplot(x: Any = None, y: Any = None, data: Any = None, ax: Any = None,
             *, hue: Any = None, style: Any = None, color: Any = None,
             palette: Any = None, hue_order: Any = None, estimator: Any = "mean",
             errorbar: Any = ("ci", 95), ci: Any = None, n_boot: Any = 1000,
             seed: Any = None, sort: Any = True, err_style: Any = "band",
             err_kws: Any = None, marker: Any = None, markers: Any = None,
             dashes: Any = None, linestyle: Any = None, ls: Any = None,
             linewidth: Any = None, lw: Any = None, alpha: Any = None,
             label: Any = None, legend: Any = True, **kwargs: Any) -> Any:
    """Draw a line through repeated-x estimates with a bootstrap CI band.

    Each unique x value is reduced to one point with `estimator` (mean by
    default, or a callable/name such as `"median"`), and the shaded band shows
    the `errorbar` interval: `("ci", 95)` by default, `("sd", 1)` or
    `("se", 1)`; `ci=` is a shorthand for a CI level and `errorbar=None`
    hides the band. `n_boot` and `seed` control the bootstrap resampling.
    `hue` splits the data into coloured, labelled groups, `style` gives each
    group the next dash pattern (and marker when `markers` is set), and
    `palette` names a colormap for the hue colours. `sort=False` keeps the
    order in which x values first appear. The drawing axes defaults to the
    current axes when `ax` is None.
    """
    if err_style != "band":
        raise ValueError(f"unsupported err_style: {err_style!r}")
    ys = _column(y, data)
    if ys is None:
        raise ValueError("lineplot needs y data")
    xs = _column(x, data) if x is not None else np.arange(ys.size, dtype=float)
    if xs is None:
        raise ValueError("lineplot needs x data")
    if xs.size != ys.size:
        raise ValueError("x and y must have the same length")
    hue_values = (_group_column(hue, data, "hue") if hue is not None else None)
    style_values = (_group_column(style, data, "style") if style is not None else None)
    for name, values in (("hue", hue_values), ("style", style_values)):
        if values is not None and values.size != xs.size:
            raise ValueError(f"{name} must have one value per data point")
    keep = np.isfinite(xs) & np.isfinite(ys)
    xs, ys = xs[keep], ys[keep]
    if hue_values is not None:
        hue_values = hue_values[keep]
    if style_values is not None:
        style_values = style_values[keep]
    if xs.size == 0:
        raise ValueError("lineplot needs at least one finite point")
    if ax is None:
        from ._pyplot import gca
        ax = gca()
    grouped = hue is not None or style is not None
    title = None
    if grouped:
        plan, title = _line_groups(ax, hue_values, style_values, xs.size,
                                   palette, color, hue, style, hue_order)
    else:
        plan = [(label, color if color is not None else ax._next_color(), 0,
                 np.ones(xs.size, dtype=bool))]
    spec = _line_errorbar(errorbar, ci)
    rng = np.random.default_rng(seed)
    for group_label, colour, style_level, mask in plan:
        group_x = xs[mask]
        group_y = ys[mask]
        if group_x.size == 0:
            continue
        if spec is None:
            xvals = (np.unique(group_x) if sort
                     else np.asarray(list(dict.fromkeys(group_x.tolist()))))
            yvals = np.asarray([_line_estimate(group_y[group_x == value], estimator)
                                for value in xvals])
            lower = upper = None
        else:
            xvals, yvals, lower, upper = _line_band(
                group_x, group_y, estimator, spec, n_boot, rng, sort)
        line_options = dict(kwargs)
        line_options["color"] = colour
        if group_label is not None:
            line_options["label"] = group_label
        if linewidth is not None or lw is not None:
            line_options["linewidth"] = linewidth if linewidth is not None else lw
        if alpha is not None:
            line_options["alpha"] = alpha
        chosen_marker = marker
        if style is not None:
            if linestyle is None and ls is None:
                line_options["linestyle"] = _STYLE_LINESTYLES[
                    style_level % len(_STYLE_LINESTYLES)]
            if chosen_marker is None and markers:
                if isinstance(markers, (list, tuple)):
                    chosen_marker = markers[style_level % len(markers)]
                else:
                    chosen_marker = _STYLE_MARKERS[
                        style_level % len(_STYLE_MARKERS)]
        elif dashes is False and linestyle is None and ls is None:
            line_options["linestyle"] = "-"
        if linestyle is not None or ls is not None:
            line_options["linestyle"] = linestyle if linestyle is not None else ls
        if chosen_marker is not None:
            line_options["marker"] = chosen_marker
        ax.plot(xvals, yvals, **line_options)
        if lower is not None and upper is not None:
            band_options = dict(err_kws or {})
            band_options.setdefault("color", colour)
            band_options.setdefault("alpha", 0.2)
            ax.fill_between(xvals, lower, upper, **band_options)
    if grouped and legend is not False:
        if title is not None:
            ax.legend(title=title)
        else:
            ax.legend()
    return ax


def _resolve_raw(value: Any, data: Any, name: str) -> Any:
    """Raw values of one categorical argument, reading a column name from data."""
    if value is None:
        return None
    if isinstance(value, str):
        if data is None:
            raise ValueError(f"{name} is a column name, but no data= was given")
        return np.asarray(data[value]).ravel()
    return np.asarray(value).ravel()


def _numeric_column(values: Any) -> tuple[bool, Any]:
    """`(is_numeric, float values)` for one resolved data column."""
    if values is None:
        return False, None
    try:
        return True, _as_f64(values)
    except (TypeError, ValueError):
        return False, None


def _categorical_series(x: Any, y: Any, data: Any, hue: Any,
                        orient: Any) -> tuple[Any, Any, Any, Any]:
    """Resolve long/wide-form categorical data to `(values, categories, hue, horizontal)`.

    `values` are finite floats, `categories` and `hue` are object arrays of
    hashable keys aligned with `values`, and `horizontal` tells whether the
    numeric axis is x. Missing values, categories and hue labels are dropped.
    """
    if x is None and y is None:
        if data is None:
            raise ValueError("categorical plot needs data, x or y")
        if hasattr(data, "keys") and callable(data.keys):
            keys = list(data.keys())
            arrays = []
            for key in keys:
                arr = _as_f64(data[key])
                arrays.append(arr)
            if not arrays:
                raise ValueError("categorical plot needs at least one dataset")
            if len({arr.size for arr in arrays}) != 1:
                raise ValueError("all data columns must have the same length")
            cats = np.concatenate([
                np.full(arr.size, key, dtype=object) for key, arr in zip(keys, arrays)
            ])
            values = np.concatenate(arrays)
            hue_keys = None
        else:
            arr = np.asarray(data, dtype=float)
            if arr.ndim == 1:
                values = arr.astype(float)
                cats = np.zeros(values.size, dtype=object)
            elif arr.ndim == 2:
                keys = list(range(arr.shape[1]))
                cats = np.repeat(np.asarray(keys, dtype=object), arr.shape[0])
                values = arr.reshape(-1)
            else:
                raise ValueError("categorical data must be one or two dimensional")
            hue_keys = None
        horizontal = False
    else:
        raw_x = _resolve_raw(x, data, "x")
        raw_y = _resolve_raw(y, data, "y")
        raw_hue = _resolve_raw(hue, data, "hue") if hue is not None else None
        if raw_x is None and raw_y is not None:
            y_num, values = _numeric_column(raw_y)
            if not y_num:
                raise ValueError("y must be numeric when x is not given")
            cats = np.zeros(values.size, dtype=object)
            horizontal = False
        elif raw_y is None and raw_x is not None:
            x_num, values = _numeric_column(raw_x)
            if not x_num:
                raise ValueError("x must be numeric when y is not given")
            cats = np.zeros(values.size, dtype=object)
            horizontal = True
        elif raw_x is not None and raw_y is not None:
            if raw_x.size != raw_y.size:
                raise ValueError("x and y must have the same length")
            x_num, x_values = _numeric_column(raw_x)
            y_num, y_values = _numeric_column(raw_y)
            if orient is None:
                if x_num and not y_num:
                    horizontal = True
                elif y_num:
                    horizontal = False
                else:
                    raise ValueError("categorical plot needs one numeric variable")
            elif str(orient).lower() in ("h", "horizontal"):
                horizontal = True
            elif str(orient).lower() in ("v", "vertical"):
                horizontal = False
            else:
                raise ValueError(f"unsupported orient: {orient!r}")
            if horizontal:
                if not x_num:
                    raise ValueError("x must be numeric for horizontal orientation")
                values, cats = x_values, raw_y
            else:
                if not y_num:
                    raise ValueError("y must be numeric for vertical orientation")
                values, cats = y_values, raw_x
        else:
            raise ValueError("categorical plot needs data, x or y")
        if raw_hue is not None:
            if raw_hue.size != values.size:
                raise ValueError("hue must have one value per data point")
            hue_keys = np.empty(raw_hue.size, dtype=object)
            for index, value in enumerate(raw_hue):
                hue_keys[index] = _hue_key(value)
        else:
            hue_keys = None
    cat_keys = np.empty(cats.size, dtype=object)
    for index, value in enumerate(cats):
        cat_keys[index] = _hue_key(value)
    keep = np.isfinite(values)
    keep &= np.asarray([key is not None for key in cat_keys], dtype=bool)
    if hue_keys is not None:
        if hue_keys.size != values.size:
            keep &= False  # pragma: no cover - validated above
        keep &= np.asarray([key is not None for key in hue_keys], dtype=bool)
    if not keep.any():
        raise ValueError("categorical plot needs at least one finite value")
    return (values[keep], cat_keys[keep],
            None if hue_keys is None else hue_keys[keep], horizontal)


def _ordered_groups(keys: Any, order: Any) -> list[Any]:
    """Distinct keys in first-appearance order, filtered and sorted by `order`."""
    present: list[Any] = []
    for key in keys:
        if key not in present:
            present.append(key)
    if order is None:
        return present
    ordered = [_hue_key(value) for value in order]
    return [key for key in ordered if key is not None]


def _masks(keys: Any, groups: Any) -> list[Any]:
    """Boolean masks for every key in `groups`."""
    return [np.asarray([key == wanted for key in keys], dtype=bool)
            for wanted in groups]


def _categorical_colours(ax: Any, hue_keys: Any, hue_groups: Any,
                         cat_groups: Any, palette: Any, color: Any,
                         saturation: Any) -> tuple[Any, Any]:
    """Colour per group key and whether colours were chosen per category."""
    if hue_groups is not None:
        if color is not None:
            base = [color for _ in hue_groups]
        elif palette is not None:
            base = _palette_colours(palette, len(hue_groups))
        else:
            base = [ax._next_color() for _ in hue_groups]
        return ({key: _saturate(colour, saturation)
                 for key, colour in zip(hue_groups, base)}, False)
    if color is not None:
        return ({None: _saturate(color, saturation)}, False)
    if palette is not None:
        base = _palette_colours(palette, len(cat_groups))
        return ({key: _saturate(colour, saturation)
                 for key, colour in zip(cat_groups, base)}, True)
    return ({None: _saturate(ax._next_color(), saturation)}, False)


def _saturate(colour: Any, saturation: Any) -> Any:
    """Scale a colour's HLS saturation by `saturation` (0..1)."""
    if saturation is None or float(saturation) >= 1.0:
        return colour
    normal = _norm_color(colour) or str(colour)
    if not (normal.startswith("#") and len(normal) >= 7):
        return colour
    r, g, b = (int(normal[index:index + 2], 16) / 255.0
               for index in (1, 3, 5))
    h, l, s = colorsys.rgb_to_hls(r, g, b)
    s = max(0.0, min(1.0, s * float(saturation)))
    r, g, b = colorsys.hls_to_rgb(h, l, s)
    return f"#{round(r * 255):02x}{round(g * 255):02x}{round(b * 255):02x}"


def _violin_density(values: Any, gridsize: Any, bw_method: Any,
                    bw_adjust: Any, cut: Any) -> tuple[Any, Any]:
    """KDE curve on the `cut`-extended data range, scaled to peak 1."""
    vals = _as_f64(values)
    vals = vals[np.isfinite(vals)]
    if vals.size == 0:
        raise ValueError("violinplot datasets must not be empty")
    n = vals.size
    std = float(vals.std(ddof=1)) if n > 1 else 0.0
    if callable(bw_method):
        bw = float(bw_method(vals))
    elif isinstance(bw_method, str):
        if bw_method == "scott":
            factor = n ** (-1.0 / 5.0)
        elif bw_method == "silverman":
            factor = (n / 4.0) ** (-1.0 / 5.0)
        else:
            raise ValueError(f"unsupported bw_method: {bw_method!r}")
        bw = std * factor if std > 0.0 else 1.0
    else:
        bw = float(bw_method) * std if std > 0.0 else float(bw_method)
    bw *= float(bw_adjust)
    if not np.isfinite(bw) or bw <= 0.0:
        bw = 1.0
    lo = float(vals.min()) - float(cut) * bw
    hi = float(vals.max()) + float(cut) * bw
    if hi <= lo:
        lo, hi = lo - 1.0, hi + 1.0
    grid = np.linspace(lo, hi, max(int(gridsize), 2))
    z = (grid[:, None] - vals[None, :]) / bw
    density = np.exp(-0.5 * z * z).sum(axis=1) / (n * bw * np.sqrt(2.0 * np.pi))
    peak = float(density.max())
    if peak > 0.0:
        density = density / peak
    return grid, density


def _inner_violin(ax: Any, values: Any, center: float, half: float,
                  horizontal: bool, inner: Any, inner_kws: Any,
                  colour: Any) -> None:
    """Draw Seaborn's inner quartile, point or stick marks in one violin."""
    if inner in (None, False, "none"):
        return
    options = dict(inner_kws or {})
    options.setdefault("color", colour)
    if inner not in ("box", "quart", "point", "points", "stick"):
        raise ValueError(f"unsupported inner: {inner!r}")
    q1, median, q3 = (float(value) for value in np.percentile(values, [25, 50, 75]))
    if inner == "box":
        iqr = q3 - q1
        low = max(float(values.min()), q1 - 1.5 * iqr)
        high = min(float(values.max()), q3 + 1.5 * iqr)
        line_kwargs = {key: value for key, value in options.items()
                       if key not in ("linewidth", "lw")}
        if horizontal:
            ax.plot([low, high], [center, center], **line_kwargs)
            ax.plot([q1, q3], [center, center], linewidth=3.0, **line_kwargs)
            ax.plot([median], [center], marker="o", **line_kwargs)
        else:
            ax.plot([center, center], [low, high], **line_kwargs)
            ax.plot([center, center], [q1, q3], linewidth=3.0, **line_kwargs)
            ax.plot([center], [median], marker="o", **line_kwargs)
    elif inner == "quart":
        for value in (q1, median, q3):
            if horizontal:
                ax.plot([value, value], [center - half, center + half], **options)
            else:
                ax.plot([center - half, center + half], [value, value], **options)
    elif inner in ("point", "points"):
        points = np.full(values.size, center)
        options.setdefault("s", 9)
        options.setdefault("c", options.pop("color", None))
        if horizontal:
            ax.scatter(values, points, **options)
        else:
            ax.scatter(points, values, **options)
    else:
        for value in values:
            if horizontal:
                ax.plot([value, value], [center - 0.02, center + 0.02], **options)
            else:
                ax.plot([center - 0.02, center + 0.02], [value, value], **options)


def _violinplot_seaborn(ax: Any, *, data: Any = None, x: Any = None,
                        y: Any = None, hue: Any = None, order: Any = None,
                        hue_order: Any = None, orient: Any = None,
                        color: Any = None, palette: Any = None,
                        saturation: Any = 0.75, fill: Any = True,
                        inner: Any = "box", split: Any = False,
                        width: Any = 0.8, dodge: Any = "auto", gap: Any = 0.0,
                        linewidth: Any = None, linecolor: Any = "auto",
                        cut: Any = 2.0, gridsize: Any = 100,
                        bw_method: Any = "scott", bw_adjust: Any = 1.0,
                        density_norm: Any = "area", common_norm: Any = False,
                        inner_kws: Any = None, legend: Any = "auto",
                        alpha: Any = None, **kwargs: Any) -> Any:
    """Seaborn-style long/wide-form violin plot: KDE body plus inner marks."""
    if float(width) <= 0.0:
        raise ValueError("width must be positive")
    if float(gap) < 0.0:
        raise ValueError("gap must be non-negative")
    vals, cat_keys, hue_keys, horizontal = _categorical_series(
        x, y, data, hue, orient)
    cat_groups = _ordered_groups(cat_keys, order)
    if not cat_groups:
        raise ValueError("categorical plot needs at least one category")
    if hue_keys is not None:
        hue_groups = _ordered_groups(hue_keys, hue_order)
        if not hue_groups:
            raise ValueError("hue has no value to group by")
    else:
        hue_groups = None
    if split and (hue_groups is None or len(hue_groups) != 2):
        raise ValueError("split violins require exactly two hue levels")
    cat_masks = _masks(cat_keys, cat_groups)
    hue_masks = ([(None, np.ones(vals.size, dtype=bool))] if hue_groups is None
                 else list(zip(hue_groups, _masks(hue_keys, hue_groups))))
    colours, per_category = _categorical_colours(
        ax, hue_keys, hue_groups, cat_groups, palette, color, saturation)
    dodge_enabled = (hue_groups is not None
                     and (dodge is True or (dodge == "auto" and not split)))
    group_count = max(len(hue_masks), 1)
    sub_width = float(width)
    offset_step = 0.0
    if dodge_enabled:
        sub_width = max((float(width) - float(gap) * (group_count - 1))
                        / group_count, 0.01)
        offset_step = sub_width + float(gap)
    seen_legend: set[Any] = set()
    for cat_index, (cat_key, cat_mask) in enumerate(zip(cat_groups, cat_masks)):
        position = float(cat_index)
        for hue_index, (hue_key, hue_mask) in enumerate(hue_masks):
            mask = cat_mask & hue_mask
            if not mask.any():
                continue
            group_values = vals[mask]
            colour = (colours.get(hue_key) if per_category is False
                      else colours.get(cat_key, colours.get(None)))
            if hue_groups is None and per_category:
                colour = colours.get(cat_key, next(iter(colours.values())))
            centre = position
            if dodge_enabled:
                centre += (hue_index - (group_count - 1) / 2.0) * offset_step
            grid, density = _violin_density(
                group_values, gridsize, bw_method, bw_adjust, cut)
            half = sub_width / 2.0
            label = None
            if hue_key is not None and hue_key not in seen_legend:
                label = _group_name(hue_key)
                seen_legend.add(hue_key)
            fill_options = dict(alpha=1.0 if alpha is None else alpha)
            if label is not None:
                fill_options["label"] = label
            if horizontal:
                low = centre - half * density
                high = centre + half * density
                if split:
                    if fill and hue_index == 0:
                        ax.fill_between(grid, low, centre, color=colour, **fill_options)
                    elif fill:
                        ax.fill_between(grid, centre, high, color=colour, **fill_options)
                elif fill:
                    ax.fill_between(grid, low, high, color=colour, **fill_options)
                edge = colour if linecolor == "auto" else linecolor
                if linewidth != 0:
                    width_line = 1.0 if linewidth is None else float(linewidth)
                    if not fill:
                        ax.plot(grid, low, color=edge, linewidth=width_line)
                        ax.plot(grid, high, color=edge, linewidth=width_line)
                    elif split:
                        ax.plot(grid, low if hue_index == 0 else high,
                                color=edge, linewidth=width_line)
                    else:
                        ax.plot(grid, high, color=edge, linewidth=width_line)
            else:
                low = centre - half * density
                high = centre + half * density
                if split:
                    if fill and hue_index == 0:
                        ax.fill_betweenx(grid, low, centre, color=colour, **fill_options)
                    elif fill:
                        ax.fill_betweenx(grid, centre, high, color=colour, **fill_options)
                elif fill:
                    ax.fill_betweenx(grid, low, high, color=colour, **fill_options)
                edge = colour if linecolor == "auto" else linecolor
                if linewidth != 0:
                    width_line = 1.0 if linewidth is None else float(linewidth)
                    if not fill:
                        ax.plot(low, grid, color=edge, linewidth=width_line)
                        ax.plot(high, grid, color=edge, linewidth=width_line)
                    elif split:
                        ax.plot(low if hue_index == 0 else high, grid,
                                color=edge, linewidth=width_line)
                    else:
                        ax.plot(high, grid, color=edge, linewidth=width_line)
            inner_colour = "white" if fill else "black"
            _inner_violin(ax, group_values, centre, half, horizontal,
                          inner, inner_kws, inner_colour)
    positions = np.arange(len(cat_groups), dtype=float)
    labels = [_group_name(key) for key in cat_groups]
    if horizontal:
        ax.set_yticks(positions, labels)
    else:
        ax.set_xticks(positions, labels)
    if hue_keys is not None and legend is not False and seen_legend:
        title = hue if isinstance(hue, str) else None
        if title is not None:
            ax.legend(title=title)
        else:
            ax.legend()
    return ax


def _swarm_offsets(values: Any, step: float) -> Any:
    """Deterministic beeswarm offsets in category units for one group."""
    count = values.size
    offsets = np.zeros(count, dtype=float)
    if count <= 1:
        return offsets
    span = float(values.max() - values.min())
    y_tolerance = max(span * 0.05, 1e-12)
    placed: list[tuple[float, float]] = []
    for index in np.argsort(values, kind="stable"):
        value = float(values[index])
        candidates = [0.0]
        for level in range(1, 6):
            candidates.extend([level * step, -level * step])
        chosen = 0.0
        for candidate in candidates:
            if all(not (abs(value - placed_y) < y_tolerance
                        and abs(candidate - placed_offset) < step * 0.9)
                   for placed_y, placed_offset in placed):
                chosen = candidate
                break
        else:
            chosen = candidates[-1]
        offsets[index] = chosen
        placed.append((value, chosen))
    return offsets


def _categorical_points(ax: Any, x: Any, y: Any, data: Any, hue: Any,
                        order: Any, hue_order: Any, jitter: Any, dodge: Any,
                        orient: Any, color: Any, palette: Any, size: Any,
                        edgecolor: Any, linewidth: Any, legend: Any,
                        swarm: bool, seed: Any, **kwargs: Any) -> Any:
    """Shared strip/swarm scatter: categories on one axis, jitter or swarm offsets."""
    vals, cat_keys, hue_keys, horizontal = _categorical_series(
        x, y, data, hue, orient)
    cat_groups = _ordered_groups(cat_keys, order)
    if not cat_groups:
        raise ValueError("categorical plot needs at least one category")
    if hue_keys is not None:
        hue_groups = _ordered_groups(hue_keys, hue_order)
        if not hue_groups:
            raise ValueError("hue has no value to group by")
    else:
        hue_groups = None
    cat_masks = _masks(cat_keys, cat_groups)
    hue_masks = ([(None, np.ones(vals.size, dtype=bool))] if hue_groups is None
                 else list(zip(hue_groups, _masks(hue_keys, hue_groups))))
    colours, per_category = _categorical_colours(
        ax, hue_keys, hue_groups, cat_groups, palette, color, 1.0)
    dodge_enabled = hue_groups is not None and bool(dodge)
    group_count = max(len(hue_masks), 1)
    offset_step = 0.8 / group_count
    rng = np.random.default_rng(seed)
    if jitter is True:
        jitter_half = 0.1
    elif jitter in (False, None):
        jitter_half = 0.0
    else:
        jitter_half = float(jitter)
    seen_legend: set[Any] = set()
    for cat_index, (cat_key, cat_mask) in enumerate(zip(cat_groups, cat_masks)):
        position = float(cat_index)
        for hue_index, (hue_key, hue_mask) in enumerate(hue_masks):
            mask = cat_mask & hue_mask
            if not mask.any():
                continue
            group_values = vals[mask]
            colour = (colours.get(hue_key) if per_category is False
                      else colours.get(cat_key, colours.get(None)))
            if hue_groups is None and per_category:
                colour = colours.get(cat_key, next(iter(colours.values())))
            centre = position
            if dodge_enabled:
                centre += (hue_index - (group_count - 1) / 2.0) * offset_step
            if swarm:
                offsets = _swarm_offsets(group_values, 0.08)
            elif jitter_half > 0.0:
                offsets = rng.uniform(-jitter_half, jitter_half, size=group_values.size)
            else:
                offsets = np.zeros(group_values.size, dtype=float)
            label = None
            if hue_key is not None and hue_key not in seen_legend:
                label = _group_name(hue_key)
                seen_legend.add(hue_key)
            scatter_options = dict(kwargs)
            scatter_options.setdefault("s", float(size) ** 2)
            if label is not None:
                scatter_options["label"] = label
            if edgecolor not in (None, "auto"):
                scatter_options["edgecolor"] = edgecolor
                scatter_options.setdefault("linewidth", linewidth)
            elif linewidth:
                scatter_options["edgecolor"] = colour
                scatter_options["linewidth"] = linewidth
            if horizontal:
                ax.scatter(group_values, centre + offsets, c=colour,
                           **scatter_options)
            else:
                ax.scatter(centre + offsets, group_values, c=colour,
                           **scatter_options)
    positions = np.arange(len(cat_groups), dtype=float)
    labels = [_group_name(key) for key in cat_groups]
    if horizontal:
        ax.set_yticks(positions, labels)
    else:
        ax.set_xticks(positions, labels)
    if hue_keys is not None and legend is not False and seen_legend:
        title = hue if isinstance(hue, str) else None
        if title is not None:
            ax.legend(title=title)
        else:
            ax.legend()
    return ax


def stripplot(x: Any = None, y: Any = None, data: Any = None, ax: Any = None,
              *, hue: Any = None, order: Any = None, hue_order: Any = None,
              jitter: Any = True, dodge: Any = False, orient: Any = None,
              color: Any = None, palette: Any = None, size: Any = 5,
              edgecolor: Any = "auto", linewidth: Any = 0, legend: Any = "auto",
              seed: Any = None, **kwargs: Any) -> Any:
    """Categorical scatter with jittered points, one strip per category.

    `x` (or `y`, for horizontal orientation) names the category variable and
    `y` the numeric variable; `data=` may supply both as column names. With
    `hue=` the points are coloured and labelled per group, and `dodge=True`
    places the groups side by side. `jitter=True` spreads points uniformly
    within ±0.1 category units; a number sets that half-width, and
    `jitter=False` keeps points on the category centre. `seed=` makes the
    jitter reproducible.
    """
    if ax is None:
        from ._pyplot import gca
        ax = gca()
    return _categorical_points(ax, x, y, data, hue, order, hue_order,
                               jitter, dodge, orient, color, palette, size,
                               edgecolor, linewidth, legend, False, seed, **kwargs)


def swarmplot(x: Any = None, y: Any = None, data: Any = None, ax: Any = None,
              *, hue: Any = None, order: Any = None, hue_order: Any = None,
              dodge: Any = False, orient: Any = None, color: Any = None,
              palette: Any = None, size: Any = 5, edgecolor: Any = "auto",
              linewidth: Any = 0, legend: Any = "auto", warn_thresh: Any = 0.05,
              **kwargs: Any) -> Any:
    """Categorical scatter with points placed side by side to avoid overlap.

    The arguments follow `stripplot`, except that each category uses a
    deterministic beeswarm layout instead of random jitter. `warn_thresh` is
    accepted for Seaborn compatibility.
    """
    if ax is None:
        from ._pyplot import gca
        ax = gca()
    return _categorical_points(ax, x, y, data, hue, order, hue_order,
                               False, dodge, orient, color, palette, size,
                               edgecolor, linewidth, legend, True, None, **kwargs)


def _estimate_with_error(values: Any, estimator: Any, spec: Any,
                         n_boot: Any, rng: Any) -> tuple[float, float, float]:
    """Point estimate plus asymmetric lower/upper errors for one group."""
    estimate = _line_estimate(values, estimator)
    if spec is None:
        return estimate, 0.0, 0.0
    method, level = spec
    n = values.size
    if method in ("ci", "pi"):
        if n < 2 or int(n_boot) <= 0:
            return estimate, 0.0, 0.0
        boots = np.empty(int(n_boot), dtype=float)
        for index in range(int(n_boot)):
            sample = values[rng.integers(0, n, size=n)]
            boots[index] = _line_estimate(sample, estimator)
        alpha = (100.0 - level) / 2.0
        lo, hi = np.percentile(boots, [alpha, 100.0 - alpha])
        return estimate, estimate - float(lo), float(hi) - estimate
    spread = float(np.std(values, ddof=1)) if n > 1 else 0.0
    if method == "se":
        spread /= np.sqrt(n)
    half = level * spread
    return estimate, half, half


def _estimate_groups(ax: Any, x: Any, y: Any, data: Any, hue: Any,
                     order: Any, hue_order: Any, orient: Any, palette: Any,
                     color: Any, saturation: Any) -> Any:
    """Shared point/bar grouping plan from long/wide-form categorical data."""
    vals, cat_keys, hue_keys, horizontal = _categorical_series(
        x, y, data, hue, orient)
    cat_groups = _ordered_groups(cat_keys, order)
    if not cat_groups:
        raise ValueError("categorical plot needs at least one category")
    if hue_keys is not None:
        hue_groups = _ordered_groups(hue_keys, hue_order)
        if not hue_groups:
            raise ValueError("hue has no value to group by")
    else:
        hue_groups = None
    cat_masks = _masks(cat_keys, cat_groups)
    hue_masks = ([(None, np.ones(vals.size, dtype=bool))] if hue_groups is None
                 else list(zip(hue_groups, _masks(hue_keys, hue_groups))))
    colours, per_category = _categorical_colours(
        ax, hue_keys, hue_groups, cat_groups, palette, color, saturation)
    return (vals, cat_groups, hue_groups, horizontal, cat_masks, hue_masks,
            colours, per_category)


def barplot(x: Any = None, y: Any = None, data: Any = None, ax: Any = None,
            *, hue: Any = None, order: Any = None, hue_order: Any = None,
            orient: Any = None, color: Any = None, palette: Any = None,
            saturation: Any = 0.75, estimator: Any = "mean",
            errorbar: Any = ("ci", 95), ci: Any = None, n_boot: Any = 1000,
            seed: Any = None, width: Any = 0.8, dodge: Any = "auto",
            gap: Any = 0.0, capsize: Any = None, errcolor: Any = "auto",
            err_kws: Any = None, alpha: Any = None, edgecolor: Any = "auto",
            linewidth: Any = None, label: Any = None, legend: Any = "auto",
            **kwargs: Any) -> Any:
    """Draw bars of a point estimate with error bars, one per category/group.

    `x` (or `y`, for horizontal bars) names the category variable and `y` the
    numeric variable; `data=` may supply both as column names. Each group is
    reduced with `estimator` (mean by default, or a name/callable), and the
    error bar spans the `errorbar` interval: `("ci", 95)` by default,
    `("sd", 1)`, `("se", 1)` or `None` to hide it. `ci=` is a shorthand for a
    CI level; `n_boot` and `seed` control the bootstrap. `hue` splits the
    data into coloured bars placed side by side when `dodge="auto"` or
    `dodge=True`. `palette` names a colormap for group colours, while `color`
    forces one colour. The drawing axes defaults to the current axes when `ax`
    is None.
    """
    if float(width) <= 0.0:
        raise ValueError("width must be positive")
    if float(gap) < 0.0:
        raise ValueError("gap must be non-negative")
    if ax is None:
        from ._pyplot import gca
        ax = gca()
    (vals, cat_groups, hue_groups, horizontal, cat_masks, hue_masks,
     colours, per_category) = _estimate_groups(
        ax, x, y, data, hue, order, hue_order, orient, palette, color,
        saturation)
    dodge_enabled = hue_groups is not None and (dodge is True or dodge == "auto")
    group_count = max(len(hue_masks), 1)
    sub_width = float(width)
    offset_step = 0.0
    if dodge_enabled:
        sub_width = max((float(width) - float(gap) * (group_count - 1))
                        / group_count, 0.01)
        offset_step = sub_width + float(gap)
    spec = _line_errorbar(errorbar, ci)
    rng = np.random.default_rng(seed)
    seen_legend: set[Any] = set()
    for cat_index, (cat_key, cat_mask) in enumerate(zip(cat_groups, cat_masks)):
        position = float(cat_index)
        for hue_index, (hue_key, hue_mask) in enumerate(hue_masks):
            mask = cat_mask & hue_mask
            if not mask.any():
                continue
            group_values = vals[mask]
            estimate, lower, upper = _estimate_with_error(
                group_values, estimator, spec, n_boot, rng)
            colour = (colours.get(hue_key) if per_category is False
                      else colours.get(cat_key, colours.get(None)))
            if hue_groups is None and per_category:
                colour = colours.get(cat_key, next(iter(colours.values())))
            centre = position
            if dodge_enabled:
                centre += (hue_index - (group_count - 1) / 2.0) * offset_step
            group_label = None
            if hue_key is not None and hue_key not in seen_legend:
                group_label = _group_name(hue_key)
                seen_legend.add(hue_key)
            elif hue_key is None and label is not None:
                group_label = label
            bar_options = dict(kwargs)
            if alpha is not None:
                bar_options["alpha"] = alpha
            if edgecolor != "auto":
                bar_options["edgecolor"] = edgecolor
            if linewidth is not None:
                bar_options["linewidth"] = linewidth
            if group_label is not None:
                bar_options["label"] = group_label
            if horizontal:
                ax.barh(centre, estimate, height=sub_width, color=colour,
                        **bar_options)
            else:
                ax.bar(centre, estimate, width=sub_width, color=colour,
                       **bar_options)
            if lower > 0.0 or upper > 0.0:
                error_options = dict(err_kws or {})
                error_options.setdefault(
                    "ecolor", colour if errcolor == "auto" else errcolor)
                if capsize is not None:
                    error_options.setdefault("capsize", capsize)
                err = np.array([[lower], [upper]])
                if horizontal:
                    ax.errorbar([centre], [estimate], xerr=err,
                                fmt="none", **error_options)
                else:
                    ax.errorbar([centre], [estimate], yerr=err,
                                fmt="none", **error_options)
    positions = np.arange(len(cat_groups), dtype=float)
    labels = [_group_name(key) for key in cat_groups]
    if horizontal:
        ax.set_yticks(positions, labels)
    else:
        ax.set_xticks(positions, labels)
    if hue_groups is not None and legend is not False and seen_legend:
        title = hue if isinstance(hue, str) else None
        if title is not None:
            ax.legend(title=title)
        else:
            ax.legend()
    return ax


def pointplot(x: Any = None, y: Any = None, data: Any = None, ax: Any = None,
              *, hue: Any = None, order: Any = None, hue_order: Any = None,
              orient: Any = None, color: Any = None, palette: Any = None,
              saturation: Any = 0.75, estimator: Any = "mean",
              errorbar: Any = ("ci", 95), ci: Any = None, n_boot: Any = 1000,
              seed: Any = None, markers: Any = "o", linestyles: Any = "-",
              marker: Any = None, linestyle: Any = None, markersize: Any = None,
              linewidth: Any = None, dodge: Any = False, capsize: Any = 0.1,
              err_kws: Any = None, label: Any = None, legend: Any = "auto",
              **kwargs: Any) -> Any:
    """Draw category point estimates joined by lines, with error bars.

    Each category (and hue group) is reduced with `estimator` (mean by
    default, or a name/callable) and drawn as a marker connected to the other
    categories, with an error bar for the `errorbar` interval: `("ci", 95)`
    by default, `("sd", 1)`, `("se", 1)` or `None` to hide it. `ci=` is a
    shorthand for a CI level and `n_boot`/`seed` control the bootstrap.
    `hue` splits the data into coloured lines with one legend entry each,
    `dodge=True` offsets the lines side by side, and `marker`/`markers` and
    `linestyle`/`linestyles` style the markers and connecting lines. The
    drawing axes defaults to the current axes when `ax` is None.
    """
    if ax is None:
        from ._pyplot import gca
        ax = gca()
    (vals, cat_groups, hue_groups, horizontal, cat_masks, hue_masks,
     colours, per_category) = _estimate_groups(
        ax, x, y, data, hue, order, hue_order, orient, palette, color,
        saturation)
    group_count = max(len(hue_masks), 1)
    offset_step = 0.8 / group_count
    spec = _line_errorbar(errorbar, ci)
    rng = np.random.default_rng(seed)
    chosen_marker = marker if marker is not None else markers
    chosen_linestyle = linestyle if linestyle is not None else linestyles
    seen_legend: set[Any] = set()
    for hue_index, (hue_key, hue_mask) in enumerate(hue_masks):
        centres: list[float] = []
        estimates: list[float] = []
        lowers: list[float] = []
        uppers: list[float] = []
        for cat_index, cat_mask in enumerate(cat_masks):
            mask = cat_mask & hue_mask
            if not mask.any():
                continue
            estimate, lower, upper = _estimate_with_error(
                vals[mask], estimator, spec, n_boot, rng)
            centre = float(cat_index)
            if dodge:
                centre += (hue_index - (group_count - 1) / 2.0) * offset_step
            centres.append(centre)
            estimates.append(estimate)
            lowers.append(lower)
            uppers.append(upper)
        if not centres:
            continue
        colour = (colours.get(hue_key) if per_category is False
                  else colours.get(None, next(iter(colours.values()))))
        group_label = None
        if hue_key is not None and hue_key not in seen_legend:
            group_label = _group_name(hue_key)
            seen_legend.add(hue_key)
        elif hue_key is None and label is not None:
            group_label = label
        line_options = dict(kwargs)
        line_options["color"] = colour
        line_options["marker"] = chosen_marker
        line_options["linestyle"] = chosen_linestyle
        if markersize is not None:
            line_options["markersize"] = markersize
        if linewidth is not None:
            line_options["linewidth"] = linewidth
        if group_label is not None:
            line_options["label"] = group_label
        if horizontal:
            ax.plot(estimates, centres, **line_options)
        else:
            ax.plot(centres, estimates, **line_options)
        if spec is not None:
            error_options = dict(err_kws or {})
            error_options.setdefault("ecolor", colour)
            error_options.setdefault("capsize", capsize)
            err = np.asarray([lowers, uppers], dtype=float)
            if horizontal:
                ax.errorbar(estimates, centres, xerr=err, fmt="none",
                            **error_options)
            else:
                ax.errorbar(centres, estimates, yerr=err, fmt="none",
                            **error_options)
    positions = np.arange(len(cat_groups), dtype=float)
    labels = [_group_name(key) for key in cat_groups]
    if horizontal:
        ax.set_yticks(positions, labels)
    else:
        ax.set_xticks(positions, labels)
    if hue_groups is not None and legend is not False and seen_legend:
        title = hue if isinstance(hue, str) else None
        if title is not None:
            ax.legend(title=title)
        else:
            ax.legend()
    return ax


def _distribution_input(x: Any, y: Any, data: Any, hue: Any, orient: Any,
                        weights: Any, name: str) -> tuple[Any, Any, Any, Any, bool, bool]:
    """Resolve numeric samples, group keys, weights, orientation and grouping."""
    horizontal = False
    grouped = False
    if x is None and y is None:
        if data is None:
            raise ValueError(f"{name} needs data, x or y")
        if hasattr(data, "keys") and callable(data.keys):
            keys = list(data.keys())
            arrays = [_as_f64(data[key]) for key in keys]
            if not arrays:
                raise ValueError(f"{name} needs at least one dataset")
            if len({arr.size for arr in arrays}) != 1:
                raise ValueError("all data columns must have the same length")
            vals = np.concatenate(arrays)
            group_keys = np.concatenate([
                np.full(arr.size, key, dtype=object)
                for key, arr in zip(keys, arrays)])
            grouped = len(keys) > 1
        else:
            arr = np.asarray(data, dtype=float)
            if arr.ndim == 1:
                vals = arr.astype(float)
                group_keys = np.zeros(vals.size, dtype=object)
            elif arr.ndim == 2:
                vals = arr.reshape(-1).astype(float)
                group_keys = np.repeat(
                    np.arange(arr.shape[1], dtype=object), arr.shape[0])
                grouped = arr.shape[1] > 1
            else:
                raise ValueError(
                    f"{name} data must be one or two dimensional")
    else:
        raw_x = _resolve_raw(x, data, "x") if x is not None else None
        raw_y = _resolve_raw(y, data, "y") if y is not None else None
        if raw_x is not None and raw_y is not None:
            raise ValueError(f"{name} takes one numeric variable, not both x and y")
        if raw_x is not None:
            is_num, vals = _numeric_column(raw_x)
            if not is_num:
                raise ValueError("x must be numeric")
        else:
            is_num, vals = _numeric_column(raw_y)
            if not is_num:
                raise ValueError("y must be numeric")
            horizontal = True
        if orient is not None:
            option = str(orient).lower()
            if option in ("h", "horizontal"):
                horizontal = True
            elif option in ("v", "vertical"):
                horizontal = False
            else:
                raise ValueError(f"unsupported orient: {orient!r}")
        if hue is not None:
            raw_hue = _resolve_raw(hue, data, "hue")
            if raw_hue.size != vals.size:
                raise ValueError("hue must have one value per data point")
            group_keys = np.empty(vals.size, dtype=object)
            for index, value in enumerate(raw_hue):
                group_keys[index] = _hue_key(value)
            grouped = True
        else:
            group_keys = np.zeros(vals.size, dtype=object)
    w = None
    if weights is not None:
        if isinstance(weights, str) and data is not None:
            weights = data[weights]
        w = _as_f64(weights)
        if w.size != vals.size:
            raise ValueError("weights must match the sample size")
    keep = np.isfinite(vals)
    keep &= np.asarray([key is not None for key in group_keys], dtype=bool)
    if w is not None:
        keep &= np.isfinite(w)
    if not keep.any():
        raise ValueError(f"{name} needs at least one finite value")
    return (vals[keep], group_keys[keep],
            None if w is None else w[keep], horizontal, grouped,
            hue is not None)


def _hist_stat(counts: Any, widths: Any, total: float, stat: Any) -> Any:
    """Scale raw bin counts to the requested histogram statistic."""
    name = str(stat).lower()
    if name == "count":
        return counts
    if name == "frequency":
        return counts / widths if np.all(widths > 0.0) else counts
    safe_total = total if total != 0.0 else 1.0
    if name == "density":
        return counts / (safe_total * widths)
    if name in ("probability", "proportion"):
        return counts / safe_total
    if name == "percent":
        return 100.0 * counts / safe_total
    raise ValueError(f"unsupported stat: {stat!r}")


def histplot(x: Any = None, y: Any = None, data: Any = None, ax: Any = None,
             *, hue: Any = None, hue_order: Any = None, weights: Any = None,
             stat: Any = "count", bins: Any = "auto", binwidth: Any = None,
             binrange: Any = None, cumulative: Any = False,
             common_norm: Any = True, multiple: Any = "layer",
             element: Any = "bars", shrink: Any = 1.0, color: Any = None,
             palette: Any = None, alpha: Any = None, edgecolor: Any = None,
             linewidth: Any = None, orient: Any = None, legend: Any = True,
             label: Any = None, **kwargs: Any) -> Any:
    """Draw a seaborn-style histogram with selectable statistics.

    `x` (or `y`, for horizontal bars) is the numeric sample; column names are
    read from `data`. Wide-form `data` (a mapping or 2-D array) draws one
    histogram per column. `stat` picks the bin values: `"count"` (default),
    `"density"` (integrates to 1), `"probability"`/`"proportion"` (sums to 1),
    `"percent"` or `"frequency"` (counts per unit width). `bins`,
    `binwidth`, `binrange` and `cumulative` control the binning, and
    `common_norm=True` normalizes density/probability across all hue groups.

    `hue` splits the sample into coloured, labelled groups. `multiple`
    places them as `"layer"` (default), `"stack"`, `"dodge"` side by side or
    `"fill"` stacked to unit height per bin. `element` accepts `"bars"`,
    `shrink`, `alpha`, `edgecolor`, `linewidth`, `palette` and `color` style
    the bars. The drawing axes defaults to the current axes when `ax` is
    None.
    """
    if element != "bars":
        raise ValueError(f"unsupported element: {element!r}")
    if multiple not in ("layer", "stack", "dodge", "fill"):
        raise ValueError(f"unsupported multiple: {multiple!r}")
    if not 0.0 < float(shrink) <= 1.0:
        raise ValueError("shrink must be in (0, 1]")
    if ax is None:
        from ._pyplot import gca
        ax = gca()
    vals, group_keys, w, horizontal, grouped, has_hue = _distribution_input(
        x, y, data, hue, orient, weights, "histplot")
    groups = _ordered_groups(group_keys, hue_order)
    if not groups:
        raise ValueError("histplot needs at least one group")
    masks = _masks(group_keys, groups)
    if binrange is not None:
        if len(binrange) != 2 or float(binrange[0]) >= float(binrange[1]):
            raise ValueError("binrange must be (low, high) with low < high")
        lo, hi = float(binrange[0]), float(binrange[1])
    else:
        lo, hi = float(vals.min()), float(vals.max())
    if binwidth is not None:
        step = float(binwidth)
        if step <= 0.0:
            raise ValueError("binwidth must be positive")
        if hi <= lo:
            lo, hi = lo - step / 2.0, hi + step / 2.0
        count = max(int(np.ceil((hi - lo) / step - 1e-12)), 1)
        edges = lo + step * np.arange(count + 1)
    else:
        edges = np.histogram_bin_edges(vals, bins=bins,
                                       range=(lo, hi) if binrange is not None else None)
    widths = np.diff(edges)
    centres = (edges[:-1] + edges[1:]) / 2.0
    counts = []
    totals = []
    for mask in masks:
        group_weights = None if w is None else w[mask]
        count, _ = np.histogram(vals[mask], bins=edges,
                                weights=group_weights)
        counts.append(np.asarray(count, dtype=float))
        totals.append(float(count.sum()))
    global_total = float(np.sum(totals)) if common_norm else None
    heights = []
    for count, total in zip(counts, totals):
        norm_total = global_total if global_total is not None else total
        heights.append(_hist_stat(count, widths, norm_total, stat))
    if multiple == "fill":
        column_totals = np.sum(heights, axis=0)
        column_totals = np.where(column_totals == 0.0, 1.0, column_totals)
        heights = [values / column_totals for values in heights]
    if cumulative:
        if str(stat).lower() == "density":
            heights = [np.cumsum(count) / (total if total else 1.0)
                       for count, total in zip(counts, totals)]
        else:
            heights = [np.cumsum(values) for values in heights]
    colours = _kde_colours(ax, groups, palette, color)
    group_count = len(groups)
    if multiple == "dodge":
        width = widths * float(shrink) / group_count
    else:
        width = widths * float(shrink)
    if alpha is None and multiple == "layer" and grouped:
        alpha = 0.5
    running = np.zeros(len(centres), dtype=float)
    for g in range(group_count):
        values = heights[g]
        colour = colours[g]
        group_label = _group_name(groups[g]) if grouped else label
        bar_options = dict(kwargs)
        if alpha is not None:
            bar_options["alpha"] = alpha
        if edgecolor is not None:
            bar_options["edgecolor"] = edgecolor
        if linewidth is not None:
            bar_options["linewidth"] = linewidth
        if group_label is not None and group_label != "":
            bar_options["label"] = group_label
        if multiple == "dodge":
            offset = (g - (group_count - 1) / 2.0) * width
            positions = centres + offset
        else:
            positions = centres
        bottom = running if multiple in ("stack", "fill") else None
        if horizontal:
            ax.barh(positions, values, height=width, left=bottom,
                    color=colour, **bar_options)
        else:
            ax.bar(positions, values, width=width, bottom=bottom,
                   color=colour, **bar_options)
        if multiple in ("stack", "fill"):
            running = running + values
    axis_label = {"count": "Count", "frequency": "Frequency",
                  "density": "Density", "probability": "Probability",
                  "proportion": "Proportion", "percent": "Percent"}
    label_text = ("Proportion" if multiple == "fill"
                  else axis_label.get(str(stat).lower()))
    if label_text is not None:
        if horizontal:
            ax.set_xlabel(label_text)
        else:
            ax.set_ylabel(label_text)
    if has_hue and legend is not False:
        title = hue if isinstance(hue, str) else None
        if title is not None:
            ax.legend(title=title)
        else:
            ax.legend()
    elif grouped and legend is not False:
        ax.legend()
    return ax


def ecdfplot(x: Any = None, y: Any = None, data: Any = None, ax: Any = None,
             *, hue: Any = None, hue_order: Any = None, weights: Any = None,
             stat: Any = "proportion", complementary: Any = False,
             orient: Any = None, color: Any = None, palette: Any = None,
             legend: Any = True, label: Any = None, **kwargs: Any) -> Any:
    """Draw an empirical cumulative distribution step curve.

    `x` (or `y`, for horizontal orientation) is the numeric sample, and
    column names are read from `data`; wide-form `data` draws one curve per
    column. `stat` selects the cumulative value: `"proportion"` (default,
    also accepted as `"probability"`), `"count"` or `"percent"`.
    `complementary=True` draws the survival function (one minus the ECDF),
    and `weights` gives one weight per observation. `hue` splits the sample
    into coloured, labelled curves. The drawing axes defaults to the current
    axes when `ax` is None.
    """
    name = str(stat).lower()
    if name == "probability":
        name = "proportion"
    if name not in ("proportion", "count", "percent"):
        raise ValueError(f"unsupported stat: {stat!r}")
    if ax is None:
        from ._pyplot import gca
        ax = gca()
    vals, group_keys, w, horizontal, grouped, has_hue = _distribution_input(
        x, y, data, hue, orient, weights, "ecdfplot")
    groups = _ordered_groups(group_keys, hue_order)
    if not groups:
        raise ValueError("ecdfplot needs at least one group")
    masks = _masks(group_keys, groups)
    colours = _kde_colours(ax, groups, palette, color)
    for g, (group, mask) in enumerate(zip(groups, masks)):
        group_values = vals[mask]
        order = np.argsort(group_values, kind="stable")
        xs = group_values[order]
        if w is not None:
            cumulative = np.cumsum(w[mask][order])
        else:
            cumulative = np.arange(1, xs.size + 1, dtype=float)
        total = float(cumulative[-1]) if cumulative[-1] != 0.0 else 1.0
        if name == "proportion":
            ys = cumulative / total
        elif name == "percent":
            ys = 100.0 * cumulative / total
        else:
            ys = cumulative
        if complementary:
            ys = ys[-1] - ys
        group_label = _group_name(group) if grouped else label
        line_options = dict(kwargs)
        line_options["color"] = colours[g]
        if group_label is not None and group_label != "":
            line_options["label"] = group_label
        if horizontal:
            ax.step(ys, xs, where="post", **line_options)
        else:
            ax.step(xs, ys, where="post", **line_options)
    if has_hue and legend is not False:
        title = hue if isinstance(hue, str) else None
        if title is not None:
            ax.legend(title=title)
        else:
            ax.legend()
    elif grouped and legend is not False:
        ax.legend()
    return ax


def _heatmap_labels(data: Any, labels: Any, count: int, attr: str,
                     name: str) -> list[Any]:
    """Tick labels for one heatmap axis: names from data, `True` or a list."""
    if labels is False:
        return []
    if isinstance(labels, (list, tuple)) or hasattr(labels, "tolist"):
        values = list(labels)
        if len(values) != count:
            raise ValueError(
                f"{name} must have {count} labels, got {len(values)}")
        return values
    if labels is True or labels == "auto":
        names = getattr(data, attr, None)
        if names is not None and len(names) == count:
            return list(names)
        if labels is True or labels == "auto":
            return list(range(count))
    return list(range(count))


def _format_annotation(value: float, fmt: Any) -> str:
    """Format one heatmap cell value with a format string or callable."""
    if callable(fmt):
        return str(fmt(value))
    text = str(fmt)
    if "{" in text:
        return text.format(value)
    try:
        return format(value, text)
    except (TypeError, ValueError):
        return format(int(value), text)


def heatmap(data: Any, *, vmin: Any = None, vmax: Any = None,
            cmap: Any = None, center: Any = None, robust: Any = False,
            annot: Any = None, fmt: Any = ".2g", annot_kws: Any = None,
            linewidths: Any = 0.0, linecolor: Any = "white",
            cbar: Any = True, cbar_kws: Any = None, cbar_ax: Any = None,
            square: Any = False, xticklabels: Any = "auto",
            yticklabels: Any = "auto", mask: Any = None, ax: Any = None,
            **kwargs: Any) -> Any:
    """Draw a 2-D matrix as a coloured grid with optional cell annotations.

    `annot=True` writes each cell value with `fmt` (a format string or
    callable), or pass an array of texts; `annot_kws` styles the text.
    `mask` hides True cells as blank, `linewidths`/`linecolor` draw cell
    borders, and `square=True` keeps cells square. `center` uses a diverging
    two-slope scale around that value, `robust=True` clips the colour scale to
    the 2nd and 98th percentiles, and `cbar=True` adds a colour bar.

    DataFrames supply their column and index names as the tick labels unless
    `xticklabels`/`yticklabels` override them. The drawing axes defaults to the
    current axes when `ax` is None.
    """
    values = np.asarray(data, dtype=float)
    if values.ndim != 2:
        raise ValueError("heatmap expects a 2-D array")
    rows, cols = values.shape
    hidden = np.zeros((rows, cols), dtype=bool)
    if mask is not None:
        hidden = np.asarray(mask, dtype=bool)
        if hidden.shape != values.shape:
            raise ValueError("mask must have the same shape as data")
    shown = values.copy()
    if hidden.any():
        shown[hidden] = np.nan
    valid = values[~hidden]
    valid = valid[np.isfinite(valid)]
    if valid.size == 0:
        raise ValueError("heatmap needs at least one finite value")
    if robust:
        lo, hi = np.percentile(valid, [2.0, 98.0])
        vmin = float(lo) if vmin is None else vmin
        vmax = float(hi) if vmax is None else vmax
    if vmin is None:
        vmin = float(valid.min())
    if vmax is None:
        vmax = float(valid.max())
    if center is not None:
        # Expand the colour limits evenly around `center`, so a diverging
        # colormap puts the neutral colour on that value.
        middle = float(center)
        spread = max(float(vmax) - middle, middle - float(vmin))
        vmin, vmax = middle - spread, middle + spread
    if ax is None:
        from ._pyplot import gca
        ax = gca()
    if cmap is None:
        from ._config import rcParams
        cmap = rcParams.get("image.cmap", "viridis")
    kwargs.setdefault("interpolation", "nearest")
    image = ax.imshow(shown, cmap=cmap, vmin=vmin, vmax=vmax,
                      aspect="equal" if square else "auto", **kwargs)
    colormap = get_cmap(cmap)
    x_labels = _heatmap_labels(data, xticklabels, cols, "columns",
                               "xticklabels")
    y_labels = _heatmap_labels(data, yticklabels, rows, "index",
                               "yticklabels")
    if xticklabels is False:
        ax.set_xticks([])
    else:
        ax.set_xticks(list(range(cols)), [str(label) for label in x_labels])
    if yticklabels is False:
        ax.set_yticks([])
    else:
        ax.set_yticks(list(range(rows)), [str(label) for label in y_labels])
    if hidden.any():
        for row in range(rows):
            for col in range(cols):
                if hidden[row, col]:
                    ax.add_patch(Rectangle(
                        (col - 0.5, row - 0.5), 1.0, 1.0,
                        facecolor="white", edgecolor="none"))
    if linewidths:
        width = float(linewidths)
        ax.hlines(np.arange(rows + 1) - 0.5, -0.5, cols - 0.5,
                  colors=linecolor, linewidths=width)
        ax.vlines(np.arange(cols + 1) - 0.5, -0.5, rows - 0.5,
                  colors=linecolor, linewidths=width)
    if annot is not None and annot is not False:
        text_options = dict(annot_kws or {})
        explicit_color = text_options.pop("color", None)
        if isinstance(annot, (bool, np.bool_)):
            annotations = None
        else:
            annotations = np.asarray(annot, dtype=object)
            if annotations.shape != values.shape:
                raise ValueError(
                    "annot must be a bool or have the same shape as data")
        for row in range(rows):
            for col in range(cols):
                if hidden[row, col]:
                    continue
                value = values[row, col]
                if not np.isfinite(value):
                    continue
                text = (_format_annotation(float(value), fmt)
                        if annotations is None
                        else str(annotations[row, col]))
                if explicit_color is not None:
                    colour = explicit_color
                else:
                    span = float(vmax) - float(vmin)
                    t = ((value - float(vmin)) / span
                         if span > 0.0 else 0.5)
                    red, green, blue = np.asarray(
                        colormap(float(np.clip(t, 0.0, 1.0)))).ravel()[:3]
                    luminance = 0.299 * red + 0.587 * green + 0.114 * blue
                    colour = "white" if luminance < 0.5 else "black"
                ax.text(col, row, text, ha="center", va="center",
                        color=colour, **text_options)
    if cbar:
        options = dict(cbar_kws or {})
        ax.figure.colorbar(image, ax=ax, cax=cbar_ax, **options)
    return ax

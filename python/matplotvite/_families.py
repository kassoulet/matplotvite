"""Seaborn-style plot families: regression and density helpers."""
from typing import Any

import numpy as np

from ._artists import Rectangle
from ._helpers import get_cmap
from ._plot_helpers import (
    _STYLE_LINESTYLES,
    _STYLE_MARKERS,
    _bivariate_kde,
    _column,
    _group_column,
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
                 palette: Any, color: Any, hue: Any, style: Any) -> tuple[list[Any], Any]:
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
             palette: Any = None, estimator: Any = "mean",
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
                                   palette, color, hue, style)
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

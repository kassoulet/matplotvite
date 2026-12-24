"""Plotting helpers shared by the axes mixins."""
import datetime as _datetime
import hashlib as _hashlib
import math as _math
from statistics import NormalDist
from typing import TYPE_CHECKING, Any, ClassVar, Optional

import numpy as np

from . import tri, units
from ._artists import _MARKERS
from ._helpers import (
    _CYCLE,
    _FMT_COLORS,
    Path,
    _as_list,
    _date_to_num,
    _datetime_to_num,
    _is_rgb,
    _linestyle_string,
    _looks_like_dates,
    _noop_method,
    _norm_color,
    _Transform,
    get_cmap,
)


def _norm_aspect(a: Any) -> Any:
    if isinstance(a, str):
        if a == "auto": return None
        if a == "equal": return 1.0
        raise ValueError(f"unsupported aspect: {a!r} (use 'auto', 'equal' or a number)")
    a = float(a)
    if not a > 0:
        raise ValueError(f"aspect must be positive, got {a!r}")
    return a


def _figimage_payload_estimate(data: Any) -> Any:
    """Upper bound on the base64 payload for one RGBA figure image."""
    pixels = int(data.shape[0]) * int(data.shape[1])
    return (pixels * 4 + 2) // 3 * 4


def _as_image(X: Any) -> Any:
    a = np.asarray(X, dtype=np.float64)
    if a.ndim == 3 and a.shape[2] in (3, 4):
        return a
    if a.ndim == 2:
        return a
    raise ValueError("imshow expects a 2-D array or an (H, W, 3|4) RGB(A) array")


def _convert_units(values: Any, axis: Any, unit: Any = None) -> Any:
    """Apply a registered `matplotlib.units` converter, if the data has one."""
    if values is None:
        return values
    items = _as_list(values)
    if (np.ndim(items) == 0 or not hasattr(items, "__getitem__")
            or np.asarray(items).size == 0):
        return values
    converter = units.registry.get_converter(np.asarray(items).ravel()[0])
    if converter is None:
        return values
    if unit is None:
        unit = converter.default_units(values, axis)
    info = converter.axisinfo(unit, axis)
    if info is not None:
        if info.label:
            axis.set_label_text(info.label)
        if info.majloc is not None:
            axis.set_major_locator(info.majloc)
        if info.majfmt is not None:
            axis.set_major_formatter(info.majfmt)
    return converter.convert(values, unit, axis)


def _series(x: Any, y: Any, label: Any, color: Any, linestyle: Any = "-",
            linewidth: Any = 2.0, marker: Any = "", markersize: Any = 6.0,
            mfc: Any = None, mec: Any = None, mew: Any = 1.0, alpha: Any = None,
            drawstyle: Any = "default", gid: Any = "") -> dict[str, Any]:
    return dict(x=_as_f64(x), y=_as_f64(y),
                label=str(label), color=_norm_color(color), linestyle=_linestyle_string(linestyle),
                linewidth=float(linewidth), marker=str(marker), markersize=float(markersize),
                mfc=_norm_color(mfc), mec=_norm_color(mec), mew=float(mew),
                alpha=None if alpha is None else float(alpha), drawstyle=str(drawstyle),
                gid=str(gid or ""))


def _streamplot_field(x: Any, y: Any, u: Any, v: Any
                      ) -> tuple[Any, Any, Any, Any, Any]:
    """Validate and unpack a streamplot's rectangular vector field."""
    xa, ya = np.asarray(x, dtype=float), np.asarray(y, dtype=float)
    mask = np.ma.getmaskarray(u) if np.ma.isMaskedArray(u) else None
    ua = np.asarray(np.ma.filled(u, np.nan), dtype=float)
    va = np.asarray(np.ma.filled(v, np.nan), dtype=float)
    if ua.ndim > 2 or va.ndim > 2:
        raise ValueError("'u' and 'v' can have at maximum 2 dimensions")
    if ua.shape != va.shape:
        raise ValueError("U and V must have the same shape")
    if xa.ndim > 2 or ya.ndim > 2:
        raise ValueError("'x' and 'y' can have at maximum 2 dimensions")
    if xa.ndim == 1 and ya.ndim == 1:
        if xa.size == ua.shape[1] and ya.size == ua.shape[0]:
            xa, ya = np.meshgrid(xa, ya)
        elif xa.size == ua.size and ya.size == ua.size:
            xa, ya = xa.reshape(ua.shape), ya.reshape(ua.shape)
        else:
            raise ValueError("X and Y must match U's shape or one axis each")
    if xa.shape != ua.shape or ya.shape != ua.shape:
        raise ValueError("X, Y, U and V must have the same shape")
    if not np.allclose(xa, xa[0:1, :]):
        raise ValueError("The rows of 'x' must be equal")
    if not np.allclose(ya, ya[:, 0:1]):
        raise ValueError("The columns of 'y' must be equal")
    xs, ys = np.asarray(xa[0, :], dtype=float), np.asarray(ya[:, 0], dtype=float)
    if xs.size < 2 or ys.size < 2:
        raise ValueError("streamplot needs at least a 2x2 grid")
    for values, name in ((xs, "x"), (ys, "y")):
        spacing = np.diff(values)
        if spacing.size > 1 and not np.allclose(spacing, spacing[0], rtol=1e-7, atol=1e-12):
            raise ValueError(f"'{name}' values must be equally spaced")
        if not np.all(spacing > 0):
            raise ValueError(f"'{name}' values must be strictly increasing")
    if mask is None:
        mask = ~np.isfinite(ua)
    else:
        mask = np.asarray(mask, dtype=bool) | ~np.isfinite(ua)
    ua = np.where(mask, np.nan, ua)
    va = np.where(mask, np.nan, va)
    return xs, ys, ua, va, mask


def _streamplot_bracket(values: Any, coordinate: Any) -> Any:
    if coordinate < values[0] or coordinate > values[-1]:
        return None, None
    index = int(np.searchsorted(values, coordinate, side="right") - 1)
    index = min(max(index, 0), len(values) - 2)
    t = (coordinate - values[index]) / (values[index + 1] - values[index])
    return index, float(t)


def _streamplot_sample(values: Any, xs: Any, ys: Any, px: float, py: float) -> Any:
    """Bilinear sample of a scalar field, returning NaN outside the grid."""
    ix, tx = _streamplot_bracket(xs, px)
    iy, ty = _streamplot_bracket(ys, py)
    if ix is None or iy is None:
        return float("nan")
    v00, v01 = values[iy, ix], values[iy, ix + 1]
    v10, v11 = values[iy + 1, ix], values[iy + 1, ix + 1]
    return float((1 - tx) * (1 - ty) * v00 + tx * (1 - ty) * v01
                 + (1 - tx) * ty * v10 + tx * ty * v11)


def _streamplot_sampler(xs: Any, ys: Any, u: Any, v: Any, mask: Any) -> Any:
    """Bilinear vector-field sampler that rejects samples touching a mask."""
    def sample(px: Any, py: Any) -> Any:
        ix, tx = _streamplot_bracket(xs, px)
        iy, ty = _streamplot_bracket(ys, py)
        if ix is None or iy is None:
            return float("nan"), float("nan")
        if mask[iy:iy + 2, ix:ix + 2].any():
            return float("nan"), float("nan")
        weights = ((1 - tx) * (1 - ty), tx * (1 - ty),
                   (1 - tx) * ty, tx * ty)
        ux = (weights[0] * u[iy, ix] + weights[1] * u[iy, ix + 1]
              + weights[2] * u[iy + 1, ix] + weights[3] * u[iy + 1, ix + 1])
        vy = (weights[0] * v[iy, ix] + weights[1] * v[iy, ix + 1]
              + weights[2] * v[iy + 1, ix] + weights[3] * v[iy + 1, ix + 1])
        return float(ux), float(vy)
    return sample


def _hash_value(hasher: Any, value: Any) -> Any:
    """Feed a deterministic representation of nested panel data to `hasher`."""
    if isinstance(value, np.ndarray):
        array = np.ascontiguousarray(value)
        hasher.update(b"array")
        hasher.update(array.dtype.str.encode())
        hasher.update(str(array.shape).encode())
        # Hash the existing buffer directly; tobytes() copied every array on
        # every savefig even when the figure had not changed.
        try:
            payload = memoryview(array).cast("B")
        except (TypeError, ValueError):
            hasher.update(array.tobytes())
        else:
            hasher.update(payload)
    elif isinstance(value, dict):
        hasher.update(b"dict")
        for key in sorted(value, key=repr):
            _hash_value(hasher, key)
            _hash_value(hasher, value[key])
    elif isinstance(value, (list, tuple)):
        hasher.update(b"seq")
        hasher.update(str(len(value)).encode())
        for item in value:
            _hash_value(hasher, item)
    elif isinstance(value, bytes):
        hasher.update(b"bytes")
        hasher.update(value)
    elif isinstance(value, str):
        hasher.update(b"str")
        hasher.update(value.encode())
    elif value is None:
        hasher.update(b"none")
    else:
        hasher.update(b"repr")
        hasher.update(repr(value).encode())


def _panel_cache_key(panel: Any) -> Any:
    """Stable fingerprint used by the renderer's per-panel fragment cache."""
    try:
        # Change detection, not security: SHA-1 hashes large arrays ~2.7x faster
        # than BLAKE2b (the hash was over half of a 1M-point scatter save).
        hasher = _hashlib.sha1(usedforsecurity=False)
        _hash_value(hasher, panel)
        return hasher.hexdigest()
    except (TypeError, ValueError):
        return ""


def _resolve_data_args(args: Any, data: Any, x: Any, y: Any) -> Any:
    """Resolve `data=` columns for `plot(..., x=, y=)` and `plot("x", "y", data=)`."""
    def with_index(values: Any) -> Any:
        index = getattr(values, "index", None)
        return (index, values) if index is not None else (values,)

    if x is not None or y is not None:
        if y is None:
            raise TypeError("plot requires y when using data=")
        if data is None:
            return (y,) if x is None else (x, y)
        def pick_column(name: Any) -> Any:
            return data[name] if isinstance(name, str) else name

        return with_index(pick_column(y)) if x is None else (
            pick_column(x), pick_column(y))
    if data is None:
        return args

    def pick(name: Any) -> Any:
        try:
            return data[name]
        except (KeyError, IndexError, TypeError):
            return name

    if len(args) == 1:
        return with_index(pick(args[0]))
    if len(args) >= 2:
        return (pick(args[0]), pick(args[1]), *args[2:])
    return args


def _plot_args(args: Any, fmt: Any) -> Any:
    """Split plot args into (x, y, fmt) groups, supporting multiple data sets.

    `plot(y)`, `plot(x, y)`, `plot(y, "r--")`, `plot(x, y, "r--")` and the
    repeated `plot(x1, y1, x2, y2, ...)` form Matplotlib accepts all map to
    groups; a trailing format string applies to the group before it.
    """
    groups: list[tuple[object, ...]] = []
    i = 0
    while i < len(args):
        arg = args[i]
        if isinstance(arg, str):
            if groups and groups[-1][2] is None:
                groups[-1] = (groups[-1][0], groups[-1][1], arg)
            i += 1
            continue
        if i + 1 < len(args) and not isinstance(args[i + 1], str):
            groups.append((arg, args[i + 1], None))
            i += 2
        elif i + 1 < len(args):
            groups.append((None, arg, args[i + 1]))
            i += 2
        else:
            groups.append((None, arg, None))
            i += 1
    if not groups:
        raise TypeError("plot expects y, (x, y) or (x, y, fmt)")
    if len(groups) > 1 and groups[-1][0] is None:
        raise TypeError("third arg must be a format string")
    return groups


class MarkerStyle:
    """Marker descriptor, as `matplotlib.markers.MarkerStyle`."""

    markers: ClassVar[dict[str, None]] = {
        **{name: None for name in sorted(_MARKERS)},
        "None": None, "none": None, " ": None, "": None}
    filled_markers = tuple("osD^v<>pP*hHX")

    def __init__(self, marker: Any = "o", fillstyle: Any = None, transform: Any = None,
                 capstyle: Any = None, joinstyle: Any = None) -> None:
        if isinstance(marker, MarkerStyle):
            marker = marker.get_marker()
        self._marker = marker
        self._fillstyle = "full" if fillstyle is None else str(fillstyle)

    def get_marker(self) -> Any: return self._marker
    def set_marker(self, marker: Any) -> Any: self._marker = marker; return self
    def get_fillstyle(self) -> Any: return self._fillstyle
    def set_fillstyle(self, fillstyle: Any) -> Any: self._fillstyle = str(fillstyle); return self
    def get_transform(self) -> Any: return _Transform()
    def get_alt_transform(self) -> Any: return _Transform()
    def get_capstyle(self) -> Any: return "butt"
    def get_joinstyle(self) -> Any: return "round"
    get_snap_threshold = _noop_method("get_snap_threshold", 'self')
    def is_filled(self) -> Any:
        return self._fillstyle == "full" and str(self._marker) in self.filled_markers
    def get_path(self) -> Any: return Path.unit_circle()
    get_alt_path = _noop_method("get_alt_path", 'self')
    def rotated(self, *args: Any, **kwargs: Any) -> Any: return self
    def scaled(self, *args: Any, **kwargs: Any) -> Any: return self
    def __str__(self) -> Any: return str(self._marker)
    def __repr__(self) -> Any: return f"MarkerStyle({self._marker!r})"


def _parse_fmt(fmt: Any) -> Any:
    """Split a matplotlib fmt string into (colour, linestyle, marker)."""
    color_map = {"b": "blue", "g": "green", "r": "red", "c": "cyan",
                 "m": "magenta", "y": "yellow", "k": "black", "w": "white"}
    markers = _MARKERS
    color, style, mark = None, "", ""
    i = 0
    while i < len(fmt):
        ch = fmt[i]
        if ch in color_map and color is None:
            color = color_map[ch]
            i += 1
        elif ch == "-" and i + 1 < len(fmt) and fmt[i + 1] in "-.":
            style = "--" if fmt[i + 1] == "-" else "-."
            i += 2
        elif ch == "-":
            style, i = "-", i + 1
        elif ch in ":.":
            style, i = ":", i + 1
        elif ch in markers:
            mark, i = ch, i + 1
        else:
            i += 1
    if not style:
        style = "None" if mark else "-"
    return color, style, mark


def _log_bounds(lo: Any, hi: Any, scale: Any, minpos: Any) -> Any:
    """Log axes can only cover positive data; the lower bound climbs to the
    smallest positive sample when the data crosses zero.

    `minpos` is that sample, or a callable that returns it. It is only
    evaluated when the scale is 'log'.
    """
    lo, hi = float(lo), float(hi)
    if scale != "log":
        return (lo, hi)
    smallest = minpos() if callable(minpos) else minpos
    # An axis without a positive sample keeps Matplotlib's placeholder lower
    # limit of one decade times the smallest positive number.
    smallest = float(smallest) if smallest is not None else 1.0
    if not np.isfinite(smallest):
        smallest = 1.0
    lo = max(lo, smallest)
    if hi <= lo:
        hi = lo * 10.0
    return (lo, hi)


_STEM_MARKERS = "os^v<>Dx+.*hHpPXd8|_1234"


def _stem_fmt(fmt: Any, default_marker: Any = None
              ) -> tuple[Optional[str], Any, Any]:
    """Split a stem `linefmt`/`markerfmt` into (colour, style, marker)."""
    text = str(fmt or "")
    colour = _FMT_COLORS.get(text[:1]) if text[:1] in _FMT_COLORS else None
    rest = text[1:] if colour else text
    style = "-"
    for candidate in ("--", "-.", ":", "-"):
        if candidate in rest:
            style = candidate
            break
    marker = default_marker
    if rest and rest[-1] in _STEM_MARKERS:
        marker = rest[-1]
    return colour, style, marker


def _line_colors(colors: Any, n: int) -> list[Any]:
    if colors is None:
        return [_CYCLE[0]] * n
    if isinstance(colors, str):
        return [_norm_color(colors)] * n
    if _is_rgb(colors):
        return [_norm_color(colors)] * n
    values = list(colors) if isinstance(colors, (list, tuple, np.ndarray)) else []
    if len(values) == n and all(_is_rgb(c) for c in values):
        return [_norm_color(c) for c in values]
    vals = [_norm_color(c) for c in np.asarray(colors, dtype=object).ravel()]
    if len(vals) != n:
        raise ValueError("colors must be a single colour or one per segment")
    return vals


def _line_styles(styles: Any, n: Any) -> Any:
    if styles is None:
        return ["-"] * n
    if isinstance(styles, str) or (
        isinstance(styles, tuple) and len(styles) == 2
        and not isinstance(styles[0], (str, tuple))
    ):
        return [_linestyle_string(styles)] * n
    vals = [_linestyle_string(s) for s in list(styles)]
    if len(vals) != n:
        raise ValueError("linestyles must be a single style or one per segment")
    return vals


def _check_same_length(a: Any, b: Any,
                       message: str = "x and y must have the same length") -> None:
    """Raise the axis-length error shared by the plotting helpers."""
    if a.size != b.size:
        raise ValueError(message)


def _hue_key(value: Any) -> Any:
    """Hashable group key for one hue value; None marks a missing value."""
    if value is None:
        return None
    if isinstance(value, (float, np.floating)) and not np.isfinite(value):
        return None
    return value


def _group_name(value: Any) -> str:
    """Legend label for one hue value: `3` for 3.0, the text itself for text."""
    if isinstance(value, (float, np.floating)):
        return f"{float(value):g}"
    return str(value)


def _hue_groups(hue: Any) -> Any:
    """`(key, mask)` pairs, one per distinct hue value, in order of appearance.

    Points whose hue is missing get no group: they are left out of the split.
    """
    masks: Any = {}
    order: Any = []
    for index, value in enumerate(hue):
        key = _hue_key(value)
        if key is None:
            continue
        if key not in masks:
            masks[key] = np.zeros(hue.size, dtype=bool)
            order.append(key)
        masks[key][index] = True
    return [(key, masks[key]) for key in order]


def _group_column(value: Any, data: Any, name: str) -> Any:
    """Values of a `hue=` or `style=` argument: a column name reads from `data`."""
    if isinstance(value, str):
        if data is None:
            raise ValueError(f"{name} is a column name, but no data= was given")
        return np.asarray(data[value]).ravel()
    return np.asarray(value).ravel()


# Cycles that tell style groups apart: dash patterns on lines, markers on
# points, and fading alpha on bars, which have no dash or marker to change.
_STYLE_LINESTYLES = ("-", "--", ":", "-.")
_STYLE_MARKERS = ("o", "s", "^", "D", "v", "P", "X", "*", "p", "h", "8", "d")
_STYLE_ALPHAS = (1.0, 0.75, 0.55, 0.4, 0.9, 0.65)


def _style_value(cycle: Any, level: int) -> Any:
    """The value one style level takes from a cycle."""
    return cycle[level % len(cycle)]


def _as_f64(v: Any) -> np.ndarray:
    arr = np.asarray(_as_list(v))
    if arr.dtype.kind == "O":
        def number(item: Any) -> Any:
            if item is None or np.ma.is_masked(item):
                return np.nan
            if isinstance(item, (np.datetime64, _datetime.date)):
                return _datetime_to_num(item)
            if hasattr(item, "_seconds") and hasattr(item, "frame"):
                return float(item._seconds)
            if hasattr(item, "_jd"):
                return float(item._jd + getattr(item, "_seconds", 0.0) / 86400.0)
            if hasattr(item, "get_value"):
                value = item.get_value()
                if np.isscalar(value):
                    return float(value)
            if hasattr(item, "_value"):
                return float(item._value)
            if hasattr(item, "value"):
                return float(item.value)
            return float(item)
        arr = np.asarray([number(item) for item in arr.ravel()],
                         dtype=np.float64).reshape(arr.shape)
    return np.ascontiguousarray(np.asarray(arr, dtype=np.float64).ravel())


def _band(xs: Any, ys: Any, color: Any, alpha: Any,
          label: Any = "") -> dict[str, Any]:
    return dict(x=_as_f64(xs), y=_as_f64(ys), color=_norm_color(color),
                alpha=None if alpha is None else float(alpha), label=str(label),
                cells=0, cell_colors="", gid="")


def _mid_steps(x: Any, y: Any) -> Any:
    """Expand a line into matplotlib's `steps-mid` vertex sequence."""
    x_arr = _as_f64(x)
    y_arr = _as_f64(y)
    _check_same_length(x_arr, y_arr)
    if x_arr.size < 2:
        return x_arr, y_arr
    x_mid = (x_arr[:-1] + x_arr[1:]) / 2.0
    y_mid = (y_arr[:-1] + y_arr[1:]) / 2.0
    x_out = np.repeat(x_mid, 2)
    y_out = np.repeat(y_mid, 2)
    x_out[1::2] = x_arr[1:]
    y_out[1::2] = y_arr[:-1]
    return x_out, y_out


def _runs(x: Any, y1: Any, y2: Any, where: Any) -> Any:
    """Split the curve into contiguous runs where `where` is true."""
    if where is None:
        mask = np.ones(x.size, dtype=bool)
    else:
        mask = np.asarray(where, dtype=bool).ravel()
        if mask.size != x.size:
            raise ValueError("where must have one entry per point")
    runs = []
    start = None
    for i, on in enumerate(mask):
        if on and start is None:
            start = i
        elif not on and start is not None:
            runs.append((x[start:i], y1[start:i], y2[start:i]))
            start = None
    if start is not None:
        runs.append((x[start:], y1[start:], y2[start:]))
    return runs


def _fill(values: Any, n: int) -> Any:
    a = _as_f64(values)
    if a.size == 1:
        return np.full(n, float(a[0]))
    if a.size != n:
        raise ValueError(f"expected a scalar or {n} values, got {a.size}")
    return np.ascontiguousarray(a)


def _box_datasets(x: Any) -> list[Any]:
    """Split `boxplot`/`violinplot` input into one 1-D array per dataset."""
    if isinstance(x, np.ndarray):
        if x.ndim == 2:
            return [x[:, i].astype(np.float64) for i in range(x.shape[1])]
        return [_as_f64(x)]
    if isinstance(x, (list, tuple)):
        if len(x) == 0:
            return []
        if np.asarray(x[0]).ndim == 0:
            return [_as_f64(x)]
        return [_as_f64(v) for v in x]
    return [_as_f64(x)]


def _boxplot_stats(x: Any, whis: Any = 1.5, bootstrap: Any = None, labels: Any = None, autorange: Any = False) -> Any:
    """Matplotlib-compatible `cbook.boxplot_stats` for `Axes.bxp`."""
    groups = _box_datasets(x)
    if labels is None:
        names = [""] * len(groups)
    elif isinstance(labels, str):
        names = [labels] + [""] * (len(groups) - 1)
    else:
        names = [str(v) for v in labels]
    stats = []
    for index, raw in enumerate(groups):
        vals = _as_f64(raw)
        vals = vals[np.isfinite(vals)]
        if vals.size == 0:
            raise ValueError("boxplot datasets must not be empty")
        q1, med, q3 = (float(v) for v in np.percentile(vals, [25.0, 50.0, 75.0]))
        iqr = q3 - q1
        if autorange:
            lo, hi = float(vals.min()), float(vals.max())
        elif isinstance(whis, (tuple, list)):
            lo = float(np.percentile(vals, float(whis[0])))
            hi = float(np.percentile(vals, float(whis[1])))
        else:
            bound = 1.5 if whis is None else float(whis)
            low_bound, high_bound = q1 - bound * iqr, q3 + bound * iqr
            inside = vals[(vals >= low_bound) & (vals <= high_bound)]
            lo, hi = (float(inside.min()), float(inside.max())) if inside.size else (q1, q3)
        fliers = vals[(vals < lo) | (vals > hi)]
        stats.append(dict(
            label=names[index] if index < len(names) else "",
            mean=float(vals.mean()), iqr=float(iqr), q1=q1, med=med, q3=q3,
            whislo=lo, whishi=hi, fliers=[float(v) for v in fliers],
            cilo=None, cihi=None))
    return stats


def _palette_colours(palette: Any, count: int) -> Any:
    """`count` colours from a colour list or a named colormap, as hex."""
    if isinstance(palette, (list, tuple)):
        colours = []
        for item in palette:
            colour = _norm_color(item)
            if colour:
                colours.append(colour[:7])
        if colours:
            return [colours[index % len(colours)] for index in range(count)]
    cmap = get_cmap(palette)
    rows = np.atleast_2d(np.asarray(cmap(np.linspace(0.0, 1.0, count))))
    colours = []
    for row in rows:
        colour = _norm_color(tuple(float(channel) for channel in row))
        # Drop the alpha channel: every group is fully opaque.
        colours.append((colour or "#000000")[:7])
    return colours


def _bivariate_kde(x: Any, y: Any, points: Any = 100,
                   bw_method: Any = None) -> tuple[Any, Any, Any]:
    """Gaussian KDE of paired `(x, y)` values on a regular grid.

    The bandwidth follows Scott's or Silverman's rule, like `scipy.stats.gaussian_kde`:
    the covariance is scaled by the rule factor. A scalar `bw_method` scales the
    covariance by that factor; a callable returns the covariance factor.
    Returns `(gx, gy, density)` with `density` shaped `(len(gy), len(gx))`.
    """
    x, y = _as_f64(x), _as_f64(y)
    n = x.size
    if n < 2:
        raise ValueError("a KDE needs at least two points")
    if bw_method is None or bw_method == "scott":
        factor = n ** (-1.0 / 6.0)
    elif bw_method == "silverman":
        factor = (n / 4.0) ** (-1.0 / 6.0)
    elif callable(bw_method):
        factor = float(bw_method(np.vstack([x, y])))
    else:
        factor = float(bw_method)
    if not np.isfinite(factor) or factor <= 0.0:
        raise ValueError(f"bw_method must be positive and finite, got {bw_method!r}")
    cov = np.cov(np.vstack([x, y]), ddof=1) * factor * factor
    # A degenerate sample (all points on one line) has a singular covariance.
    # Give the empty direction a small variance so the density stays finite.
    scale = max(float(np.trace(cov)) / 2.0, 1e-12)
    cov = cov + np.eye(2) * (scale * 1e-10)
    inv = np.linalg.inv(cov)
    norm = 1.0 / (n * 2.0 * np.pi * np.sqrt(np.linalg.det(cov)))
    count = max(int(points), 2)
    xlo, xhi = float(x.min()), float(x.max())
    ylo, yhi = float(y.min()), float(y.max())
    if xhi <= xlo:
        xlo, xhi = xlo - 0.5, xhi + 0.5
    if yhi <= ylo:
        ylo, yhi = ylo - 0.5, yhi + 0.5
    gx = np.linspace(xlo, xhi, count)
    gy = np.linspace(ylo, yhi, count)
    mesh_x, mesh_y = np.meshgrid(gx, gy)
    dx = mesh_x.ravel()[:, None] - x[None, :]
    dy = mesh_y.ravel()[:, None] - y[None, :]
    exponent = (inv[0, 0] * dx * dx + 2.0 * inv[0, 1] * dx * dy
                + inv[1, 1] * dy * dy)
    density = np.exp(-0.5 * exponent).sum(axis=1) * norm
    return gx, gy, density.reshape(mesh_x.shape)


def _kde(values: Any, points: int = 100,
         bw_method: Any = None) -> tuple[Any, Any]:
    """Gaussian KDE on a regular grid, with Scott/Silverman or scalar bandwidth."""
    vals = _as_f64(values)
    vals = vals[np.isfinite(vals)]
    if vals.size == 0:
        raise ValueError("a KDE needs at least one finite value")
    n = vals.size
    std = float(vals.std(ddof=1)) if n > 1 else 0.0
    if bw_method is None or bw_method == "scott":
        factor = n ** (-1.0 / 5.0)
        bw = std * factor if std > 0.0 else 1.0
    elif bw_method == "silverman":
        factor = (n / 4.0) ** (-1.0 / 5.0)
        bw = std * factor if std > 0.0 else 1.0
    elif callable(bw_method):
        bw = float(bw_method(vals))
    else:
        bw = float(bw_method) * std if std > 0.0 else float(bw_method)
    if not np.isfinite(bw) or bw <= 0.0:
        bw = 1.0
    lo, hi = float(vals.min()), float(vals.max())
    if hi <= lo:
        lo, hi = lo - 1.0, hi + 1.0
    # Matplotlib evaluates the density between the data extremes only, so the
    # violin ends exactly at its extrema and the extremes bars sit on the tips.
    grid = np.linspace(lo, hi, max(int(points), 2))
    z = (grid[:, None] - vals[None, :]) / bw
    density = np.exp(-0.5 * z * z).sum(axis=1) / (n * bw * np.sqrt(2.0 * np.pi))
    return grid, density


def _cmap_colors(cmap: Any, values: Any) -> list[str]:
    """Map normalised values through any registered colormap to hex colours."""
    arr = _as_f64(values)
    clean = np.where(np.isfinite(arr), arr, 0.0)
    rgb = np.asarray(get_cmap(cmap)(clean, bytes=True))[:, :3]
    return [f"#{int(r):02x}{int(g):02x}{int(b):02x}" for r, g, b in rgb]


def _bar_colors(color: Any, n: int) -> list[Optional[str]]:
    """One colour per bar; a short list cycles, as Matplotlib's fill loop does."""
    if color is None:
        return []
    if isinstance(color, str) or _is_rgb(color):
        return [_norm_color(color)]
    array = np.asarray(color)
    if array.ndim == 2 and array.shape[1] in (3, 4):
        vals = [_norm_color(row) for row in array]
    else:
        vals = [_norm_color(v) for v in np.asarray(_as_list(color), dtype=object).ravel()]
    if not vals:
        return []
    return [vals[i % len(vals)] for i in range(n)]


def _sizes(s: Any, n: Any) -> Any:
    """Scatter marker sizes: one value when `s` is scalar, else `n` values."""
    if s is None:
        return np.array([36.0])
    a = np.asarray(s, dtype=np.float64)
    if a.ndim == 0:
        return np.array([max(float(a), 0.0)])
    a = a.ravel()
    if a.size != n:
        raise ValueError("s must be a scalar or have one value per point")
    return np.ascontiguousarray(np.clip(a, 0.0, None))


def _is_color_sequence(value: Any) -> Any:
    """A list of colour specs, e.g. `[cmap(0.2), cmap(0.4)]`."""
    if not isinstance(value, (list, tuple)) or not value:
        return False
    return all(isinstance(v, str) or _is_rgb(v) for v in value)


def _scatter_colors(c: Any, n: Any) -> Any:
    """Split `c` into (numeric values for cmap, explicit colour strings)."""
    if c is None:
        return None, []
    if isinstance(c, str) or _is_rgb(c):
        return None, [_norm_color(c)]
    if _is_color_sequence(c):
        seq = list(c)
        if len(seq) not in (1, n):
            raise ValueError("c must be a single colour or one colour per point")
        return None, [_norm_color(seq[i % len(seq)]) for i in range(n)]
    a = np.asarray(c)
    if a.dtype.kind in "fiu":
        v = _as_f64(a)
        if v.size == 1:
            v = np.full(n, float(v[0]))
        if v.size != n:
            raise ValueError("c must be a single value or have one value per point")
        return np.ascontiguousarray(v), []
    seq = list(a.ravel())
    if len(seq) == 1:
        seq = seq * n
    if len(seq) != n:
        raise ValueError("c must be a single colour or one colour per point")
    return None, [_norm_color(v) for v in seq]


def _mesh_args(args: Any) -> tuple[Any, Any, Any, bool]:
    if len(args) == 1:
        x = y = None
        z = args[0]
    elif len(args) == 3:
        x, y, z = args
    else:
        raise TypeError("pcolormesh expects Z or X, Y, Z")
    z = np.asarray(z, dtype=np.float64)
    if z.ndim != 2:
        raise ValueError("pcolormesh expects a 2-D Z array")
    rows, cols = z.shape
    if x is None:
        return np.arange(cols + 1.0), np.arange(rows + 1.0), z, True
    if _looks_like_dates(x):
        x = _date_to_num(x)
    if _looks_like_dates(y):
        y = _date_to_num(y)
    x = np.asarray(x, dtype=np.float64)
    y = np.asarray(y, dtype=np.float64)
    if x.ndim == 2 or y.ndim == 2:
        if x.ndim != 2 or y.ndim != 2 or x.shape != y.shape:
            raise ValueError("pcolormesh 2-D X and Y must have the same shape")
        if x.shape == (rows + 1, cols + 1) or x.shape == z.shape:
            if not (np.allclose(x, x[0:1, :]) and np.allclose(y, y[:, 0:1])):
                return (np.array([float(x.min()), float(x.max())]),
                        np.array([float(y.min()), float(y.max())]), z, True)
            x, y = x[0, :], y[:, 0]
        else:
            raise ValueError("2-D X and Y must match Z's shape or have one extra edge")
    x, y = x.ravel(), y.ravel()
    edges = x.size == cols + 1 and y.size == rows + 1
    if not edges and (x.size != cols or y.size != rows):
        raise ValueError("expected len(X) == Z.shape[1] and len(Y) == Z.shape[0], "
                         "or one extra edge per axis")
    if not edges and (x.size < 2 or y.size < 2):
        raise ValueError("pcolormesh needs at least two cells")
    return x, y, z, edges


def _err_pair(err: Any, n: Any, name: Any) -> Any:
    if err is None:
        z = np.zeros(n)
        return z, z.copy()
    if np.isscalar(err) or not np.iterable(err):
        v = np.full(n, abs(float(_as_f64(err)[0])))
        return v, v.copy()
    raw = np.asarray(err, dtype=object)
    a = (np.asarray([_as_f64(row) for row in err]) if raw.ndim == 2
         else _as_f64(err))
    if a.ndim == 0:
        v = np.full(n, abs(float(a)))
        return v, v.copy()
    if a.shape == (n,):
        v = np.ascontiguousarray(np.abs(a))
        return v, v.copy()
    if a.shape == (2, n):
        return (np.ascontiguousarray(np.abs(a[0])),
                np.ascontiguousarray(np.abs(a[1])))
    raise ValueError(f"{name} must be a scalar, a length-{n} array, or shape (2, {n})")


_LEVEL_STEPS = (0.1, 0.15, 0.2, 0.25, 0.3, 0.4, 0.5, 0.6, 0.8, 1.0,
                1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 15.0)


def _auto_levels(lo: float, hi: float) -> list[float]:
    """Default contour levels with Matplotlib's nice steps.

    Matplotlib picks levels with `MaxNLocator(8, min_n_ticks=1)` and keeps at
    most one step below and one above the data range.
    """
    span = hi - lo
    if not (span > 0.0) or not np.isfinite(span):
        return [lo, hi]
    offset = 0.0
    mean = 0.5 * (lo + hi)
    if mean and abs(mean) / span >= 100.0:
        offset = _math.copysign(10.0 ** (_math.log10(abs(mean)) // 1), mean)
        lo -= offset
        hi -= offset
    scale = 10.0 ** _math.floor(_math.log10(span / 8.0))
    raw = span / 8.0
    step = _LEVEL_STEPS[-1] * scale
    for candidate in _LEVEL_STEPS:
        if candidate * scale >= raw - 1e-12:
            step = candidate * scale
            break
    first = _math.floor(lo / step) * step
    count = int(_math.ceil((hi - first) / step - 1e-9)) + 1
    ticks = np.asarray([first + i * step for i in range(max(count, 1))])
    under = np.nonzero(ticks < lo - 1e-12)[0]
    over = np.nonzero(ticks > hi + 1e-12)[0]
    start = int(under[-1]) if under.size else 0
    stop = int(over[0]) + 1 if over.size else int(ticks.size)
    return [float(v + offset) for v in ticks[start:stop]]


def _levels(z: Any, levels: Any, allow_single: bool = False,
            locator: Any = None) -> Any:
    lo, hi = float(np.nanmin(z)), float(np.nanmax(z))
    if not hi > lo:
        hi = lo + 1.0
    if locator is not None and levels is None:
        values = _as_f64(locator.tick_values(lo, hi))
        values = values[np.isfinite(values)]
        if isinstance(locator, _LogLocator) and values.size:
            base = locator.base if locator.base > 1.0 else 10.0
            values = np.concatenate(([values[0] / base], values,
                                     [values[-1] * base]))
        if values.size >= (1 if allow_single else 2):
            return [float(v) for v in np.unique(values)]
    if levels is None:
        return _auto_levels(lo, hi)
    if isinstance(levels, (int, np.integer)):
        if levels < 2:
            raise ValueError("levels must be at least 2")
        return [float(v) for v in np.linspace(lo, hi, int(levels))]
    lv = np.atleast_1d(np.asarray(levels, dtype=np.float64)).ravel()
    if lv.size < (1 if allow_single else 2):
        raise ValueError("levels needs at least two entries")
    return [float(v) for v in np.sort(lv)]


def _colors(colors: Any) -> Any:
    if colors is None:
        return []
    if isinstance(colors, str) or _is_rgb(colors):
        return [_norm_color(colors)]
    return [_norm_color(c) for c in colors]


def _is_triangulation(value: Any) -> Any:
    return all(hasattr(value, name) for name in ("x", "y", "triangles", "mask"))


def _tri_args(args: Any) -> tuple[Any, Any, Any]:
    """Resolve (triangulation, z, remaining) from tripcolor-style arguments."""
    if not args:
        raise TypeError("expected a triangulation or x, y arrays")
    if _is_triangulation(args[0]):
        triangulation = args[0]
        rest = list(args[1:])
    elif len(args) >= 3 and np.asarray(args[2]).ndim == 2:
        x, y, triangles = args[:3]
        triangulation = tri.Triangulation(x, y, triangles)
        rest = list(args[3:])
    else:
        if len(args) < 2:
            raise TypeError("expected x and y coordinates")
        x, y = args[:2]
        triangulation = tri.Triangulation(x, y)
        rest = list(args[2:])
    z = rest.pop(0) if rest else None
    return triangulation, z, rest


def _tri_field(triangulation: Any, z: Any, resolution: int = 100
               ) -> tuple[Any, Any, Any]:
    """Sample a triangular field on a rectilinear grid for the contour path."""
    values = _as_f64(z)
    if values.size != len(triangulation.x):
        raise ValueError("z must have one value per triangulation point")
    xi = np.linspace(float(np.min(triangulation.x)),
                     float(np.max(triangulation.x)), resolution)
    yi = np.linspace(float(np.min(triangulation.y)),
                     float(np.max(triangulation.y)), resolution)
    gx, gy = np.meshgrid(xi, yi)
    zi = tri.LinearTriInterpolator(triangulation, values)(gx, gy)
    return xi, yi, zi


def _contour_args(args: Any, levels: Any) -> tuple[Any, Any, Any, Any]:
    if args and isinstance(args[0], ContourSet):
        # `contour(cs, ...)` re-contours an existing set at new levels.
        if levels is None and len(args) > 1:
            levels = args[1]
        entry = args[0]._e
        return entry["x"], entry["y"], entry["z"], levels
    if len(args) == 1:
        (z,) = args
        x = y = None
    elif len(args) == 2:
        z, levels = args
        x = y = None
    elif len(args) == 3:
        x, y, z = args
    elif len(args) == 4:
        x, y, z, levels = args
    else:
        raise TypeError("contour expects Z or X, Y, Z, optionally followed by levels")
    z = np.ma.asarray(z, dtype=np.float64)
    if z.ndim != 2:
        raise ValueError("contour expects a 2-D Z array")
    rows, cols = z.shape
    if x is None:
        x, y = np.arange(cols, dtype=np.float64), np.arange(rows, dtype=np.float64)
    if _looks_like_dates(x):
        x = _date_to_num(x)
    if _looks_like_dates(y):
        y = _date_to_num(y)
    x = np.asarray(x, dtype=np.float64)
    y = np.asarray(y, dtype=np.float64)
    if x.ndim == 2 or y.ndim == 2:
        if x.shape != z.shape or y.shape != z.shape:
            raise ValueError("2-D X and Y must match Z's shape")
        # Keep the 1-D coordinates when the grid is rectilinear. `meshgrid`
        # puts x along columns, while `mgrid` puts it along rows.
        if np.allclose(x, x[0:1, :]) and np.allclose(y, y[:, 0:1]):
            x, y = x[0, :], y[:, 0]
        elif np.allclose(x, x[:, 0:1]) and np.allclose(y, y[0:1, :]):
            x, y, z = y[0, :], x[:, 0], z.T
        else:
            raise NotImplementedError("only rectilinear X/Y grids are supported")
    x, y = x.ravel(), y.ravel()
    if x.size != cols or y.size != rows:
        raise ValueError("expected len(X) == Z.shape[1] and len(Y) == Z.shape[0]")
    # Masked cells stay blank: the renderer skips cells with a non-finite
    # corner, as Matplotlib skips masked quads.
    z = np.ma.filled(z, np.nan)
    return (np.ascontiguousarray(x), np.ascontiguousarray(y),
            np.ascontiguousarray(z), levels)


def _contour_segments(x: Any, y: Any, z: Any, level: Any) -> Any:
    """Marching-squares iso-line segments for one level on a rectilinear grid."""
    segments = []
    rows, cols = z.shape
    for i in range(rows - 1):
        for j in range(cols - 1):
            values = (z[i, j], z[i, j + 1], z[i + 1, j + 1], z[i + 1, j])
            if not all(_math.isfinite(float(v)) for v in values):
                continue
            corners = ((x[j], y[i]), (x[j + 1], y[i]),
                       (x[j + 1], y[i + 1]), (x[j], y[i + 1]))
            crossings = []
            for k in range(4):
                a, b = values[k], values[(k + 1) % 4]
                if (a < level <= b) or (b < level <= a):
                    t = (level - a) / (b - a)
                    (xa, ya), (xb, yb) = corners[k], corners[(k + 1) % 4]
                    crossings.append((xa + t * (xb - xa), ya + t * (yb - ya)))
            if len(crossings) == 2:
                segments.append((crossings[0], crossings[1]))
            elif len(crossings) == 4:
                segments.extend([(crossings[0], crossings[1]),
                                 (crossings[2], crossings[3])])
    return segments


def _contour_label_text(level: Any, fmt: Any) -> Any:
    if callable(fmt):
        return str(fmt(level))
    if isinstance(fmt, dict):
        return str(fmt.get(level, f"{level:g}"))
    if fmt is None:
        magnitude = abs(level)
        text = (f"{level:g}" if magnitude >= 1000.0 or 0.0 < magnitude < 1e-3
                else f"{level:.3f}".rstrip("0").rstrip("."))
        return text.replace("-", "\u2212")
    return str(fmt % level)


def _contour_label_colour(entry: Any, index: Any, level: Any) -> Any:
    """The colour the renderer uses for this level's line."""
    colours = entry.get("colors") or []
    if colours:
        return _norm_color(colours[index % len(colours)])
    levels = entry["levels"]
    lo, hi = float(levels[0]), float(levels[-1])
    t = (level - lo) / (hi - lo) if hi > lo else 0.5
    rgb = _as_f64(get_cmap(entry.get("cmap"))(t))[:3]
    return "#{:02x}{:02x}{:02x}".format(*tuple(int(round(float(v) * 255)) for v in rgb))


def _point_segment_distance(px: Any, py: Any, xa: Any, ya: Any, xb: Any, yb: Any) -> Any:
    """Shortest distance from a point to a line segment."""
    dx, dy = xb - xa, yb - ya
    length = dx * dx + dy * dy
    if length == 0.0:
        return _math.hypot(px - xa, py - ya)
    t = max(0.0, min(1.0, ((px - xa) * dx + (py - ya) * dy) / length))
    return _math.hypot(px - (xa + t * dx), py - (ya + t * dy))


def _path_subpaths(vertices: Any, codes: Any) -> Any:
    """Split a compound path into rings, dropping CLOSEPOLY placeholders."""
    verts = np.asarray(vertices, dtype=float).reshape(-1, 2)
    if codes is None:
        return [verts] if len(verts) else []
    codes = np.asarray(codes).ravel()
    if codes.size != len(verts):
        return [verts] if len(verts) else []
    starts = [i for i, code in enumerate(codes) if code == Path.MOVETO]
    if not starts:
        return [verts] if len(verts) else []
    starts.append(len(verts))
    out = []
    for start, stop in zip(starts, starts[1:]):
        ring, ring_codes = verts[start:stop], codes[start:stop]
        if (ring_codes.size and ring_codes[-1] == Path.CLOSEPOLY
                and len(ring) > 2):
            ring = ring[:-1]
        if len(ring) >= 2:
            out.append(ring)
    return out


def _polygon_area_sign(points: Any) -> Any:
    """Winding direction of a ring, used to spot holes in filled contours."""
    pts = np.asarray(points, dtype=float).reshape(-1, 2)
    if len(pts) < 3:
        return 1.0
    area = 0.5 * np.sum(pts[:, 0] * np.roll(pts[:, 1], -1)
                        - np.roll(pts[:, 0], -1) * pts[:, 1])
    return 1.0 if area >= 0.0 else -1.0


def _column(values: Any, data: Any, numeric: bool = True) -> Optional[np.ndarray]:
    """Resolve one data column, or None when no data was given.

    `numeric=False` keeps the values as given, for text labels such as `hue`.
    """
    if values is None:
        return None
    if isinstance(values, str):
        if data is None:
            raise ValueError(
                f"cannot resolve the column {values!r} without data")
        values = data[values]
    return _as_f64(values) if numeric else np.asarray(values).ravel()


def _linear_fit(x: Any, y: Any) -> tuple[float, float]:
    """Ordinary least-squares slope and intercept."""
    x, y = _as_f64(x), _as_f64(y)
    sxx = float(((x - x.mean()) ** 2).sum())
    if sxx <= 0.0:
        return 0.0, float(y.mean())
    slope = float(((x - x.mean()) * (y - y.mean())).sum() / sxx)
    return slope, float(y.mean() - slope * x.mean())


def _mean_ci(x: Any, y: Any, xs: Any, level: Any) -> Any:
    """Half-width of the confidence band of the fitted mean at `xs`."""
    confidence = float(level)
    if not 0.0 < confidence < 100.0:
        raise ValueError(f"ci must be between 0 and 100, got {level!r}")
    x, y = _as_f64(x), _as_f64(y)
    n = x.size
    slope, intercept = _linear_fit(x, y)
    if n <= 2:
        return np.zeros_like(xs)
    residual = y - (intercept + slope * x)
    sxx = float(((x - x.mean()) ** 2).sum())
    if sxx <= 0.0:
        return np.zeros_like(xs)
    variance = float((residual ** 2).sum()) / (n - 2)
    se = np.sqrt(variance * (1.0 / n + (xs - x.mean()) ** 2 / sxx))
    z = NormalDist().inv_cdf(0.5 + confidence / 200.0)
    return z * se


# Bound by `_plotting` once every module is imported: importing
# these at module scope would create cycles between the modules.
if TYPE_CHECKING:
    from ._images import ContourSet
    from ._ticker import _LogLocator

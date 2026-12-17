"""Joint plots: a main axes with top and right marginal axes."""
from statistics import NormalDist
from typing import Any, Optional

import numpy as np

from ._helpers import _as_f64, _norm_color, get_cmap
from ._plot_helpers import _group_name, _hue_groups, _kde

# Kinds the joint axes can draw.
_KINDS = ("scatter", "hist", "kde", "reg", "hex")
_MARGINAL_KINDS = ("hist", "kde")
# Gap between the reserved legend room and the figure edge, in figure fraction.
_ROOM_GAP = 0.03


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


def _span(name: Any, value: Any) -> Optional[Any]:
    """A `(low, high)` limit pair, sorted as `set_xlim` would store it."""
    if value is None:
        return None
    values = _as_f64(value)
    if values.size != 2:
        raise ValueError(f"{name} needs two values, got {value!r}")
    lo, hi = sorted(float(v) for v in values)
    return (lo, hi)


def _palette_colours(palette: Any, count: int) -> Any:
    """`count` colours spread evenly across a named colormap, as hex."""
    cmap = get_cmap(palette)
    rows = np.atleast_2d(np.asarray(cmap(np.linspace(0.0, 1.0, count))))
    colours = []
    for row in rows:
        colour = _norm_color(tuple(float(channel) for channel in row))
        # Drop the alpha channel: every group is fully opaque.
        colours.append((colour or "#000000")[:7])
    return colours


def _check_kind(kind: Any, allowed: Any = _KINDS) -> Any:
    if kind not in allowed:
        raise ValueError(
            f"{kind!r} is not a valid value for kind. Supported values are "
            + ", ".join(repr(name) for name in allowed))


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


def _marginal_kde(ax: Any, values: Any, vertical: Any, **kwargs: Any) -> None:
    """Density curve of `values` along the marginal's data axis."""
    points, density = _kde(values, points=kwargs.pop("points", 200),
                           bw_method=kwargs.pop("bw_method", None))
    x, y = (density, points) if vertical else (points, density)
    ax.plot(x, y, **kwargs)
    # The curve rises from a zero baseline, like the histogram bars.
    if vertical:
        ax.set_xlim(0, None)
    else:
        ax.set_ylim(0, None)


class JointGrid:
    """A main axes plus top and right marginals that share its limits.

    The joint axes sits on the lower left, its x marginal above it and its y
    marginal to the right. `sharex`/`sharey` join the marginals to the joint
    axes, so every panel shows the same data limits, and an explicit
    `set_xlim`/`set_ylim` on any panel moves all of them.

    The marginals draw histogram bars (`kind="hist"`) or density curves built
    from `_kde` (`kind="kde"`). They take their tick positions from the joint
    axes, so their grid lines up with it. The marginals read those ticks on
    every draw, so changing the joint's limits or ticks keeps the grid lined
    up (`set_tick_grid()` is no longer needed for that).

    A fixed aspect on the joint axes (for example `set_aspect("equal")`)
    shrinks its drawing box around the centre of its rectangle, so the box no
    longer spans the full marginal range. Every panel still draws.

    A `hue` column splits the points by group: each group takes the next
    colour of the axes cycle, or a colour of the `palette` colormap, and gets
    one legend entry in the room.

    The empty cell above the right marginal is the room reserved for a
    figure-level legend, `ax_legend`. It draws no frame or ticks, so a legend
    drawn into it stays clear of the data panels: add a labelled artist to it
    and call `ax_legend.legend()`. The room is as wide as the figure allows and
    as tall as the top marginal, so keep the legend compact.
    """

    def __init__(self, x: Any = None, y: Any = None, data: Any = None, *,
                 fig: Any = None, height: Any = 6.0, ratio: Any = 4.0,
                 space: Any = 0.2, xlim: Any = None, ylim: Any = None,
                 marginal_ticks: Any = False, hue: Any = None,
                 palette: Any = None) -> None:
        self.x = _column(x, data)
        self.y = _column(y, data)
        self.hue = _column(hue, data, numeric=False)
        if palette is not None and self.hue is None:
            raise ValueError("palette needs hue: the colours label the groups")
        self.palette = palette
        if self.x is not None and self.y is not None:
            if self.x.size != self.y.size:
                raise ValueError("x and y must have the same length")
            if self.hue is not None and self.hue.size != self.x.size:
                raise ValueError("hue must have one value per point")
            # Paired points only: a missing value in either column drops the
            # whole point, as jointplot's default `dropna=True` does.
            keep = np.isfinite(self.x) & np.isfinite(self.y)
            self.x, self.y = self.x[keep], self.y[keep]
            if self.hue is not None:
                self.hue = self.hue[keep]
        ratio, space, height = float(ratio), float(space), float(height)
        # The joint's share sizes the figure, so it needs the guard before the
        # division; `space` and `height` are checked by GridSpec and Figure.
        if not (np.isfinite(ratio) and ratio > 0.0):
            raise ValueError(f"ratio must be positive and finite, got {ratio!r}")
        if fig is None:
            from ._pyplot import figure
            fig = figure(figsize=(height * (1.0 + space / ratio), height))
        self.figure = fig
        # One grid cell per panel: the joint keeps `ratio` times the marginal
        # thickness and `space` is the gap between them.
        gs = fig.add_gridspec(2, 2, left=0.16, right=0.94, bottom=0.16, top=0.92,
                              width_ratios=(ratio, 1.0),
                              height_ratios=(1.0, ratio),
                              wspace=space, hspace=space)
        self.ax_marg_x = fig.add_subplot(gs[0, 0])
        self.ax_joint = fig.add_subplot(gs[1, 0])
        self.ax_marg_y = fig.add_subplot(gs[1, 1])
        # The cell above the right marginal takes no data: keep it as the
        # reserved room for a figure-level legend. The right marginal's tick
        # labels are hidden, so the room can reach into that margin: the wider
        # room fits a group name that the cell on its own would have to wrap.
        self.ax_legend = fig.add_subplot(gs[0, 1])
        self.ax_legend.set_axis_off()
        room = np.asarray(self.ax_legend.get_position().bounds, dtype=float)
        room = (room[0], room[1], max(0.0, 1.0 - _ROOM_GAP - room[0]), room[3])
        self.ax_legend.set_position(room)
        fig.sca(self.ax_joint)
        # The renderer reserves a fixed band for tick labels inside each panel,
        # which leaves a thin marginal almost no plotting area. Place every axes
        # box on its cell instead: the label bands then fall into the margins
        # and gaps, and the joint shares its exact x/y span with the marginals.
        for ax in (self.ax_joint, self.ax_marg_x, self.ax_marg_y):
            ax.set_position(ax.get_position().bounds)
        self.ax_marg_x.sharex(self.ax_joint)
        self.ax_marg_y.sharey(self.ax_joint)
        self._layer_marginals(marginal_ticks)
        if isinstance(x, str) or isinstance(y, str):
            self.set_axis_labels(x if isinstance(x, str) else "",
                                 y if isinstance(y, str) else "")
        self._xlim = _span("xlim", xlim)
        self._ylim = _span("ylim", ylim)
        self._apply_limits()

    def _layer_marginals(self, ticks: Any) -> None:
        """Hide the labels a marginal would repeat from the joint axes."""
        self.ax_marg_x.hide_xticklabels = not ticks
        self.ax_marg_x.hide_yticklabels = True
        self.ax_marg_y.hide_xticklabels = True
        self.ax_marg_y.hide_yticklabels = not ticks
        self.set_tick_grid()

    def _apply_limits(self) -> None:
        if self._xlim is not None:
            self.ax_joint.set_xlim(*self._xlim)
        if self._ylim is not None:
            self.ax_joint.set_ylim(*self._ylim)

    def plot_joint(self, kind: Any = "scatter", **kwargs: Any) -> Any:
        """Draw the joint axes.

        `kind='scatter'` draws points, `kind='hist'` a 2-D histogram,
        `kind='hex'` hexagonal bins, `kind='kde'` bivariate density contours
        (pass `fill=True` to fill them) and `kind='reg'` a scatter with an
        ordinary least-squares line and an optional confidence band (`ci=`,
        default 95; `ci=None` hides the band).

        With a `hue` column, the points are split by its values: each group
        takes the next colour of the axes cycle and gets one legend entry in
        the reserved room. A point whose hue is missing is left out of the
        split. Only `kind='scatter'` takes a hue.
        """
        _check_kind(kind)
        if self.x is None or self.y is None:
            raise ValueError("plot_joint needs both x and y data")
        if self.hue is not None and kind != "scatter":
            raise ValueError("hue works with kind='scatter' only")
        if kind == "scatter":
            if self.hue is None:
                self.ax_joint.scatter(self.x, self.y, **kwargs)
            else:
                self._plot_hue_groups(kwargs)
        elif kind == "hist":
            self.ax_joint.hist2d(self.x, self.y, **kwargs)
        elif kind == "hex":
            self.ax_joint.hexbin(self.x, self.y, **kwargs)
        elif kind == "kde":
            self._plot_joint_kde(kwargs)
        else:
            self._plot_joint_reg(kwargs)
        self._apply_limits()
        return self.ax_joint

    def _plot_joint_kde(self, kwargs: Any) -> None:
        """Bivariate density contours on the joint axes."""
        options = dict(kwargs)
        fill = bool(options.pop("fill", False))
        points = options.pop("points", 100)
        bw_method = options.pop("bw_method", None)
        levels = options.pop("levels", 10)
        gx, gy, density = _bivariate_kde(self.x, self.y, points=points,
                                         bw_method=bw_method)
        if "colors" not in options and "cmap" not in options:
            options.setdefault("color", self.ax_joint._next_color())
        draw = self.ax_joint.contourf if fill else self.ax_joint.contour
        draw(gx, gy, density, levels=levels, **options)

    def _plot_joint_reg(self, kwargs: Any) -> None:
        """Scatter with an OLS fit line and its confidence band."""
        options = dict(kwargs)
        color = options.pop("color", options.pop("c", None))
        ci = options.pop("ci", 95)
        scatter_kws = dict(options.pop("scatter_kws", None) or {})
        line_kws = dict(options.pop("line_kws", None) or {})
        if color is None:
            color = self.ax_joint._next_color()
        label = options.pop("label", None)
        scatter_options = {**options, **scatter_kws}
        scatter_options.setdefault("c", color)
        self.ax_joint.scatter(self.x, self.y, **scatter_options)
        slope, intercept = _linear_fit(self.x, self.y)
        xlo, xhi = float(self.x.min()), float(self.x.max())
        if xhi <= xlo:
            xlo, xhi = xlo - 0.5, xhi + 0.5
        xs = np.linspace(xlo, xhi, 100)
        ys = intercept + slope * xs
        if ci not in (None, 0, False):
            half = _mean_ci(self.x, self.y, xs, ci)
            self.ax_joint.fill_between(xs, ys - half, ys + half,
                                       color=color, alpha=0.25)
        line_options = dict(line_kws)
        line_options.setdefault("color", color)
        if label is not None:
            line_options.setdefault("label", label)
        self.ax_joint.plot(xs, ys, **line_options)

    def _plot_hue_groups(self, kwargs: Any) -> None:
        """Draw one scatter per hue group and label each in the reserved room."""
        groups = _hue_groups(self.hue)
        if not groups:
            raise ValueError("hue has no value to group by")
        # An explicit colour would give every group the same mark, so it is
        # not applied; the cycle colour is what tells the groups apart. The
        # group name is the label, not whatever the caller passed.
        kwargs.pop("c", None)
        kwargs.pop("label", None)
        marker = str(kwargs.get("marker", "o"))
        colours = self._group_colours(len(groups))
        entries = []
        for (key, mask), colour in zip(groups, colours):
            entries.append((_group_name(key), colour))
            self.ax_joint.scatter(self.x[mask], self.y[mask], c=colour,
                                  label=_group_name(key), **kwargs)
        for name, colour in entries:
            self.ax_legend.plot([], [], linestyle="none", marker=marker,
                                color=colour, label=name)
        self.ax_legend.legend(loc="upper left")
        return None

    def plot_marginals(self, kind: Any = "hist", **kwargs: Any) -> Any:
        """Draw the marginal axes: `kind='hist'` bars or `kind='kde'` curves.

        `points` and `bw_method` tune the KDE; the rest goes to the plot call.
        """
        _check_kind(kind, _MARGINAL_KINDS)
        if kind == "hist":
            if self.x is not None:
                self.ax_marg_x.hist(self.x, **kwargs)
            if self.y is not None:
                self.ax_marg_y.hist(self.y, orientation="horizontal", **kwargs)
        else:
            if self.x is not None:
                _marginal_kde(self.ax_marg_x, self.x, False, **kwargs)
            if self.y is not None:
                _marginal_kde(self.ax_marg_y, self.y, True, **kwargs)
        return self.ax_marg_x, self.ax_marg_y

    def set_tick_grid(self) -> "JointGrid":
        """Link the marginal ticks to the joint's, so the grid lines line up.

        The marginals read the joint's ticks on every draw, so a later
        `set_xlim`, `set_ylim` or `set_xticks` on the joint keeps them lined up
        without another call. This method only re-links them and is safe to
        call at any time.
        """
        self.ax_marg_x._xtick_source = self.ax_joint
        self.ax_marg_y._ytick_source = self.ax_joint
        return self

    def _group_colours(self, count: int) -> Any:
        """One colour per hue group: from `palette`, else the axes cycle."""
        if self.palette is not None:
            return _palette_colours(self.palette, count)
        return [self.ax_joint._next_color(patch=True) for _ in range(count)]

    def set_axis_labels(self, xlabel: Any = "", ylabel: Any = "") -> "JointGrid":
        """Label the joint axes; the marginals borrow their data axis."""
        self.ax_joint.set_xlabel(xlabel)
        self.ax_joint.set_ylabel(ylabel)
        return self

    def savefig(self, *args: Any, **kwargs: Any) -> Any:
        """Write the joint figure, as `Figure.savefig`."""
        return self.figure.savefig(*args, **kwargs)


def jointplot(x: Any, y: Any, data: Any = None, kind: Any = "scatter", *,
              marginal_kind: Any = "hist", height: Any = 6.0, ratio: Any = 4.0,
              space: Any = 0.2, xlim: Any = None, ylim: Any = None,
              marginal_ticks: Any = False, hue: Any = None,
              palette: Any = None, joint_kws: Any = None,
              marginal_kws: Any = None, **kwargs: Any) -> JointGrid:
    """Draw a joint plot: a main axes plus top and right marginals.

    `kind='scatter'` draws points, `kind='hist'` a 2-D histogram, `kind='hex'`
    hexagonal bins, `kind='kde'` bivariate density contours (`joint_kws={"fill":
    True}` fills them) and `kind='reg'` a scatter with an OLS fit line and
    confidence band. `marginal_kind='hist'` draws marginal histograms and
    `marginal_kind='kde'` density curves. Column names given as strings are
    read from `data` and used as axis labels.

    `hue` splits the points by one more column: each group takes the next
    colour of the axes cycle and gets one legend entry in the reserved room.
    `palette` names a colormap instead, and its colours are spread evenly over
    the groups. The marginals still show every point, pooled.
    """
    _check_kind(kind)
    _check_kind(marginal_kind, _MARGINAL_KINDS)
    grid = JointGrid(x, y, data, height=height, ratio=ratio, space=space,
                     xlim=xlim, ylim=ylim, marginal_ticks=marginal_ticks,
                     hue=hue, palette=palette, **kwargs)
    grid.plot_joint(kind, **dict(joint_kws or {}))
    grid.plot_marginals(marginal_kind, **dict(marginal_kws or {}))
    return grid

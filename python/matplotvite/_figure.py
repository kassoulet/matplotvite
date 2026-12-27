"""Figure, subfigures and the figure-level artists."""
import hashlib as _hashlib
import math as _math
import os
import time as _time
from typing import TYPE_CHECKING, Any, Optional
from warnings import warn

import numpy as np

from ._artists import Patch, Rectangle, _Callbacks, _Canvas, _LayoutEngine, _SubplotPars
from ._axes import Axes
from ._containers import (
    _call,
    _family_override,
    _font_family,
    _font_size,
    _LegendHandle,
)
from ._core import (
    render as _render,
)
from ._core import (
    set_render_profile as _set_render_profile,
)
from ._core import (
    take_render_profile as _take_render_profile,
)
from ._helpers import (
    _COMPRESSIONS,
    _FIGURE_KWARGS,
    _LEGEND_KWARGS,
    _MAX_CANVAS_AREA,
    _MAX_CANVAS_DIM,
    _MAX_FIGIMAGE_BYTES,
    _MAX_FIGIMAGE_DIM,
    _MAX_FIGIMAGE_PIXELS,
    DPI,
    _apply_axes_options,
    _Bbox,
    _check_kwargs,
    _cmap_name,
    _CoordTransform,
    _deprecated,
    _FigureImage,
    _ignored,
    _mathtext,
    _noop_method,
    _norm_color,
    _normalize_legend_loc,
    _output_format,
    _share_axes,
    _text_props,
    _TextArt,
    _Transform,
    _validate_dimension,
    _validate_figsize,
    _validate_grid_shape,
    _validate_savefig_mapping,
)
from ._images import (
    Colorbar,
    ContourSet,
    GridSpec,
    SubplotSpec,
    _colorbar_axes_bounds,
    _resolve_colorbar_extendfrac,
)
from ._plot_helpers import (
    _as_f64,
    _as_image,
    _figimage_payload_estimate,
    _hash_value,
    _panel_cache_key,
)

# Opt-in stage timing for `tools/benchmark_profile.py`. Profiling stays off by
# default, so a normal savefig pays one boolean check.
_PROFILE = False
_last_save_stages: Optional[dict[str, float]] = None


def _set_profiling(enabled: bool) -> None:  # noqa: V103 (used by tools/benchmark_profile.py)
    """Turn savefig stage timing on or off, in Python and in the Rust renderer."""
    global _PROFILE
    _PROFILE = bool(enabled)
    _set_render_profile(_PROFILE)


def _take_save_stages() -> Optional[dict[str, float]]:  # noqa: V103 (used by tools/benchmark_profile.py)
    """Stage timings (ms) from the last savefig while profiling is on."""
    global _last_save_stages
    stages, _last_save_stages = _last_save_stages, None
    return stages


def _with_ratios(gridspec_kw: Any, width_ratios: Any, height_ratios: Any) -> dict[str, Any]:
    """Fold `subplots(width_ratios=, height_ratios=)` into `gridspec_kw`, as Matplotlib does."""
    gridspec_kw = dict(gridspec_kw or {})
    for name, value in (("width_ratios", width_ratios), ("height_ratios", height_ratios)):
        if value is not None:
            if name in gridspec_kw:
                raise ValueError(f"'{name}' must not be defined both as parameter "
                                 f"and as key in 'gridspec_kw'")
            gridspec_kw[name] = value
    return gridspec_kw

class Figure:
    """A figure holding one or more axes plus figure-level artists."""
    def __init__(self, figsize: Any = None, dpi: Any = None,
                 facecolor: Any = None, edgecolor: Any = None, *, linewidth: Any = 0.0,
                 frameon: Any = None, subplotpars: Any = None, tight_layout: Any = None,
                 constrained_layout: Any = None, layout: Any = None, **kwargs: Any) -> None:
        _check_kwargs(kwargs, "Figure", _FIGURE_KWARGS)
        for name, value in (("frameon", frameon), ("subplotpars", subplotpars)):
            if value is not None:
                _ignored(f"Figure({name}=...)")
        if figsize is None:
            figsize = rcParams.get("figure.figsize", (6.4, 4.8))
        self.figsize = _validate_figsize(figsize)
        self.number: Optional[int] = None
        self.grid: tuple[int, int] = (1, 1)
        self.axes: list[Any] = []
        self._cur: Any = None
        self._colorbar: Any = None
        self.dpi = _validate_dimension(
            dpi if dpi is not None else rcParams.get("figure.dpi", DPI), "dpi"
        )
        self.facecolor = _norm_color(
            facecolor if facecolor is not None else rcParams.get("figure.facecolor"))
        self.edgecolor = _norm_color(edgecolor)
        self._linewidth = 0.0
        self._suptitle: Any = None
        self._supxlabel = ""
        self._supylabel = ""
        self._figure_texts: list[Any] = []
        self._figure_images: list[Any] = []
        self._figure_legend: Any = None
        self._subfigure_titles: dict[Any, float] = {}
        self.artists: list[Any] = []
        self.patches: list[Any] = []
        self._render_cache: Any = None
        self.transFigure = _CoordTransform("figure")
        self.transSubfigure = self.transFigure
        self.canvas = _Canvas(self)
        self.layout_engine = _LayoutEngine()
        if layout is None:
            if tight_layout:
                layout = "tight"
            elif constrained_layout or rcParams.get("figure.constrained_layout.use", False):
                layout = "constrained"
        if layout is not None:
            self.layout_engine = _LayoutEngine(layout)
        self.set_linewidth(linewidth)
        self.subplotpars = _SubplotPars()
        self.patch = Rectangle((0, 0), 1, 1, transform=self.transFigure,
                               facecolor=self.get_facecolor())
        self._gridspec: Any = None
        self._subplot_params: dict[str, float] = {}
        self._label = ""
        self.callbacks = _Callbacks()

    def suptitle(self, t: Any, x: Any = 0.5, y: Any = 0.98, fontsize: Any = None, **kwargs: Any) -> Any:
        """Draw a figure-level title above the panel grid."""
        size = _font_size(fontsize, rcParams.get("figure.titlesize", 12.0))
        family = _family_override(kwargs)
        self._suptitle = dict(text=_mathtext(t, family), raw=str(t), size=size,
                              x=float(x), y=float(y), family=family)
        return None

    def supxlabel(self, t: Any, x: Any = 0.5, y: Any = 0.01, fontsize: Any = None, **kwargs: Any) -> Any:
        """Draw a figure-level x label below the panel grid."""
        self._supxlabel = str(t)
        kwargs.setdefault("ha", "center")
        kwargs.setdefault("va", "bottom")
        return self.text(x, y, t, fontsize=fontsize, **kwargs)

    def supylabel(self, t: Any, x: Any = 0.02, y: Any = 0.5, fontsize: Any = None, **kwargs: Any) -> Any:
        """Draw a figure-level y label left of the panel grid."""
        self._supylabel = str(t)
        kwargs.setdefault("ha", "center")
        kwargs.setdefault("va", "bottom")
        kwargs.setdefault("rotation", 90)
        return self.text(x, y, t, fontsize=fontsize, **kwargs)

    align_xlabels = _noop_method("align_xlabels", 'self, axs=None')
    align_ylabels = _noop_method("align_ylabels", 'self, axs=None')
    align_titles = _noop_method("align_titles", 'self, axs=None')
    align_labels = _noop_method("align_labels", 'self, axs=None')

    def text(self, x: Any, y: Any, s: Any, fontdict: Any = None, **kwargs: Any) -> Any:
        """Figure-fraction text, drawn above every panel so nothing clips it."""
        transform, fontsize, colour, ha, va, bbox, rotation, family = _text_props(
            fontdict, kwargs)
        if ha not in ("left", "center", "right"):
            raise ValueError(f"unsupported ha: {ha!r}")
        if va == "center_baseline":
            va = "center"
        if va not in ("baseline", "bottom", "center", "top"):
            raise ValueError(f"unsupported va: {va!r}")
        size = _font_size(fontsize, rcParams.get("font.size", 10.0))
        colour = colour if colour is not None else rcParams.get("text.color", "black")
        values = _as_f64((x, y))
        if getattr(transform, "kind", None) == "identity":
            # `IdentityTransform` addresses the figure in pixels from the
            # lower-left; the renderer stores figure-fraction positions.
            width = self.figsize[0] * self.get_dpi()
            height = self.figsize[1] * self.get_dpi()
            values = (values[0] / width, values[1] / height)
        self._figure_texts.append((float(values[0]), float(values[1]), _mathtext(s, family),
                                   _norm_color(colour), size, ha, va, bbox, rotation,
                                   family, (0.0, 0.0)))
        return _TextArt()

    def add_subplot(self, nrows: Any = 1, ncols: Any = 1, index: Any = 1, **kwargs: Any) -> Any:
        """index is 1-based, row-major (matplotlib convention); a `SubplotSpec`
        may be passed instead to place the axes on an irregular grid."""
        axes_class = kwargs.pop("axes_class", None)
        projection = kwargs.pop("projection", None)
        polar = bool(kwargs.pop("polar", False))
        if projection is not None:
            axes_class = _get_projection_class(projection)
        elif polar:
            axes_class = PolarAxes
        elif axes_class is None:
            axes_class = Axes
        grid_helper = kwargs.pop("grid_helper", None)
        options = dict(kwargs)
        if isinstance(nrows, SubplotSpec):
            return self._add_spec(nrows, axes_class=axes_class,
                                  grid_helper=grid_helper, **options)
        if isinstance(nrows, int) and 111 <= nrows <= 999 and ncols == 1 and index == 1:
            # `subplot(121)` is shorthand for `subplot(1, 2, 1)`.
            nrows, remainder = divmod(nrows, 100)
            ncols, index = divmod(remainder, 10)
        nrows, ncols = _validate_grid_shape(nrows, ncols)
        changed = (nrows, ncols) != self.grid
        if changed:
            old_rows, old_cols = self.grid
            for existing in self.axes:
                if existing._pos_override is None:
                    row, col = divmod(existing.pos, old_cols)
                    existing._pos_override = GridSpec(
                        old_rows, old_cols, figure=self,
                        **self._subplot_params)._bounds((row, row), (col, col))
                    existing._bounds_are_axes = False
            self.grid = (nrows, ncols)
        mixed = bool(self.axes) and (
            changed or any(a._pos_override is not None for a in self.axes))
        ax = (next((a for a in self.axes if a.pos == index - 1), None)
              if axes_class is Axes else None)
        if ax is None:
            ax = axes_class(index - 1)
        if ax not in self.axes:
            self.axes.append(ax)
        ax._fig = self
        if mixed:
            row, col = divmod(index - 1, ncols)
            ax._pos_override = GridSpec(
                nrows, ncols, figure=self,
                **self._subplot_params)._bounds((row, row), (col, col))
            ax._bounds_are_axes = False
        _apply_axes_options(ax, options, grid_helper)
        self._cur = ax
        return ax

    def _add_spec(self, spec: Any, axes_class: Any = Axes, grid_helper: Any = None, **kwargs: Any) -> Any:
        ax = axes_class(len(self.axes))
        ax._subplotspec = spec
        ax._fig = self
        ax._pos_override = spec.gridspec._bounds(spec.rows, spec.cols)
        ax._bounds_are_axes = False
        self.axes.append(ax)
        _apply_axes_options(ax, kwargs, grid_helper)
        self._cur = ax
        return ax

    def add_gridspec(self, nrows: Any = 1, ncols: Any = 1, **kwargs: Any) -> Any:
        kwargs.setdefault("figure", self)
        return GridSpec(nrows, ncols, **kwargs)

    def subplot2grid(self, shape: Any, loc: Any, rowspan: Any = 1, colspan: Any = 1, **kwargs: Any) -> Any:
        rows, cols = (int(v) for v in shape)
        row, col = (int(v) for v in loc)
        gs = GridSpec(rows, cols, figure=self)
        return self.add_subplot(SubplotSpec(
            gs, (row, row + int(rowspan) - 1), (col, col + int(colspan) - 1)))

    def subplot_mosaic(self, mosaic: Any, empty_sentinel: Any = ".", **kwargs: Any) -> Any:
        """Create one axes per mosaic label from a string or list-of-lists grid."""
        rows = [list(row) for row in mosaic]
        if not rows or not rows[0]:
            raise ValueError("subplot_mosaic needs a non-empty mosaic")
        ncols = len(rows[0])
        if any(len(row) != ncols for row in rows):
            raise ValueError("all mosaic rows must have the same length")
        gs = self.add_gridspec(len(rows), ncols)
        cells = {}  # type: ignore[var-annotated]
        for r, row in enumerate(rows):
            for c, label in enumerate(row):
                if label == empty_sentinel:
                    continue
                cells.setdefault(label, []).append((r, c))
        out = {}
        for label, coords in sorted(cells.items(), key=lambda item: str(item[0])):
            r0, r1 = min(r for r, _ in coords), max(r for r, _ in coords)
            c0, c1 = min(c for _, c in coords), max(c for _, c in coords)
            expected = {(r, c) for r in range(r0, r1 + 1) for c in range(c0, c1 + 1)}
            if set(coords) != expected:
                raise ValueError(f"mosaic region for {label!r} is not rectangular")
            out[label] = self.add_subplot(SubplotSpec(gs, (r0, r1), (c0, c1)))
        return out

    def subplots(self, nrows: Any = 1, ncols: Any = 1, *, sharex: Any = False,
                 sharey: Any = False, squeeze: Any = True, width_ratios: Any = None,
                 height_ratios: Any = None, subplot_kw: Any = None,
                 gridspec_kw: Any = None) -> Any:
        nrows, ncols = _validate_grid_shape(nrows, ncols)
        gridspec_kw = _with_ratios(gridspec_kw, width_ratios, height_ratios)
        # `plt.subplots` builds its grid from a GridSpec in Matplotlib, so
        # `ax.get_gridspec()` must return one here too.
        self._gridspec = GridSpec(nrows, ncols, figure=self, **(gridspec_kw or {}))
        subplot_kw = dict(subplot_kw or {})
        if gridspec_kw and ("width_ratios" in gridspec_kw or "height_ratios" in gridspec_kw):
            # Unequal cells: place each axes in its GridSpec cell.
            axs = [self.add_subplot(self._gridspec[i], **subplot_kw)
                   for i in range(nrows * ncols)]
        else:
            axs = [self.add_subplot(nrows, ncols, i + 1, **subplot_kw)
                   for i in range(nrows * ncols)]
        _share_axes(axs, (nrows, ncols), sharex, sharey)
        if len(axs) == 1 and squeeze:
            return axs[0]
        out = np.array(axs, dtype=object).reshape(nrows, ncols)
        return out.squeeze() if squeeze else out

    def gca(self) -> Any:
        return self._cur or self.add_subplot()

    def add_axes(self, rect: Any = None, **kwargs: Any) -> Any:
        """Add an axes whose figure-fraction rectangle is the plotting area."""
        if isinstance(rect, Axes):
            ax = rect
            ax._fig = self
            if ax not in self.axes:
                self.axes.append(ax)
            self._cur = ax
            return ax
        locator = kwargs.pop("axes_locator", None)
        axes_class = kwargs.pop("axes_class", None)
        projection = kwargs.pop("projection", None)
        polar = bool(kwargs.pop("polar", False))
        if projection is not None:
            axes_class = _get_projection_class(projection)
        elif polar:
            axes_class = PolarAxes
        elif axes_class is None:
            axes_class = Axes
        grid_helper = kwargs.pop("grid_helper", None)
        ax = axes_class(len(self.axes) + 1000)
        ax._fig = self
        ax.set_position(rect if rect is not None else (0.0, 0.0, 1.0, 1.0))
        ax._bounds_are_axes = True
        if "label" in kwargs:
            ax.set_label(kwargs.pop("label"))
        _apply_axes_options(ax, kwargs, grid_helper)
        self.axes.append(ax)
        self._cur = ax
        if locator is not None:
            ax.set_axes_locator(locator)
        return ax

    def add_artist(self, artist: Any, clip: Any = False) -> Any:
        self.artists.append(artist)
        if isinstance(artist, Patch):
            self.patches.append(artist)
        return artist

    draw_without_rendering = _noop_method("draw_without_rendering", 'self')
    draw = _noop_method("draw", 'self, *args, **kwargs')

    # `tight_layout` is accepted but ignored: panels always fill their gridspec
    # cells, so there are no margins to negotiate.
    tight_layout = _noop_method("tight_layout", 'self, **kwargs')
    def subplots_adjust(self, left: Any = None, bottom: Any = None, right: Any = None,
                        top: Any = None, wspace: Any = None, hspace: Any = None) -> None:
        """Adjust the subplot grid's margins and spacing, in figure fractions."""
        params = {key: getattr(self.subplotpars, key)
                  for key in ("left", "bottom", "right", "top", "wspace", "hspace")}
        params.update(self._subplot_params)
        for key, value in (("left", left), ("bottom", bottom), ("right", right),
                           ("top", top), ("wspace", wspace), ("hspace", hspace)):
            if value is not None:
                number = float(value)
                if not _math.isfinite(number):
                    raise ValueError(f"subplots_adjust {key} must be finite")
                params[key] = number
        if params.get("left", 0.125) >= params.get("right", 0.9):
            raise ValueError("subplots_adjust: left must be less than right")
        if params.get("bottom", 0.11) >= params.get("top", 0.88):
            raise ValueError("subplots_adjust: bottom must be less than top")
        self._subplot_params = params
        self.subplotpars.update(**params)
        rows, cols = self.grid
        if self._gridspec is not None and (self._gridspec.nrows, self._gridspec.ncols) == (rows, cols):
            self._gridspec.update(**params)
            gs = self._gridspec
        else:
            gs = GridSpec(rows, cols, figure=self, **params)
        for ax in self.axes:
            if getattr(ax, "_twin_of", None) is not None:
                continue
            spec = getattr(ax, "_subplotspec", None)
            if spec is not None and spec.gridspec is not self._gridspec:
                continue
            if spec is None and ax._pos_override is not None and not getattr(
                    ax, "_subplot_adjusted", False):
                continue
            cell = (spec.rows, spec.cols) if spec is not None else self._grid_cell(ax, cols)
            ax._pos_override = gs._bounds(*cell)
            ax._bounds_are_axes = True
            ax._subplot_adjusted = True
        for ax in self.axes:
            parent = getattr(ax, "_twin_of", None)
            if parent is not None and getattr(parent, "_subplot_adjusted", False):
                ax._pos_override = parent._pos_override
                ax._bounds_are_axes = True
                ax._subplot_adjusted = True

    @staticmethod
    def _grid_cell(ax: Any, cols: int) -> Any:
        row, col = divmod(int(ax.pos), cols)
        return (row, row), (col, col)
    def set_layout_engine(self, layout: Any = None, **kwargs: Any) -> Any:
        self.layout_engine = (layout if isinstance(layout, _LayoutEngine)
                              else _LayoutEngine(layout))

    def get_layout_engine(self) -> Any: return getattr(self, "layout_engine", None)
    def get_axes(self) -> list[Any]: return list(self.axes)
    def get_dpi(self) -> float: return float(self.dpi or DPI)
    def get_figwidth(self) -> float: return float(self.figsize[0])
    def get_figheight(self) -> float: return float(self.figsize[1])
    def get_linewidth(self) -> float: return self._linewidth
    def get_suptitle(self) -> str: return str(self._suptitle["raw"]) if self._suptitle else ""
    def get_supxlabel(self) -> str: return self._supxlabel
    def get_supylabel(self) -> str: return self._supylabel

    def set_figwidth(self, val: Any, forward: Any = True) -> None:
        self.figsize = (_validate_dimension(val, "figwidth"), self.figsize[1])

    def set_figheight(self, val: Any, forward: Any = True) -> None:
        self.figsize = (self.figsize[0], _validate_dimension(val, "figheight"))

    def set_linewidth(self, linewidth: Any) -> None:
        value = float(linewidth)
        if not _math.isfinite(value) or value < 0.0:
            raise ValueError(f"linewidth must be finite and non-negative, got {linewidth!r}")
        self._linewidth = value

    def set_dpi(self, val: Any) -> None:
        self.dpi = _validate_dimension(val, "dpi")

    def get_constrained_layout_pads(self, relative: Any = False) -> Any:
        return (None, None, None, None)

    def sca(self, a: Any) -> Any:
        if a not in self.axes:
            raise ValueError("Axes has not been added yet")
        self._cur = a
        return a

    def clf(self, keep_observers: Any = False) -> None:
        """Clear every axes and figure-level artist, keeping the figure itself."""
        for ax in self.axes:
            ax._fig = None
        self.axes.clear()
        self._cur = None
        self._colorbar = None
        self._suptitle = None
        self._supxlabel = self._supylabel = ""
        self._figure_texts = []
        self._figure_images = []
        self._figure_legend = None
        self._subfigure_titles = {}
        self.artists = []
        self.patches = []
        self._render_cache = None

    def delaxes(self, ax: Any) -> None:
        if ax in self.axes:
            self.axes.remove(ax)
            if self._cur is ax:
                self._cur = None
            ax._fig = None

    @property
    def dpi_scale_trans(self) -> Any: return _Transform()
    def get_facecolor(self) -> str: return str(self.facecolor or "white")
    def get_edgecolor(self) -> Optional[str]: return self.edgecolor
    def get_size_inches(self) -> tuple[float, float]: return (float(self.figsize[0]), float(self.figsize[1]))
    def get_label(self) -> str: return self._label
    def set_label(self, s: Any) -> "Figure": self._label = str(s); return self

    def set_facecolor(self, color: Any) -> "Figure":
        self.facecolor = _norm_color(color)
        if getattr(self, "patch", None) is not None:
            self.patch.set_facecolor(self.facecolor)
        return self

    def set_edgecolor(self, color: Any) -> "Figure":
        self.edgecolor = _norm_color(color)
        if getattr(self, "patch", None) is not None:
            self.patch.set_edgecolor(self.edgecolor)
        return self

    show = _noop_method("show", 'self, warn=True')

    waitforbuttonpress = _noop_method("waitforbuttonpress", 'self, timeout=-1')

    ginput = _noop_method(
        "ginput", 'self, n=1, timeout=30, show_clicks=True, mouse_add=1, mouse_pick=2, mouse_pop=3, mouse_stop=4', warn='Figure.ginput')

    def pick(self, mouseevent: Any) -> Any:
        """Dispatch a pick event to every axes, as `Figure.pick`."""
        return [artist for ax in self.axes for artist in ax.pick(mouseevent)]

    def legend(self, *args: Any, loc: Any = None, ncol: Any = None,
               ncols: Any = None, frameon: Any = None, fontsize: Any = None,
               title: Any = None, title_fontsize: Any = None,
               bbox_to_anchor: Any = None, handles: Any = None,
               labels: Any = None, fontfamily: Any = None,
               **kwargs: Any) -> _LegendHandle:
        """Show one legend for the whole figure, built from every axes.

        As in Matplotlib the rows are every labelled artist in axes order, or
        the `handles` given, and `loc` and `bbox_to_anchor` are figure
        fractions. A `handles` entry must name an artist the figure draws, so
        its swatch comes from that artist.
        """
        _check_kwargs(kwargs, "legend", _LEGEND_KWARGS)
        _handles = _labels = None
        if len(args) == 1:
            arg = args[0]
            if isinstance(arg, (list, tuple)) and arg and isinstance(arg[0], str):
                _labels = arg
            elif isinstance(arg, str):
                loc = arg
            else:
                _handles = arg
        elif len(args) >= 2:
            _handles, _labels = args[0], args[1]
        if handles is not None:
            _handles = handles
        handle_list = None if _handles is None else list(_handles)
        explicit_labels = labels if labels is not None else _labels
        if (handle_list is not None and explicit_labels is not None
                and len(handle_list) != len(explicit_labels)):
            warn("Mismatched number of handles and labels: "
                 f"len(handles) = {len(handle_list)} "
                 f"len(labels) = {len(explicit_labels)}", stacklevel=2)
        rows = self._legend_rows(handle_list)
        text_labels = [] if explicit_labels is None else [str(v) for v in explicit_labels]
        if not text_labels:
            rows = [row for row in rows if not row["label"].startswith("_")]
        if not rows:
            warn("No artists with labels found to put in legend.  Note that "
                 "artists whose label start with an underscore are ignored "
                 "when legend() is called with no argument.", stacklevel=2)
        default_size = rcParams.get("legend.fontsize", rcParams.get("font.size", 10.0))
        size = (_font_size(default_size, default_size) if fontsize is None
                else _font_size(fontsize, default_size))
        title_size = size * 1.1 if title_fontsize is None else _font_size(title_fontsize, 11.0)
        plan = dict(show=True, loc="best", ncol=1, frameon=True,
                    fontsize=size, family=_font_family(),
                    title="", title_fontsize=title_size,
                    anchor=None, labels=text_labels[:len(rows)], order=rows,
                    explicit=handle_list is not None)
        if isinstance(loc, (tuple, list)):
            plan["anchor"] = (float(loc[0]), float(loc[1]))
            plan["loc"] = "lower left"
        else:
            normalized_loc = _normalize_legend_loc(loc)
            if normalized_loc is not None:
                plan["loc"] = normalized_loc
        cols = ncol if ncol is not None else ncols
        if cols is not None:
            plan["ncol"] = max(1, int(cols))
        if frameon is not None:
            plan["frameon"] = bool(frameon)
        if title is not None:
            plan["title"] = _mathtext(title, _font_family(fontfamily))
        if fontfamily is not None:
            plan["family"] = _font_family(fontfamily)
        if bbox_to_anchor is not None:
            if hasattr(bbox_to_anchor, "get_points"):
                bbox_to_anchor = np.asarray(bbox_to_anchor.get_points()).ravel()
            anchor = [float(v) for v in np.asarray(bbox_to_anchor).ravel()]
            if len(anchor) not in (2, 4):
                raise ValueError("bbox_to_anchor needs 2 or 4 values")
            plan["anchor"] = (anchor[0], anchor[1])
        self._figure_legend = plan
        return _LegendHandle(self)

    def _legend_rows(self, handles: Any) -> Any:
        """The rows a figure legend lists: one per handle, or every labelled
        artist of every axes in axes order.

        The renderer labels each row with the artist it came from, so a row is
        a label, not a swatch; the swatch is the one that artist draws.
        """
        rows: list[dict[str, Any]] = []
        if handles is None:
            for ax in self.axes:
                for _seq, _container, label in ax._legend_entries():
                    rows.append(dict(key=0, label=str(label)))
            return rows
        return [dict(key=0, label=str(_call(handle, "get_label") or ""))
                for handle in handles]
    def figimage(self, X: Any, xo: Any = 0, yo: Any = 0, alpha: Any = None, norm: Any = None, cmap: Any = None,
                 vmin: Any = None, vmax: Any = None, origin: Any = None, resize: Any = False, **kwargs: Any) -> Any:
        """Place an image directly on the figure at pixel offsets from the
        lower-left corner. `resize` and artist kwargs are accepted and ignored."""
        raw = np.asarray(X)
        a = _as_image(raw)
        # Matplotlib also accepts 8-bit RGB(A) arrays, while the renderer's
        # RGB path expects floats in 0-1.
        if a.ndim == 3 and raw.dtype.kind in "ui":
            a = a / 255.0
        if norm is not None and a.ndim == 2:
            a, vmin, vmax = _norm_values(norm, a)
        origin = "upper" if origin is None else str(origin)
        if origin == "lower":
            a = a[::-1]
        elif origin != "upper":
            raise ValueError(f"unsupported origin: {origin!r}")
        opacity = 1.0 if alpha is None else float(alpha)
        if not np.isfinite(opacity):
            raise ValueError("alpha must be finite")
        height, width = (int(v) for v in a.shape[:2])
        if height < 1 or width < 1:
            raise ValueError("figimage needs a non-empty array")
        if height > _MAX_FIGIMAGE_DIM or width > _MAX_FIGIMAGE_DIM:
            raise ValueError(
                f"figimage dimensions ({height}x{width}) exceed maximum allowed "
                f"dimension of {_MAX_FIGIMAGE_DIM}px"
            )
        if height * width > _MAX_FIGIMAGE_PIXELS:
            raise ValueError(
                f"figimage pixel count ({height * width}) exceeds maximum allowed "
                f"({_MAX_FIGIMAGE_PIXELS}px)"
            )
        payload = sum(_figimage_payload_estimate(e["data"])
                      for e in self._figure_images)
        payload += _figimage_payload_estimate(a)
        if payload > _MAX_FIGIMAGE_BYTES:
            raise ValueError(
                f"figimage embedded base64 payload ({payload} bytes) exceeds "
                f"maximum allowed ({_MAX_FIGIMAGE_BYTES} bytes)"
            )
        entry = dict(data=a, cmap=_cmap_name(cmap), vmin=vmin, vmax=vmax,
                     alpha=float(np.clip(opacity, 0.0, 1.0)),
                     xo=int(xo), yo=int(yo))
        self._figure_images.append(entry)
        return _FigureImage(entry)
    def add_subfigure(self, subplotspec: Any = None, **kwargs: Any) -> Any:
        if isinstance(subplotspec, SubplotSpec):
            return _SubFigure(self, subplotspec.get_position().bounds)
        return _SubFigure(self, (0.0, 0.0, 1.0, 1.0))

    def subfigures(self, nrows: Any = 1, ncols: Any = 1, squeeze: Any = True, wspace: Any = None,
                   hspace: Any = None, width_ratios: Any = None, height_ratios: Any = None,
                   **kwargs: Any) -> Any:
        """Create independent subfigure views that place their own axes."""
        return _subfigure_array(self, nrows, ncols, squeeze=squeeze, wspace=wspace,
                                hspace=hspace, width_ratios=width_ratios,
                                height_ratios=height_ratios, **kwargs)
    def get_children(self) -> Any: return list(self.axes)

    def findobj(self, match: Any = None, include_self: Any = True) -> Any:
        """Return children accepted by `match`, a class or predicate."""
        candidates = ([self] if include_self else []) + list(self.axes) + list(self.artists)
        if match is None:
            return candidates
        if isinstance(match, type):
            return [item for item in candidates if isinstance(item, match)]
        return [item for item in candidates if match(item)]

    get_tightbbox = _noop_method("get_tightbbox", 'self, renderer=None, *args, **kwargs')
    set_tight_layout = _noop_method("set_tight_layout", 'self, tight')
    def get_tight_layout(self) -> bool: return False
    def set_constrained_layout(self, constrained: Any) -> None:
        """Turn the constrained layout on or off, as Matplotlib does."""
        self.set_layout_engine("constrained" if constrained else None)

    def get_constrained_layout(self) -> bool:
        return getattr(self.layout_engine, "name", None) == "constrained"
    set_constrained_layout_pads = _noop_method("set_constrained_layout_pads", 'self, **kwargs')

    def set_size_inches(self, w: Any, h: Any = None, forward: Any = True) -> Any:
        if h is None:
            w, h = w
        self.figsize = _validate_figsize((w, h))

    def autofmt_xdate(self, bottom: Any = 0.2, rotation: Any = 30, ha: Any = "right",
                      which: Any = "major") -> Any:
        for axes in self.axes:
            for label in axes.get_xticklabels():
                label.set_rotation(rotation)
                if hasattr(label, "set_ha"):
                    label.set_ha(ha)

    def colorbar(self, mappable: Any = None, cax: Any = None, ax: Any = None,
                 use_gridspec: Any = True, **kwargs: Any) -> Any:
        """Reserve a strip beside `mappable`'s axes showing its scale."""
        if not self.axes:
            raise ValueError("colorbar needs at least one axes")
        label = kwargs.pop("label", "")
        if cax is not None:
            ax = cax
        if isinstance(ax, (list, tuple, np.ndarray)):
            candidates = np.asarray(ax, dtype=object).ravel()
            ax = next((item for item in candidates
                       if isinstance(item, Axes) and item.visible), None)
        if ax is None:
            axes = self._cur or self.axes[0]
            if mappable is not None:
                mappable_axes = getattr(mappable, "axes", None)
                if isinstance(mappable_axes, Axes):
                    axes = mappable_axes
                entry = getattr(mappable, "_e", None)
                owner = next((a for a in self.axes
                              if entry is not None
                              and (any(item is mappable or item._e is entry
                                       for item in a.images)
                                   or any(item is entry for item in a.contours)
                                   or any(item is entry for item in a.scatter_pts))), None)
                axes = owner or axes
        else:
            axes = ax
        if mappable is not None:
            spec = mappable._colorbar_spec()
        elif axes.contours:
            spec = ContourSet(axes.contours[-1])._colorbar_spec()
        elif axes.images:
            spec = axes.images[-1]._colorbar_spec()
        else:
            collection = next(
                (artist for artist in reversed(axes.artists)
                 if getattr(artist, "_array", None) is not None
                 and hasattr(artist, "_colorbar_spec")), None)
            if collection is None:
                raise ValueError("colorbar needs an image or contour to describe")
            spec = collection._colorbar_spec()
        # Matplotlib names the side of the axes the bar goes on; the side
        # decides the orientation when the caller does not set one.
        location = str(kwargs.pop("location", "") or "").lower()
        if location:
            if location not in ("left", "right", "top", "bottom"):
                raise ValueError(f"unsupported colorbar location: {location!r}")
            if location in ("top", "bottom") and not self._has_subfigure_axes():
                # Only the group pass below a subfigure gives a bar a band
                # under the axes it spans; this figure's grid keeps the
                # vertical strip beside them.
                kwargs.setdefault("orientation", "vertical")
            else:
                kwargs.setdefault(
                    "orientation",
                    "horizontal" if location in ("top", "bottom") else "vertical")
        orientation = str(kwargs.get("orientation", "vertical")).lower()
        if orientation not in ("horizontal", "vertical"):
            raise ValueError(f"unsupported colorbar orientation: {orientation!r}")
        entry = dict(cmap=str(spec["cmap"]), vmin=float(spec["vmin"]),
                     vmax=float(spec["vmax"]), label=str(label),
                     ticks=(kwargs["ticks"] if "ticks" in kwargs
                            else spec.get("ticks")),
                     format=kwargs.get("format"),
                     orientation=orientation,
                     extend=str(kwargs.get("extend")
                                or spec.get("extend") or "neither").lower(),
                     extendrect=bool(kwargs.get("extendrect", False)),
                     extendfrac=_resolve_colorbar_extendfrac(
                         kwargs.get("extendfrac"), None,
                         str(kwargs.get("extend")
                             or spec.get("extend") or "neither").lower()))
        strip, parent = _colorbar_axes_bounds(
            axes, orientation, kwargs.get("fraction", 0.15),
            kwargs.get("pad", 0.05), kwargs.get("shrink", 1.0),
            kwargs.get("aspect", 20.0))
        if cax is not None:
            # A caller-supplied colorbar axes is the strip: Matplotlib draws
            # the bar over that whole box, not in a band beside it.
            box = axes.get_position()
            entry["bounds"] = (box.x0, box.y0, box.width, box.height)
        elif strip is not None:
            # Matplotlib takes the colorbar strip out of the parent's box and
            # shrinks the parent by the same amount, then draws the strip at
            # the far edge of the box it took the space from.
            entry["bounds"] = strip
            entry["_layout"] = (kwargs.get("fraction", 0.15),
                               kwargs.get("pad", 0.05),
                               kwargs.get("shrink", 1.0),
                               kwargs.get("aspect", 20.0))
            axes._pos_override = parent
            axes._bounds_are_axes = False
        axes._colorbar = entry
        self._colorbar = entry
        return Colorbar(entry)


    def savefig(self, fname: Any = None, format: Any = None, dpi: Any = None,
                bbox_inches: Any = None, transparent: Any = None,
                facecolor: Any = None, edgecolor: Any = None,
                compression: Any = None, pad_inches: Any = None,
                metadata: Any = None, pil_kwargs: Any = None,
                **kwargs: Any) -> Any:
        """Write this figure, or return its bytes when `fname` is None or a
        file-like object. `format` overrides the extension, `dpi` scales the
        pixel size and `bbox_inches="tight"` crops to the drawn content.
        `compression` selects PNG compression: "fast" (default), "default",
        or "best". `metadata` and `pil_kwargs` are accepted for Matplotlib
        compatibility; the renderer currently has no metadata model for them."""
        if "filepath" in kwargs:
            _deprecated("filepath", since="0.8", alternative="fname")
            if fname is not None:
                raise TypeError("savefig() got multiple values for argument 'fname'")
            fname = kwargs.pop("filepath")
        if kwargs:
            unexpected = next(iter(kwargs))
            raise TypeError(f"savefig() got an unexpected keyword argument {unexpected!r}")
        fmt, dpi, transparent, compression = _savefig_request(
            fname, format, dpi, bbox_inches, transparent, compression,
            metadata, pil_kwargs, self.dpi or DPI)
        w, h = _canvas_pixels(self.figsize, dpi)
        started = _time.perf_counter() if _PROFILE else 0.0
        panels = self._render_panels(dpi, transparent)
        options = self._savefig_options(fmt, dpi, bbox_inches, transparent,
                                        compression, facecolor, edgecolor)
        if _PROFILE:
            before_render = _time.perf_counter()
        data = self._encode((w, h), panels, options)
        if _PROFILE:
            before_write = _time.perf_counter()
        written = _write_output(fname, data)
        if _PROFILE:
            finished = _time.perf_counter()
            stages: dict[str, float] = {
                "panels": (before_render - started) * 1000.0,
                "render": (before_write - before_render) * 1000.0,
                "write": (finished - before_write) * 1000.0,
            }
            stages.update(_take_render_profile())
            global _last_save_stages
            _last_save_stages = stages
        return written

    def _apply_constrained_layout(self) -> None:
        """Place the subplot cells with room for labels and titles.

        Matplotlib's constrained layout solves the subplot geometry from the
        space each axes needs. This pass covers the regular grid: every cell
        loses its decoration margins, the plot areas keep one size, and the
        columns and rows pack the remaining space. A cell with one vertical
        colorbar keeps its strip inside the cell. A figure with a twin, a
        spanning cell or a legend outside its axes keeps the plain grid.

        When a figure holds subfigures, each subfigure solves its own grid
        inside its own rectangle instead (see `_apply_subfigure_layout`).
        """
        engine = getattr(self, "layout_engine", None)
        if getattr(engine, "name", None) not in ("constrained", "compressed"):
            return
        if self._has_subfigure_axes():
            self._apply_subfigure_layout()
            return
        rows, cols = self.grid
        cells = []
        for ax in self.axes:
            if not ax.visible or ax._removed or ax._fig is not self:
                continue
            if ax._twin or ax._twin_reserve:
                return
            entry = ax._colorbar
            if entry is not None and (entry.get("bounds") is None
                                      or entry.get("orientation") != "vertical"
                                      or entry.get("_layout") is None):
                return
            if ax.show_legend and ax.legend_anchor is not None:
                return
            if getattr(ax, "_bounds_are_axes", False):
                continue  # add_axes and inset_axes keep their own box
            if ax._subplotspec is not None:
                # A subfigure has its own grid inside a figure region; this
                # pass only packs the figure's own grid.
                spec_grid = ax._subplotspec.gridspec
                if (spec_grid.nrows, spec_grid.ncols) != (rows, cols):
                    return
                span_rows, span_cols = ax._subplotspec.rows, ax._subplotspec.cols
            else:
                row, col = divmod(ax.pos, cols)
                span_rows, span_cols = (row, row), (col, col)
            if span_rows[0] != span_rows[1] or span_cols[0] != span_cols[1]:
                return
            cells.append((ax, span_rows[0], span_cols[0]))
        if not cells:
            return
        fw, fh = self.get_size_inches()
        if fw <= 0.0 or fh <= 0.0:
            return
        margins = [ax._layout_margin_inches() for ax, _, _ in cells]
        left = max(margin[0] for margin in margins)
        right = max(margin[1] for margin in margins)
        bottom = max(margin[2] for margin in margins)
        top = max(margin[3] for margin in margins)
        width = (fw - cols * (left + right)) / cols
        height = (fh - rows * (bottom + top)) / rows
        if width <= 0.0 or height <= 0.0:
            return
        # An aspect-locked grid keeps square (or ratio-locked) boxes and
        # centres the smaller grid in the figure, as Matplotlib does.
        ratios = []
        for ax, _, _ in cells:
            aspect = ax.get_aspect()
            x0, x1 = ax.get_xlim()
            y0, y1 = ax.get_ylim()
            if aspect is None or x1 == x0 or y1 == y0:
                ratios.append(None)
            else:
                ratios.append(abs(float(aspect) * (y1 - y0) / (x1 - x0)))
        locked = [ratio for ratio in ratios if ratio is not None]
        row_height, y_start = height, bottom
        # When every cell locks to one ratio the whole grid shrinks to that
        # ratio and centres. Cells with different ratios keep the solved cell
        # and each axes shrinks inside its own cell, as Matplotlib does.
        per_cell = bool(locked) and (len(locked) != len(cells)
                                     or max(locked) - min(locked) > 1e-6)
        if locked and not per_cell:
            row_height = width * locked[0]
            used = rows * (row_height + bottom + top)
            if used > fh:
                return
            y_start = bottom + (fh - used) / 2.0
        for (ax, row, col), ratio in zip(cells, ratios):
            cell = ((left + col * (width + left + right)) / fw,
                    (y_start + (rows - 1 - row) * (row_height + bottom + top)) / fh,
                    width / fw, row_height / fh)
            if per_cell and ratio is not None:
                cell = _fit_aspect_cell(cell, ratio, fw, fh)
            ax._pos_override = cell
            entry = ax._colorbar
            if entry is not None:
                # The strip comes out of the cell the same way it would from a
                # plain axes box, so the plot area and the strip share the cell.
                strip, parent = _colorbar_axes_bounds(ax, entry["orientation"],
                                                      *entry["_layout"], box=cell)
                if strip is None:
                    return
                entry["bounds"] = strip
                ax._pos_override = parent

    def _has_subfigure_axes(self) -> bool:
        """True when an axes sits on a subfigure grid."""
        for ax in self.axes:
            if not ax.visible or ax._removed or ax._fig is not self:
                continue
            spec = ax._subplotspec
            if spec is not None and getattr(spec.gridspec, "_subfigure", False):
                return True
        return False

    def _apply_subfigure_layout(self) -> None:
        """Solve each subfigure's own grid inside its rectangle.

        A subfigure owns a part of the figure and places its own grid there.
        Each group of axes that shares a grid is packed inside that grid's
        rectangle, so the labels of one subfigure stay inside its own region.
        """
        groups: dict[Any, dict[str, Any]] = {}
        bad: set[Any] = set()
        for ax in self.axes:
            if not ax.visible or ax._removed or ax._fig is not self:
                continue
            if getattr(ax, "_bounds_are_axes", False):
                continue  # add_axes and inset_axes keep their own box
            spec = ax._subplotspec
            if spec is not None and getattr(spec.gridspec, "_subfigure", False):
                gs = spec.gridspec
                key: Any = id(gs)
                bounds = (gs.left, gs.bottom, gs.right - gs.left,
                          gs.top - gs.bottom)
                rows, cols = gs.nrows, gs.ncols
                spans = (spec.rows, spec.cols)
            else:
                # The figure's own grid fills the figure.
                key = None
                bounds = (0.0, 0.0, 1.0, 1.0)
                if spec is not None:
                    rows, cols = spec.gridspec.nrows, spec.gridspec.ncols
                    spans = (spec.rows, spec.cols)
                else:
                    rows, cols = self.grid
                    row, col = divmod(ax.pos, cols)
                    spans = ((row, row), (col, col))
            entry = ax._colorbar
            if (ax._twin or ax._twin_reserve
                    or (entry is not None and (entry.get("bounds") is None
                                               or entry.get("_layout") is None))
                    or (ax.show_legend and ax.legend_anchor is not None)):
                bad.add(key)
                continue
            if spans[0][0] != spans[0][1] or spans[1][0] != spans[1][1]:
                bad.add(key)
                continue
            group = groups.get(key)
            if group is None:
                group = groups[key] = dict(bounds=bounds, rows=rows, cols=cols,
                                           cells=[])
            elif (group["rows"], group["cols"]) != (rows, cols):
                bad.add(key)
                continue
            group["cells"].append((ax, spans[0][0], spans[1][0]))
        fw, fh = self.get_size_inches()
        if fw <= 0.0 or fh <= 0.0:
            return
        for key, group in groups.items():
            if key not in bad:
                self._place_constrained_group(group, fw, fh)

    def _place_constrained_group(self, group: Any, fw: Any, fh: Any) -> None:
        """Pack one group of cells inside its rectangle, as `group` describes."""
        cells = group["cells"]
        rows, cols = group["rows"], group["cols"]
        gx = group["bounds"][0] * fw
        gy = group["bounds"][1] * fh
        gw = group["bounds"][2] * fw
        gh = group["bounds"][3] * fh
        if gw <= 0.0 or gh <= 0.0:
            return
        margins = [ax._layout_margin_inches() for ax, _, _ in cells]
        left = max(margin[0] for margin in margins)
        right = max(margin[1] for margin in margins)
        bottom = max(margin[2] for margin in margins)
        top = max(margin[3] for margin in margins)
        top += self._subfigure_title_band(group["bounds"], fh)
        # A group colorbar spans the cells, not the title band above them.
        bars = [(ax, ax._colorbar) for ax, _, _ in cells if ax._colorbar is not None]
        group_bar = None
        if len(bars) == 1:
            bar_ax, group_bar = bars[0]
            cell_box = (group["bounds"][0], group["bounds"][1] + bottom / fh,
                        group["bounds"][2], group["bounds"][3] - (bottom + top) / fh)
            strip, parent = _colorbar_axes_bounds(
                bar_ax, group_bar["orientation"], *group_bar["_layout"],
                box=cell_box)
            if strip is None:
                return
            group_bar["bounds"] = strip
            gx, gy = parent[0] * fw, parent[1] * fh
            gw, gh = parent[2] * fw, parent[3] * fh
            if gw <= 0.0 or gh <= 0.0:
                return
        width = (gw - cols * (left + right)) / cols
        height = (gh - rows * (bottom + top)) / rows
        if width <= 0.0 or height <= 0.0:
            return
        ratios = []
        for ax, _, _ in cells:
            aspect = ax.get_aspect()
            x0, x1 = ax.get_xlim()
            y0, y1 = ax.get_ylim()
            if aspect is None or x1 == x0 or y1 == y0:
                ratios.append(None)
            else:
                ratios.append(abs(float(aspect) * (y1 - y0) / (x1 - x0)))
        locked = [ratio for ratio in ratios if ratio is not None]
        row_height, y_start = height, bottom
        per_cell = bool(locked) and (len(locked) != len(cells)
                                     or max(locked) - min(locked) > 1e-6)
        if locked and not per_cell:
            row_height = width * locked[0]
            used = rows * (row_height + bottom + top)
            if used > gh:
                return
            y_start = bottom + (gh - used) / 2.0
        for (ax, row, col), ratio in zip(cells, ratios):
            cell = ((gx + left + col * (width + left + right)) / fw,
                    (gy + y_start + (rows - 1 - row) * (row_height + bottom + top)) / fh,
                    width / fw, row_height / fh)
            if per_cell and ratio is not None:
                cell = _fit_aspect_cell(cell, ratio, fw, fh)
            ax._pos_override = cell
            entry = ax._colorbar
            if entry is not None and entry is not group_bar:
                strip, parent = _colorbar_axes_bounds(ax, entry["orientation"],
                                                      *entry["_layout"], box=cell)
                if strip is None:
                    return
                entry["bounds"] = strip
                ax._pos_override = parent

    def _subfigure_title_band(self, bounds: Any, fh: Any) -> float:
        """Room a subfigure title needs above its grid, in inches."""
        for title_bounds, size in self._subfigure_titles.items():
            if all(abs(a - b) < 1e-9 for a, b in zip(title_bounds, bounds)):
                return size * 1.3 / 72.0 + 0.02 * bounds[3] * fh
        return 0.0

    def _render_panels(self, dpi: Any, transparent: Any) -> Any:
        """Panel payloads for one save, already stamped with the render dpi."""
        self._apply_constrained_layout()
        panels = [a._panel(dpi) for a in self.axes if a.visible and not a._removed]
        # savefig(dpi=) overrides the figure default, and text sizes scale with it.
        for panel in panels:
            panel["dpi"] = dpi
        if transparent:
            # A transparent save drops every patch, like matplotlib.
            for panel in panels:
                panel["facecolor"] = None
        for panel in panels:
            panel["cache_key"] = _panel_cache_key(panel)
        return panels

    def _savefig_options(self, fmt: Any, dpi: Any, bbox_inches: Any, transparent: Any, compression: Any,
                         facecolor: Any, edgecolor: Any) -> Any:
        """Renderer options for one save; they are part of the cache key."""
        return {
            "format": fmt,
            "transparent": bool(transparent),
            "tight": bbox_inches == "tight",
            "dpi": dpi,
            "facecolor": _norm_color(facecolor) or self.facecolor,
            "edgecolor": _norm_color(edgecolor) or self.edgecolor,
            "compression": compression,
            "suptitle": self._suptitle["text"] if self._suptitle else "",
            "suptitle_family": (self._suptitle.get("family") or _font_family())
            if self._suptitle else _font_family(),
            "suptitle_size": self._suptitle["size"] if self._suptitle else 12.0,
            "suptitle_x": self._suptitle["x"] if self._suptitle else 0.5,
            "suptitle_y": self._suptitle["y"] if self._suptitle else 0.98,
            "figure_texts": self._figure_texts,
            "figure_legend": self._figure_legend,
            "figure_images": [(e["data"], e["cmap"], e["vmin"], e["vmax"],
                              e["alpha"], True, e["xo"], e["yo"])
                             for e in self._figure_images],
        }

    def _encode(self, size: Any, panels: Any, options: Any) -> Any:
        """Encode the figure, reusing the last bytes when nothing changed.

        The key covers both the panel payload and every render option, so any
        edit invalidates it.
        """
        panel_keys = [panel.get("cache_key", "") for panel in panels]
        try:
            if any(not panel_key for panel_key in panel_keys):
                raise TypeError("panel data is not hashable")
            hasher = _hashlib.blake2b(digest_size=16)
            _hash_value(hasher, (size, self.grid, panel_keys, options))
            key = hasher.digest()
        except (TypeError, ValueError):
            key = None
        if key is not None and self._render_cache is not None and self._render_cache[0] == key:
            return self._render_cache[1]
        data = _render(size, self.grid, panels, options)
        if key is not None:
            self._render_cache = (key, data)
        return data


def _savefig_request(fname: Any, format: Any, dpi: Any, bbox_inches: Any, transparent: Any, compression: Any,
                     metadata: Any, pil_kwargs: Any, default_dpi: Any) -> Any:
    """Validate savefig's output request: `(fmt, dpi, transparent, compression)`."""
    if transparent is None:
        transparent = bool(rcParams.get("savefig.transparent", False))
    metadata = _validate_savefig_mapping(metadata, "metadata")
    pil_kwargs = _validate_savefig_mapping(pil_kwargs, "pil_kwargs")
    if metadata:
        _ignored("savefig(metadata=...)")
    if pil_kwargs:
        _ignored("savefig(pil_kwargs=...)")
    dpi = _validate_dimension(dpi if dpi is not None else default_dpi, "dpi")
    if compression is not None:
        compression = str(compression).lower()
        if compression not in _COMPRESSIONS:
            raise ValueError(
                f"unsupported compression: {compression!r} "
                "(use 'fast', 'default', or 'best')"
            )
    if bbox_inches not in (None, "tight"):
        raise ValueError(f"unsupported bbox_inches: {bbox_inches!r} (use 'tight')")
    return _output_format(fname, format), dpi, transparent, compression


def _fit_aspect_cell(cell: Any, ratio: Any, fw: Any, fh: Any) -> Any:
    """Shrink a cell to `ratio` (height / width) and centre it in the cell.

    Matplotlib's default `adjustable="box"` keeps the axes box smaller than
    its subplotspec when the aspect locks it; the freed space is split evenly
    on both sides.
    """
    x, y, w, h = (float(v) for v in cell)
    width_in, height_in = w * fw, h * fh
    if ratio <= 0.0 or width_in <= 0.0 or height_in <= 0.0:
        return cell
    if height_in / width_in > ratio:
        height_in = width_in * ratio
    else:
        width_in = height_in / ratio
    return (x + (w - width_in / fw) / 2.0, y + (h - height_in / fh) / 2.0,
            width_in / fw, height_in / fh)


def _canvas_pixels(figsize: Any, dpi: Any) -> Any:
    """Pixel size for `figsize` at `dpi`, with the renderer's canvas limits."""
    # Matplotlib truncates fractional pixels here (`int(width * dpi)`), matching
    # its canvas; rounding made 6.4x4.8 in at 72 dpi 461x346 instead of 460x345.
    rw, rh = (int(v * dpi) for v in figsize)
    if rw < 1 or rh < 1:
        raise ValueError(f"figure dimensions ({rw}x{rh}) must be at least 1x1 pixels")
    if rw > _MAX_CANVAS_DIM or rh > _MAX_CANVAS_DIM:
        raise ValueError(
            f"figure dimension ({rw}x{rh}) exceeds maximum allowed dimension of {_MAX_CANVAS_DIM}px"
        )
    if rw * rh > _MAX_CANVAS_AREA:
        raise ValueError(
            f"total figure pixel count ({rw * rh}) exceeds maximum allowed ({_MAX_CANVAS_AREA}px)"
        )
    return rw, rh


def _write_output(fname: Any, data: Any) -> Any:
    """Return the encoded bytes, or write them to a path or file-like object."""
    if fname is None:
        return data
    if hasattr(fname, "write"):
        fname.write(data)
        return None
    with open(os.fspath(fname), "wb") as fh:
        fh.write(data)
    return None


def _subfigure_array(figure: Any, nrows: Any = 1, ncols: Any = 1, squeeze: Any = True, bounds: Any = (0.0, 0.0, 1.0, 1.0),
                     width_ratios: Any = None, height_ratios: Any = None, wspace: Any = None, hspace: Any = None,
                     **kwargs: Any) -> Any:
    """Lay out subfigures on a grid confined to `bounds`."""
    nrows, ncols = _validate_grid_shape(nrows, ncols)
    left, bottom, width, height = bounds
    gs = GridSpec(nrows, ncols, figure=figure, left=left, right=left + width,
                  bottom=bottom, top=bottom + height, wspace=wspace, hspace=hspace,
                  width_ratios=width_ratios, height_ratios=height_ratios)
    out = np.empty((nrows, ncols), dtype=object)
    for row in range(nrows):
        for col in range(ncols):
            out[row, col] = _SubFigure(figure, gs._bounds((row, row), (col, col)))
    if nrows * ncols == 1 and squeeze:
        return out[0, 0]
    return out.squeeze() if squeeze else out


class _SubFigure:
    """A rectangular view of a figure with its own subplot grid."""

    def __init__(self, figure: Any, bounds: Any) -> None:
        self.figure = figure
        self._bounds = tuple(bounds)
        self._zorder = 0

    def get_position(self) -> _Bbox:
        x, y, width, height = self._bounds
        return _Bbox(x, y, x + width, y + height)

    @property
    def canvas(self) -> Any: return self.figure.canvas

    def subplots(self, nrows: Any = 1, ncols: Any = 1, *, sharex: Any = False, sharey: Any = False,
                 squeeze: Any = True, width_ratios: Any = None, height_ratios: Any = None,
                 subplot_kw: Any = None, gridspec_kw: Any = None) -> Any:
        nrows, ncols = _validate_grid_shape(nrows, ncols)
        gridspec_kw = _with_ratios(gridspec_kw, width_ratios, height_ratios)
        x, y, width, height = self._bounds
        gs = GridSpec(nrows, ncols, figure=self.figure,
                      left=x, right=x + width, bottom=y, top=y + height,
                      **(gridspec_kw or {}))
        # Mark the grid so the constrained layout knows this one belongs to a
        # subfigure and must be solved inside the subfigure's rectangle.
        gs._subfigure = True
        subplot_kw = dict(subplot_kw or {})
        axs = [self.figure.add_subplot(gs[i], **subplot_kw)
               for i in range(nrows * ncols)]
        _share_axes(axs, (nrows, ncols), sharex, sharey)
        if len(axs) == 1 and squeeze:
            return axs[0]
        out = np.array(axs, dtype=object).reshape(nrows, ncols)
        return out.squeeze() if squeeze else out

    def add_subplot(self, *args: Any, **kwargs: Any) -> Any:
        if args and isinstance(args[0], SubplotSpec):
            return self.figure.add_subplot(*args, **kwargs)
        x, y, width, height = self._bounds
        gs = GridSpec(1, 1, figure=self.figure, left=x, right=x + width,
                      bottom=y, top=y + height)
        return self.figure.add_subplot(gs[0])

    def subfigures(self, nrows: Any = 1, ncols: Any = 1, squeeze: Any = True, wspace: Any = None,
                   hspace: Any = None, width_ratios: Any = None, height_ratios: Any = None,
                   **kwargs: Any) -> Any:
        return _subfigure_array(self.figure, nrows, ncols, squeeze=squeeze,
                                bounds=self._bounds, wspace=wspace, hspace=hspace,
                                width_ratios=width_ratios, height_ratios=height_ratios,
                                **kwargs)

    def add_subfigure(self, spec: Any = None, **kwargs: Any) -> Any:
        if isinstance(spec, SubplotSpec):
            return _SubFigure(self.figure, spec.get_position().bounds)
        return _SubFigure(self.figure, self._bounds)

    def colorbar(self, *args: Any, **kwargs: Any) -> Any: return self.figure.colorbar(*args, **kwargs)
    def text(self, *args: Any, **kwargs: Any) -> Any: return self.figure.text(*args, **kwargs)

    def suptitle(self, text: Any, x: Any = 0.5, y: Any = 0.98, fontsize: Any = None, **kwargs: Any) -> Any:
        left, bottom, width, height = self._bounds
        size = _font_size(fontsize, rcParams.get("figure.titlesize", 12.0))
        # The constrained layout keeps the panel grid below this title.
        self.figure._subfigure_titles[self._bounds] = size
        return self.figure.text(left + x * width, bottom + y * height, text,
                                ha="center", va="top", fontsize=size)

    def supxlabel(self, text: Any, x: Any = 0.5, y: Any = 0.01, fontsize: Any = None, **kwargs: Any) -> Any:
        left, bottom, width, height = self._bounds
        return self.figure.text(left + x * width, bottom + y * height, text,
                                ha="center", va="bottom", fontsize=fontsize, **kwargs)

    def supylabel(self, text: Any, x: Any = 0.02, y: Any = 0.5, fontsize: Any = None, **kwargs: Any) -> Any:
        left, bottom, width, height = self._bounds
        kwargs.setdefault("rotation", 90)
        return self.figure.text(left + x * width, bottom + y * height, text,
                                ha="center", va="bottom", fontsize=fontsize, **kwargs)

    def set_facecolor(self, color: Any) -> "_SubFigure": return self
    def set_zorder(self, zorder: Any) -> "_SubFigure": self._zorder = int(zorder); return self
    def get_zorder(self) -> int: return self._zorder


# The pyplot shims share a process-wide registry. The lock only protects the
# registry and current-figure selection; Figure objects remain independent, so
# the object-oriented API is the thread-safe path for concurrent work.
_figures: dict[int, Figure] = {}


# Bound by `_plotting` once every module is imported: importing
# these at module scope would create cycles between the modules.
if TYPE_CHECKING:
    from ._cm import _norm_values
    from ._config import rcParams
    from ._projections import PolarAxes, _get_projection_class

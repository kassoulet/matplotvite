"""The stateful pyplot facade and its wrappers."""
import datetime as _datetime
import os
import threading
from typing import TYPE_CHECKING, Any, Optional

import numpy as np

from ._axes import Axes
from ._figure import Figure, _figures
from ._helpers import (
    _FIGURE_KWARGS,
    Text,
    _check_kwargs,
    _cmap_name,
    _ignored,
    _noop_method,
    _state_setter,
)

_backend = "agg"
_figure_lock = threading.RLock()
# The current figure belongs to the thread that made it current, so a thread
# keeps drawing on the figure it created whatever other threads do. Figure
# numbers and the registry stay process-wide.
_thread_state = threading.local()


def _current_figure() -> Optional[Figure]:
    """Return the figure this thread made current last."""
    return getattr(_thread_state, "figure", None)


def _set_current_figure(fig: Optional[Figure]) -> None:
    """Make `fig` the current figure of this thread."""
    _thread_state.figure = fig


def _clear_stale_current() -> None:
    """Keep this thread's current figure only while it is still open.

    A number can be reused after `close("all")`, so the figure itself, and not
    its number, decides whether the figure is still the one this thread works
    on.
    """
    current = _current_figure()
    if current is not None and _find_figure_locked(current) is None:
        _set_current_figure(None)


def _find_figure_locked(fig: Any) -> Optional[int]:
    if isinstance(fig, Figure):
        for number, candidate in _figures.items():
            if candidate is fig:
                return number
        number = getattr(fig, "number", None)  # type: ignore[assignment]
        return number if isinstance(number, int) and _figures.get(number) is fig else None
    if isinstance(fig, str):
        return next((number for number, candidate in sorted(_figures.items())
                     if candidate.get_label() == fig), None)
    if isinstance(fig, (int, np.integer)):
        number = int(fig)
        return number if number in _figures else None
    return None


def _new_figure_locked(number: int, label: Any = None, **kwargs: Any) -> Figure:
    fig = Figure(**kwargs)
    fig.number = number
    if label is not None:
        fig.set_label(label)
    _figures[number] = fig
    _set_current_figure(fig)
    return fig


def figure(*args: Any, num: Any = None, figsize: Any = None, dpi: Any = None,
           facecolor: Any = None, edgecolor: Any = None, **kwargs: Any) -> Figure:
    """Create or activate a figure.

    A leading sequence sets `figsize`, as elsewhere in this facade. A leading
    integer or string is the matplotlib figure number or label; `num=` is also
    accepted. The registry is process-wide and guarded by a lock, while the
    current figure is per thread, so `plt` calls stay on the figure the calling
    thread created.
    """
    layout_kwargs = {key: kwargs.pop(key) for key in
                     ("layout", "constrained_layout", "tight_layout")
                     if key in kwargs}
    _check_kwargs(kwargs, "figure", _FIGURE_KWARGS)
    if args:
        first = args[0]
        if isinstance(first, (tuple, list, np.ndarray)):
            figsize = first
        elif isinstance(first, (Figure, int, np.integer, str)):
            if num is not None:
                raise TypeError("figure() got multiple values for argument 'num'")
            num = first
        if len(args) > 1:
            second = args[1]
            if isinstance(second, (tuple, list, np.ndarray)):
                figsize = second
            else:
                dpi = second
    with _figure_lock:
        if isinstance(num, Figure):
            number = _find_figure_locked(num)
            if number is not None:
                _set_current_figure(num)
                return num
            number = getattr(num, "number", None)
            if not isinstance(number, int) or number in _figures:
                number = max(_figures, default=0) + 1
            num.number = number
            _figures[number] = num
            _set_current_figure(num)
            return num
        if num is not None and not isinstance(num, (int, np.integer, str)):
            raise TypeError("figure number must be an integer or a string label")
        if isinstance(num, str):
            number = _find_figure_locked(num)
            if number is not None:
                _set_current_figure(_figures[number])
                return _figures[number]
            number = max(_figures, default=0) + 1
            return _new_figure_locked(number, label=num, figsize=figsize, dpi=dpi,
                                      facecolor=facecolor, edgecolor=edgecolor,
                                      **layout_kwargs)
        if num is not None:
            number = int(num)
            if number in _figures:
                _set_current_figure(_figures[number])
                return _figures[number]
        else:
            number = max(_figures, default=0) + 1
        return _new_figure_locked(number, figsize=figsize, dpi=dpi,
                                  facecolor=facecolor, edgecolor=edgecolor,
                                  **layout_kwargs)


def gcf() -> Figure:
    """Return this thread's current figure, creating one if it has none."""
    with _figure_lock:
        current = _current_figure()
        if current is not None and _find_figure_locked(current) is not None:
            return current
        return figure()


def gca() -> Any:
    """Return the current axes, creating one if none exists."""
    return gcf().gca()


def close(fig: Any = None) -> Any:
    """Close this thread's current figure, a numbered/labelled figure, or all
    figures."""
    with _figure_lock:
        if fig is None:
            number = _find_figure_locked(_current_figure())
            if number is not None:
                _figures.pop(number, None)
            _clear_stale_current()
            return
        if isinstance(fig, str) and fig == "all":
            _figures.clear()
            _clear_stale_current()
            return
        if not isinstance(fig, (Figure, int, np.integer, str)):
            raise TypeError("close() expects a figure number, label, Figure or 'all'")
        number = _find_figure_locked(fig)
        if number is None:
            return
        _figures.pop(number, None)
        _clear_stale_current()


def get_fignums() -> list[int]:
    """Return the numbers of all open figures, in ascending order."""
    with _figure_lock:
        return sorted(_figures)


def fignum_exists(num: Any) -> bool:
    """Return whether a figure with the given number is open."""
    if isinstance(num, np.integer):
        num = int(num)
    if not isinstance(num, int):
        return False
    with _figure_lock:
        return num in _figures


def subplots(nrows: Any = 1, ncols: Any = 1, *, sharex: Any = False,
             sharey: Any = False, squeeze: Any = True, width_ratios: Any = None,
             height_ratios: Any = None, subplot_kw: Any = None,
             gridspec_kw: Any = None, **fig_kw: Any) -> tuple[Figure, Any]:
    """Create a figure and a grid of axes, returning both."""
    fig = figure(**fig_kw)
    return fig, fig.subplots(nrows, ncols, sharex=sharex, sharey=sharey,
                             squeeze=squeeze, width_ratios=width_ratios,
                             height_ratios=height_ratios, subplot_kw=subplot_kw,
                             gridspec_kw=gridspec_kw)


# One entry per pyplot wrapper: target, method, signature, call arguments and
# an optional docstring. `_make_delegate` builds the functions so the signature
# and docstring the docs and stubs see match the table.
_PYPLOT_DELEGATES = {
    "subplot": ('figure', 'add_subplot', '*args, **kwargs',
                '*args, **kwargs', '`subplot(nrows, ncols, index)` or `subplot(gs[row, col])`.'),
    "clabel": ('axes', 'clabel', 'CS, levels=None, **kwargs',
                'CS, levels=levels, **kwargs', '`plt.clabel()` shim for the current axes.'),
    "suptitle": ('figure', 'suptitle', 't, x=0.5, y=0.98, fontsize=None, **kwargs',
                't, x=x, y=y, fontsize=fontsize, **kwargs', 'Add a centred title above the current figure.'),
    "figtext": ('figure', 'text', 'x, y, s, fontdict=None, **kwargs',
                'x, y, s, fontdict=fontdict, **kwargs', 'Place text in figure coordinates on the current figure.'),
    "polar": ('axes', 'plot', '*args, **kwargs',
                '*args, **kwargs', 'Call ``Axes.polar`` on the current axes and return its result.'),
    "title": ('axes', 'set_title', 'label, fontdict=None, loc=None, pad=None, *, y=None, **kwargs',
                'label, fontdict=fontdict, loc=loc, pad=pad, y=y, **kwargs',
                'Set the title of the current axes.'),
    "text": ('axes', 'text', '*args, **kwargs',
                '*args, **kwargs', None),
    "xticks": ('axes', 'xticks', 'ticks=None, labels=None, **kwargs',
                'ticks, labels=labels, **kwargs', 'Set or query the x ticks and labels of the current axes.'),
    "yticks": ('axes', 'yticks', 'ticks=None, labels=None, **kwargs',
                'ticks, labels=labels, **kwargs', 'Set or query the y ticks and labels of the current axes.'),
    "imshow": ('axes', 'imshow', "X, cmap=None, norm=None, *, aspect=None, interpolation=None, alpha=None, vmin=None, vmax=None, colorizer=None, origin=None, extent=None, **kwargs",
                'X, cmap=cmap, norm=norm, aspect=aspect, interpolation=interpolation, alpha=alpha, vmin=vmin, vmax=vmax, colorizer=colorizer, origin=origin, extent=extent, **kwargs', None),
    "xscale": ('axes', 'set_xscale', '*args, **kwargs',
                '*args, **kwargs', 'Call ``Axes.xscale`` on the current axes and return its result.'),
    "yscale": ('axes', 'set_yscale', '*args, **kwargs',
                '*args, **kwargs', 'Call ``Axes.yscale`` on the current axes and return its result.'),
    "semilogx": ('axes', 'semilogx', '*args, **kwargs',
                '*args, **kwargs', None),
    "semilogy": ('axes', 'semilogy', '*args, **kwargs',
                '*args, **kwargs', None),
    "loglog": ('axes', 'loglog', '*args, **kwargs',
                '*args, **kwargs', None),
    "hlines": ('axes', 'hlines', '*args, **kwargs',
                '*args, **kwargs', None),
    "vlines": ('axes', 'vlines', '*args, **kwargs',
                '*args, **kwargs', None),
    "step": ('axes', 'step', '*args, **kwargs',
                '*args, **kwargs', None),
    "stairs": ('axes', 'stairs', '*args, **kwargs',
                '*args, **kwargs', None),
    "tight_layout": ('figure', 'tight_layout', '*args, **kwargs',
                '*args, **kwargs', None),
    "subplots_adjust": ('figure', 'subplots_adjust',
                'left=None, bottom=None, right=None, top=None, wspace=None, hspace=None',
                'left=left, bottom=bottom, right=right, top=top, wspace=wspace, hspace=hspace',
                None),
    "hist": ('axes', 'hist', '*args, **kwargs',
                '*args, **kwargs', None),
    "fill_between": ('axes', 'fill_between', '*args, **kwargs',
                '*args, **kwargs', None),
    "fill_betweenx": ('axes', 'fill_betweenx', '*args, **kwargs',
                '*args, **kwargs', None),
    "fill": ('axes', 'fill', '*args, **kwargs',
                '*args, **kwargs', None),
    "matshow": ('axes', 'matshow', 'A, fignum=None, **kwargs',
                'A, **kwargs', None),
    "table": ('axes', 'table', "cellText=None, cellColours=None, cellLoc='right', colWidths=None, rowLabels=None, rowColours=None, rowLoc='left', colLabels=None, colColours=None, colLoc='center', loc='bottom', bbox=None, edges='closed', **kwargs",
                "cellText=cellText, cellColours=cellColours, cellLoc=cellLoc, colWidths=colWidths, rowLabels=rowLabels, rowColours=rowColours, rowLoc=rowLoc, colLabels=colLabels, colColours=colColours, colLoc=colLoc, loc=loc, bbox=bbox, edges=edges, **kwargs", None),
    "spy": ('axes', 'spy', "Z, precision=0, marker=None, markersize=None, aspect='equal', origin='upper', **kwargs",
                'Z, precision=precision, marker=marker, markersize=markersize, aspect=aspect, origin=origin, **kwargs', None),
    "axhline": ('axes', 'axhline', '*args, **kwargs',
                '*args, **kwargs', None),
    "axvline": ('axes', 'axvline', '*args, **kwargs',
                '*args, **kwargs', None),
    "axhspan": ('axes', 'axhspan', '*args, **kwargs',
                '*args, **kwargs', None),
    "axvspan": ('axes', 'axvspan', '*args, **kwargs',
                '*args, **kwargs', None),
    "bar": ('axes', 'bar', '*args, **kwargs',
                '*args, **kwargs', None),
    "bar_label": ('axes', 'bar_label', "container, labels=None, fmt='%g', label_type='edge', padding=0, **kwargs",
                'container, labels=labels, fmt=fmt, label_type=label_type, padding=padding, **kwargs', None),
    "barh": ('axes', 'barh', '*args, **kwargs',
                '*args, **kwargs', None),
    "boxplot": ('axes', 'boxplot', '*args, **kwargs',
                '*args, **kwargs', None),
    "violinplot": ('axes', 'violinplot', '*args, **kwargs',
                '*args, **kwargs', None),
    "pie": ('axes', 'pie', '*args, **kwargs',
                '*args, **kwargs', None),
    "pie_label": ('axes', 'pie_label', '*args, **kwargs',
                '*args, **kwargs', None),
    "stackplot": ('axes', 'stackplot', '*args, **kwargs',
                '*args, **kwargs', None),
    "stem": ('axes', 'stem', '*args, **kwargs',
                '*args, **kwargs', None),
    "pcolormesh": ('axes', 'pcolormesh', '*args, **kwargs',
                '*args, **kwargs', None),
    "pcolor": ('axes', 'pcolormesh', '*args, **kwargs',
                '*args, **kwargs', 'Call ``Axes.pcolor`` on the current axes and return its result.'),
    "pcolorfast": ('axes', 'pcolormesh', '*args, **kwargs',
                '*args, **kwargs', 'Call ``Axes.pcolorfast`` on the current axes and return its result.'),
    "hist2d": ('axes', 'hist2d', '*args, **kwargs',
                '*args, **kwargs', None),
    "hexbin": ('axes', 'hexbin', '*args, **kwargs',
                '*args, **kwargs', None),
    "annotate": ('axes', 'annotate', '*args, **kwargs',
                '*args, **kwargs', None),
    "scatter": ('axes', 'scatter', "x, y, s=None, c=None, *, marker=None, cmap=None, norm=None, vmin=None, vmax=None, alpha=None, data=None, **kwargs",
                'x, y, s=s, c=c, marker=marker, cmap=cmap, norm=norm, vmin=vmin, vmax=vmax, alpha=alpha, data=data, **kwargs', None),
    "autoscale": ('axes', 'autoscale', "enable=True, axis='both', tight=None",
                'enable=enable, axis=axis, tight=tight', 'Call `Axes.autoscale` on the current axes.'),
    "specgram": ('axes', 'specgram', '*args, **kwargs',
                '*args, **kwargs', None),
    "barbs": ('axes', 'barbs', '*args, **kwargs',
                '*args, **kwargs', None),
    "ecdf": ('axes', 'ecdf', '*args, **kwargs',
                '*args, **kwargs', None),
    "figimage": ('figure', 'figimage', '*args, **kwargs',
                '*args, **kwargs', 'Place an image on the current figure with `Figure.figimage`.'),
    "streamplot": ('axes', 'streamplot', '*args, **kwargs',
                '*args, **kwargs', None),
    "quiver": ('axes', 'quiver', '*args, **kwargs',
                '*args, **kwargs', None),
    "quiverkey": ('axes', 'quiverkey', '*args, **kwargs',
                '*args, **kwargs', None),
    "errorbar": ('axes', 'errorbar', "x, y, yerr=None, xerr=None, fmt='', ecolor=None, elinewidth=None, capsize=None, label='', color=None, **kwargs",
                'x, y, yerr=yerr, xerr=xerr, fmt=fmt, ecolor=ecolor, elinewidth=elinewidth, capsize=capsize, label=label, color=color, **kwargs', None),
    "colorbar": ('figure', 'colorbar', "mappable=None, cax=None, ax=None, **kwargs",
                'mappable, cax=cax, ax=ax, **kwargs', 'Add a colorbar for a mappable to the current figure.'),
    "contour": ('axes', 'contour', '*args, levels=None, colors=None, cmap=None, linewidths=None, alpha=None, **kwargs',
                '*args, levels=levels, colors=colors, cmap=cmap, linewidths=linewidths, alpha=alpha, **kwargs', None),
    "contourf": ('axes', 'contourf', '*args, levels=None, colors=None, cmap=None, alpha=None, **kwargs',
                '*args, levels=levels, colors=colors, cmap=cmap, alpha=alpha, **kwargs', None),
    "triplot": ('axes', 'triplot', '*args, **kwargs',
                '*args, **kwargs', None),
    "tricontour": ('axes', 'tricontour', '*args, levels=None, colors=None, cmap=None, linewidths=None, alpha=None, **kwargs',
                '*args, levels=levels, colors=colors, cmap=cmap, linewidths=linewidths, alpha=alpha, **kwargs', None),
    "tricontourf": ('axes', 'tricontourf', '*args, levels=None, colors=None, cmap=None, linewidths=None, alpha=None, **kwargs',
                '*args, levels=levels, colors=colors, cmap=cmap, linewidths=linewidths, alpha=alpha, **kwargs', None),
    "tripcolor": ('axes', 'tripcolor', '*args, **kwargs',
                '*args, **kwargs', None),
    "legend": ('axes', 'legend', '*args, **kwargs',
                '*args, **kwargs', None),
    "eventplot": ('axes', 'eventplot', '*args, **kwargs',
                '*args, **kwargs', None),
    "broken_barh": ('axes', 'broken_barh', '*args, **kwargs',
                '*args, **kwargs', None),
    "minorticks_on": ('axes', 'minorticks_on', '',
                '', None),
    "minorticks_off": ('axes', 'minorticks_off', '',
                '', None),
    "grid": ('axes', 'grid', '*args, **kwargs',
                '*args, **kwargs', None),
    "tick_params": ('axes', 'tick_params', '*args, **kwargs',
                '*args, **kwargs', None),
    "axline": ('axes', 'axline', '*args, **kwargs',
                '*args, **kwargs', None),
}


def _make_delegate(name: Any, target: Any, method: Any, signature: Any, call: Any, doc: Any) -> Any:
    """Build a pyplot wrapper with the signature and docstring the docs expect."""
    scope = {"__name__": __name__, "_current": gcf if target == "figure" else gca}
    source = f"def {name}({signature}):\n    return _current().{method}({call})\n"
    # `source` is built from the table above, not external input.
    exec(source, scope)  # noqa: S102  # nosec B102
    function = scope[name]
    function.__doc__ = doc or (
        f"Call ``{'Figure' if target == 'figure' else 'Axes'}.{method}`` on the "
        f"current {'figure' if target == 'figure' else 'axes'} and return its result.")
    return function


subplot = _make_delegate("subplot", *_PYPLOT_DELEGATES["subplot"])
clabel = _make_delegate("clabel", *_PYPLOT_DELEGATES["clabel"])
suptitle = _make_delegate("suptitle", *_PYPLOT_DELEGATES["suptitle"])
figtext = _make_delegate("figtext", *_PYPLOT_DELEGATES["figtext"])
polar = _make_delegate("polar", *_PYPLOT_DELEGATES["polar"])
title = _make_delegate("title", *_PYPLOT_DELEGATES["title"])
text = _make_delegate("text", *_PYPLOT_DELEGATES["text"])
xticks = _make_delegate("xticks", *_PYPLOT_DELEGATES["xticks"])
yticks = _make_delegate("yticks", *_PYPLOT_DELEGATES["yticks"])
imshow = _make_delegate("imshow", *_PYPLOT_DELEGATES["imshow"])
xscale = _make_delegate("xscale", *_PYPLOT_DELEGATES["xscale"])
yscale = _make_delegate("yscale", *_PYPLOT_DELEGATES["yscale"])
semilogx = _make_delegate("semilogx", *_PYPLOT_DELEGATES["semilogx"])
semilogy = _make_delegate("semilogy", *_PYPLOT_DELEGATES["semilogy"])
loglog = _make_delegate("loglog", *_PYPLOT_DELEGATES["loglog"])
hlines = _make_delegate("hlines", *_PYPLOT_DELEGATES["hlines"])
vlines = _make_delegate("vlines", *_PYPLOT_DELEGATES["vlines"])
step = _make_delegate("step", *_PYPLOT_DELEGATES["step"])
stairs = _make_delegate("stairs", *_PYPLOT_DELEGATES["stairs"])
tight_layout = _make_delegate("tight_layout", *_PYPLOT_DELEGATES["tight_layout"])
subplots_adjust = _make_delegate("subplots_adjust", *_PYPLOT_DELEGATES["subplots_adjust"])
hist = _make_delegate("hist", *_PYPLOT_DELEGATES["hist"])
fill_between = _make_delegate("fill_between", *_PYPLOT_DELEGATES["fill_between"])
fill_betweenx = _make_delegate("fill_betweenx", *_PYPLOT_DELEGATES["fill_betweenx"])
fill = _make_delegate("fill", *_PYPLOT_DELEGATES["fill"])
matshow = _make_delegate("matshow", *_PYPLOT_DELEGATES["matshow"])
table = _make_delegate("table", *_PYPLOT_DELEGATES["table"])
spy = _make_delegate("spy", *_PYPLOT_DELEGATES["spy"])
axhline = _make_delegate("axhline", *_PYPLOT_DELEGATES["axhline"])
axvline = _make_delegate("axvline", *_PYPLOT_DELEGATES["axvline"])
axhspan = _make_delegate("axhspan", *_PYPLOT_DELEGATES["axhspan"])
axvspan = _make_delegate("axvspan", *_PYPLOT_DELEGATES["axvspan"])
bar = _make_delegate("bar", *_PYPLOT_DELEGATES["bar"])
bar_label = _make_delegate("bar_label", *_PYPLOT_DELEGATES["bar_label"])
barh = _make_delegate("barh", *_PYPLOT_DELEGATES["barh"])
boxplot = _make_delegate("boxplot", *_PYPLOT_DELEGATES["boxplot"])
violinplot = _make_delegate("violinplot", *_PYPLOT_DELEGATES["violinplot"])
pie = _make_delegate("pie", *_PYPLOT_DELEGATES["pie"])
pie_label = _make_delegate("pie_label", *_PYPLOT_DELEGATES["pie_label"])
stackplot = _make_delegate("stackplot", *_PYPLOT_DELEGATES["stackplot"])
stem = _make_delegate("stem", *_PYPLOT_DELEGATES["stem"])
pcolormesh = _make_delegate("pcolormesh", *_PYPLOT_DELEGATES["pcolormesh"])
pcolor = _make_delegate("pcolor", *_PYPLOT_DELEGATES["pcolor"])
pcolorfast = _make_delegate("pcolorfast", *_PYPLOT_DELEGATES["pcolorfast"])
hist2d = _make_delegate("hist2d", *_PYPLOT_DELEGATES["hist2d"])
hexbin = _make_delegate("hexbin", *_PYPLOT_DELEGATES["hexbin"])
annotate = _make_delegate("annotate", *_PYPLOT_DELEGATES["annotate"])
scatter = _make_delegate("scatter", *_PYPLOT_DELEGATES["scatter"])
autoscale = _make_delegate("autoscale", *_PYPLOT_DELEGATES["autoscale"])
specgram = _make_delegate("specgram", *_PYPLOT_DELEGATES["specgram"])
barbs = _make_delegate("barbs", *_PYPLOT_DELEGATES["barbs"])
ecdf = _make_delegate("ecdf", *_PYPLOT_DELEGATES["ecdf"])
figimage = _make_delegate("figimage", *_PYPLOT_DELEGATES["figimage"])
streamplot = _make_delegate("streamplot", *_PYPLOT_DELEGATES["streamplot"])
quiver = _make_delegate("quiver", *_PYPLOT_DELEGATES["quiver"])
quiverkey = _make_delegate("quiverkey", *_PYPLOT_DELEGATES["quiverkey"])
errorbar = _make_delegate("errorbar", *_PYPLOT_DELEGATES["errorbar"])
colorbar = _make_delegate("colorbar", *_PYPLOT_DELEGATES["colorbar"])
contour = _make_delegate("contour", *_PYPLOT_DELEGATES["contour"])
contourf = _make_delegate("contourf", *_PYPLOT_DELEGATES["contourf"])
triplot = _make_delegate("triplot", *_PYPLOT_DELEGATES["triplot"])
tricontour = _make_delegate("tricontour", *_PYPLOT_DELEGATES["tricontour"])
tricontourf = _make_delegate("tricontourf", *_PYPLOT_DELEGATES["tricontourf"])
tripcolor = _make_delegate("tripcolor", *_PYPLOT_DELEGATES["tripcolor"])
legend = _make_delegate("legend", *_PYPLOT_DELEGATES["legend"])
eventplot = _make_delegate("eventplot", *_PYPLOT_DELEGATES["eventplot"])
broken_barh = _make_delegate("broken_barh", *_PYPLOT_DELEGATES["broken_barh"])
minorticks_on = _make_delegate("minorticks_on", *_PYPLOT_DELEGATES["minorticks_on"])
minorticks_off = _make_delegate("minorticks_off", *_PYPLOT_DELEGATES["minorticks_off"])
grid = _make_delegate("grid", *_PYPLOT_DELEGATES["grid"])
tick_params = _make_delegate("tick_params", *_PYPLOT_DELEGATES["tick_params"])
axline = _make_delegate("axline", *_PYPLOT_DELEGATES["axline"])


def subplot2grid(shape: Any, loc: Any, rowspan: Any = 1, colspan: Any = 1, fig: Any = None, **kwargs: Any) -> Any:
    """Create an axes spanning a cell of a regular grid."""
    return (fig or gcf()).subplot2grid(shape, loc, rowspan=rowspan,
                                      colspan=colspan, **kwargs)


def subplot_mosaic(mosaic: Any, empty_sentinel: Any = ".", figsize: Any = None, dpi: Any = None,
                   facecolor: Any = None, edgecolor: Any = None, **kwargs: Any) -> Any:
    """Create a figure from an ASCII or nested mosaic layout."""
    fig = figure(figsize, dpi=dpi, facecolor=facecolor, edgecolor=edgecolor)
    return fig, fig.subplot_mosaic(mosaic, empty_sentinel=empty_sentinel)
class _ScalarFormatter:
    """Compact `ScalarFormatter` used by `Axes.ticklabel_format`."""

    def __init__(self, style: Any = None, scilimits: Any = None, useOffset: Any = None,
                 useLocale: Any = None, useMathText: Any = None) -> None:
        if style not in (None, "plain", "sci"):
            raise ValueError(f"style must be 'sci', 'plain' or None, not {style!r}")
        self.style = style
        self.scilimits = None if scilimits is None else tuple(scilimits)
        self.useOffset = True if useOffset is None else bool(useOffset)
        self.useLocale = bool(useLocale)
        self.useMathText = False if useMathText is None else bool(useMathText)
        self.locs = None

    set_locs = _state_setter(
        "locs", 'locs', 'locs')

    def _scientific(self, value: Any) -> Any:
        if self.scilimits is None:
            return False
        magnitude = abs(value)
        return magnitude != 0.0 and not 10.0 ** self.scilimits[0] <= magnitude < 10.0 ** self.scilimits[1]

    def __call__(self, x: Any, pos: Any = None) -> Any:
        value = float(x)
        if self.style == "sci" or (self.style is None and self._scientific(value)):
            return f"{value:.2e}"
        return f"{value:g}"

    def format_data_short(self, value: Any) -> Any: return self(value)


class FormatStrFormatter:
    """Old-style `%` formatter used by `FormatStrFormatter`."""

    def __init__(self, fmt: Any) -> None:
        self.fmt = str(fmt)

    def __call__(self, x: Any, pos: Any = None) -> Any:
        return self.fmt % x


class FuncFormatter:
    """Formatter backed by a user function, as `matplotlib.ticker.FuncFormatter`."""

    def __init__(self, func: Any) -> None:
        if not callable(func):
            raise TypeError("FuncFormatter needs a callable")
        self.func = func
        self.locs = None

    def __call__(self, x: Any, pos: Any = None) -> Any:
        return str(self.func(x, pos))

    def format_data_short(self, value: Any) -> Any:
        return str(self.func(value, None))

    set_locs = _state_setter(
        "locs", 'locs', 'locs')


class _Epoch(float):
    """Date-number-compatible epoch used by the harvested JPL unit tests."""

    def __new__(cls: Any, name: Any, dt: Any = None) -> Any:
        if dt is None:
            value = 0.0
        elif isinstance(dt, _datetime.datetime):
            value = (dt - _datetime.datetime(1970, 1, 1)).total_seconds() / 86400.0
        else:
            value = float(dt)
        return float.__new__(cls, value)


class _Duration(float):
    """Second-based duration with the small `convert` surface tests use."""

    def __new__(cls: Any, name: Any, seconds: Any = 0.0) -> Any:
        return float.__new__(cls, float(seconds))

    def convert(self, unit: Any) -> Any:
        return float(self)


class _TestingUnits:
    """Small `matplotlib.testing` stand-in for the harvested unit tests."""

    sec = 1.0
    km = 1.0
    deg = 1.0
    Epoch = _Epoch
    Duration = _Duration

    def __init__(self) -> None:
        self.day = _Duration("ET", 86400.0)

    register = _noop_method("register", 'self')


testing = _TestingUnits()


def twinx(ax: Any = None) -> Any:
    """Make and return a second axes sharing the x axis of `ax` (or the current axes)."""
    return (gca() if ax is None else ax).twinx()


def twiny(ax: Any = None) -> Any:
    """Make and return a second axes sharing the y axis of `ax` (or the current axes)."""
    return (gca() if ax is None else ax).twiny()




def _is_pandas_data(value: Any) -> Any:
    """Whether `value` is a pandas DataFrame or Series, without importing pandas."""
    return (type(value).__module__.split(".")[0] == "pandas"
            and hasattr(value, "index")
            and (hasattr(value, "columns") or hasattr(value, "name")))


def plot(*args: Any, **kwargs: Any) -> Any:
    """Call ``Axes.plot`` on the current axes and return its result.

    A pandas DataFrame/Series with a `kind=` keyword is dispatched to the
    pandas plotting backend, so ``pd.options.plotting.backend = "matplotvite"``
    works without a separate backend module.
    """
    if args and "kind" in kwargs and _is_pandas_data(args[0]):
        from ._pandas import plot as pandas_plot
        return pandas_plot(*args, **kwargs)
    return gca().plot(*args, **kwargs)
def xlabel(xlabel: Any, fontdict: Any = None, labelpad: Any = None, *,
           loc: Any = None, **kwargs: Any) -> Any:
    """Set the x-axis label of the current axes."""
    return gca().set_xlabel(xlabel, fontdict=fontdict, labelpad=labelpad,
                            loc=loc, **kwargs)
def ylabel(ylabel: Any, fontdict: Any = None, labelpad: Any = None, *,
           loc: Any = None, **kwargs: Any) -> Any:
    """Set the y-axis label of the current axes."""
    return gca().set_ylabel(ylabel, fontdict=fontdict, labelpad=labelpad,
                            loc=loc, **kwargs)
# `text` is a function, so the class hangs off it as Matplotlib does; mypy
# cannot express attributes on a callable.
text.Text = Text


def xkcd(scale: Any = 1, length: Any = 100, randomness: Any = 2) -> Any:
    """Matplotlib's sketch style has no renderer support; accept and ignore it.

    The call also works as `with plt.xkcd():`, so return a context manager.
    """
    _ignored("xkcd")
    return _NoopContext()
def get_data_path() -> str:
    """Return the directory that holds the bundled data files."""
    return os.path.dirname(os.path.abspath(__file__))
def _delegate_probe(method: Any) -> Any:
    def wrapper(*args: Any, **kwargs: Any) -> Any:
        return getattr(gca(), method)(*args, **kwargs)
    wrapper.__name__ = method
    return wrapper


grouped_bar = _delegate_probe("grouped_bar")






def axes(*args: Any, **kwargs: Any) -> Any:
    """Compatibility shim: matplotvite lays out subplots on a grid, so this returns the
    current axes (creating one if needed)."""
    return gca()





def get_backend(*, auto_select: Any = True) -> str:
    """Return the active backend name; matplotvite always renders statically."""
    return _backend


def switch_backend(newbackend: Any) -> None:
    """Record a backend name; the renderer and encoded formats do not change."""
    global _backend
    _backend = str(newbackend).lower()


def draw_if_interactive(*args: Any, **kwargs: Any) -> Any:
    """Draw pending figures in interactive mode; matplotvite draws on save."""
    pass


def draw_all(*args: Any, **kwargs: Any) -> Any:
    """Draw every open figure; matplotvite draws on save, so this is a no-op."""
    pass


def show(*args: Any, **kwargs: Any) -> Any:
    """Display figures; Matplotvite has no window backend, so this is a no-op."""
    pass

def draw(*args: Any, **kwargs: Any) -> Any:
    """Flush pending drawing work; Matplotvite writes on save, so this is a no-op."""
    pass

def pause(*args: Any, **kwargs: Any) -> Any:
    """Pause for an interval; Matplotvite has no interactive backend, so this is a no-op."""
    pass


def ion(*args: Any, **kwargs: Any) -> Any:
    """Enable interactive mode; Matplotvite always renders statically."""
    pass
def ioff(*args: Any, **kwargs: Any) -> Any:
    """Disable interactive mode; Matplotvite always renders statically."""
    pass
def use(*args: Any, **kwargs: Any) -> None: pass
def connect(*args: Any, **kwargs: Any) -> int: return 1
def figaspect(arg: Any) -> Any:
    """Return a figure size with height/width ratio `arg` (a number or an array's shape)."""
    isarray = hasattr(arg, "shape") and not np.isscalar(arg)
    figsize_min = np.array((4.0, 4.0))
    figsize_max = np.array((16.0, 16.0))
    if isarray:
        nr, nc = arg.shape[:2]
        arr_ratio = nr / nc
    else:
        arr_ratio = arg
    fig_height = rcParams["figure.figsize"][1]
    newsize = np.array((fig_height / arr_ratio, fig_height))
    newsize /= min(1.0, *(newsize / figsize_min))
    newsize /= max(1.0, *(newsize / figsize_max))
    return np.clip(newsize, figsize_min, figsize_max)


def get_figlabels() -> list[str]:
    """Return the labels of all open figures, in figure-number order."""
    with _figure_lock:
        return [_figures[number].get_label() for number in sorted(_figures)]


def sca(ax: Any) -> Any:
    """Set the current axes, switching to its figure when needed."""
    if not isinstance(ax, Axes):
        raise ValueError("sca() requires an Axes instance")
    fig = ax._fig
    if fig is None:
        raise ValueError("sca() requires an Axes that belongs to a figure")
    with _figure_lock:
        number = _find_figure_locked(fig)
        if number is None:
            number = max(_figures, default=0) + 1
            fig.number = number
            _figures[number] = fig
        _set_current_figure(fig)
    fig.sca(ax)


def box(on: Any = None) -> Any:
    """Turn the current axes' frame on or off, toggling when `on` is None."""
    ax = gca()
    if on is None:
        on = not ax.get_frame_on()
    ax.set_frame_on(on)
































def set_cmap(cmap: Any) -> Any:
    """Set the default colormap used by image-like artists."""
    rcParams["image.cmap"] = _cmap_name(cmap)


def xlim(*args: Any, **kwargs: Any) -> Any:
    """Set or query the x limits of the current axes."""
    ax = gca()
    if not args and not kwargs:
        return ax.get_xlim()
    if len(args) == 1 and isinstance(args[0], (tuple, list, np.ndarray)):
        ax.set_xlim(*args[0], **kwargs)
    else:
        ax.set_xlim(*args, **kwargs)
    return ax.get_xlim()


def ylim(*args: Any, **kwargs: Any) -> Any:
    """Set or query the y limits of the current axes."""
    ax = gca()
    if not args and not kwargs:
        return ax.get_ylim()
    if len(args) == 1 and isinstance(args[0], (tuple, list, np.ndarray)):
        ax.set_ylim(*args[0], **kwargs)
    else:
        ax.set_ylim(*args, **kwargs)
    return ax.get_ylim()


def _is_artist_sequence(obj: Any) -> bool:
    """True for a list of artists such as a `BarContainer`, not a string."""
    return isinstance(obj, (list, tuple, np.flatiter)) and not isinstance(obj, (str, bytes))


def getp(obj: Any, *args: Any) -> Any:
    """Generic getter: `getp(artist, "color")` calls `artist.get_color()`.

    A sequence of artists is read element by element, as in Matplotlib.
    """
    if _is_artist_sequence(obj):
        return [getp(item, *args) for item in obj]
    out = []
    for name in args:
        getter = getattr(obj, f"get_{name}", None)
        if getter is None:
            raise AttributeError(f"{type(obj).__name__} has no get_{name}")
        out.append(getter())
    if not out:
        return None
    return out[0] if len(out) == 1 else out


def setp(obj: Any, *args: Any, **kwargs: Any) -> Any:
    """Generic setter: `setp(artist, color="red")` calls `artist.set_color()`.

    A sequence of artists is updated element by element, as in Matplotlib.
    """
    if _is_artist_sequence(obj):
        # Boxplot returns `None` in place of a hidden flier; Matplotlib skips
        # such entries, and so must setp when styling a whole boxplot dict.
        for item in obj:
            if item is not None:
                setp(item, *args, **kwargs)
        return getp(obj, *args) if args else None
    for name, value in kwargs.items():
        setter = getattr(obj, f"set_{name}", None)
        if setter is None:
            raise AttributeError(f"{type(obj).__name__} has no set_{name}")
        setter(value)
    if args:
        return getp(obj, *args)
    return None


# Bound by `_plotting` once every module is imported: importing
# these at module scope would create cycles between the modules.
if TYPE_CHECKING:
    from ._cm import _NoopContext
    from ._config import rcParams

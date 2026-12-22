"""Axes mixin for lines, bars, fills and categorical plots."""
from typing import TYPE_CHECKING, Any

import numpy as np

from ._artists import Line2D, _GroupedBarResult, _spectral_estimates
from ._containers import (
    _BarContainer,
    _BarHandle,
    _FillHandle,
    _LineGroupHandle,
    _LineHandle,
    _PieResult,
    _ScatterHandle,
    _StemContainer,
    _Wedge,
)
from ._helpers import (
    _BAR_KWARGS,
    _CYCLE,
    _FMT_COLORS,
    _HIST_KWARGS,
    _LINE2D_KWARGS,
    _PATCH_KWARGS,
    _SCATTER_KWARGS,
    _as_list,
    _check_kwargs,
    _cmap_name,
    _ignored,
    _looks_like_categories,
    _TextLabel,
    _validate_bins,
    _validate_linestyle,
)
from ._plot_helpers import (
    _STYLE_ALPHAS,
    _STYLE_LINESTYLES,
    _STYLE_MARKERS,
    _group_column,
    _group_name,
    _hue_groups,
    _style_value,
)


def _group_title(hue: Any, style: Any) -> Any:
    """Legend title for `hue=`/`style=`: the first one given as a column name."""
    for argument in (hue, style):
        if isinstance(argument, str):
            return argument
    return None


_AXES_ARTIST_PROPS = frozenset(
    ["agg_filter", "alpha", "animated", "clip_box", "clip_on", "clip_path", "gid", "in_layout", "label", "path_effects", "picker", "rasterized", "sketch_params", "snap", "url", "visible", "zorder"]
)



def _fill_style(kwargs: dict[str, Any]) -> tuple[Any, Any, str]:
    """The colour, alpha and label a fill takes from Matplotlib's `**kwargs`."""
    color = kwargs.get("color", kwargs.get("facecolor", kwargs.get("fc")))
    label = kwargs.get("label")
    return color, kwargs.get("alpha"), "" if label is None else str(label)

class _AxesMixinBase:
    """The `Axes` surface the plotting mixins share.

    The state below is created by `Axes.__init__` and updated by the plot
    families; the methods are implemented by `Axes` or by one of the mixins.
    Declaring them here gives the mixins a real contract instead of a blanket
    `__getattr__` that made every member `Any`.
    """

    # Artist and label state filled in by `Axes.__init__` and the plot calls.
    annotations: list[Any]
    arrows: list[Any]
    bars: list[Any]
    contours: list[Any]
    errors: list[Any]
    hspans: list[Any]
    images: list[Any]
    lines: list[Any]
    scatter_pts: list[Any]
    texts: list[Any]
    vspans: list[Any]
    _axlines: list[Any]
    _hline_refs: list[Any]
    _vline_refs: list[Any]
    legend_labels: list[Any]
    # Axis, grid and legend configuration.
    _inverted: list[bool]
    _sticky_x: list[Any]
    _sticky_y: list[Any]
    _yside: str
    grid_axis: str
    grid_minor_show: bool
    show_grid: bool
    show_legend: bool
    tick_params_box: dict[str, Any]
    ylim: Any
    legend_anchor: Any
    legend_family: Any
    legend_fontsize: Any
    legend_frameon: Any
    legend_loc: Any
    legend_ncol: Any
    legend_title: Any
    legend_title_fontsize: Any
    title: Any
    title_family: Any
    title_size: Any
    xaxis: Any
    xlabel: Any
    xlabel_color: Any
    xlabel_family: Any
    xlabel_size: Any
    yaxis: Any
    ylabel: Any
    ylabel_color: Any
    ylabel_family: Any
    ylabel_size: Any

    # Plot families the mixins call on each other.
    def plot(self, *args: Any, **kwargs: Any) -> Any: ...
    def bar(self, *args: Any, **kwargs: Any) -> Any: ...
    def barh(self, *args: Any, **kwargs: Any) -> Any: ...
    def hist(self, *args: Any, **kwargs: Any) -> Any: ...
    def step(self, *args: Any, **kwargs: Any) -> Any: ...
    def hlines(self, *args: Any, **kwargs: Any) -> Any: ...
    def vlines(self, *args: Any, **kwargs: Any) -> Any: ...
    def axhline(self, *args: Any, **kwargs: Any) -> Any: ...
    def fill_between(self, *args: Any, **kwargs: Any) -> Any: ...
    def fill_betweenx(self, *args: Any, **kwargs: Any) -> Any: ...
    def text(self, *args: Any, **kwargs: Any) -> Any: ...
    def imshow(self, *args: Any, **kwargs: Any) -> Any: ...
    def pcolormesh(self, *args: Any, **kwargs: Any) -> Any: ...
    def contour(self, *args: Any, **kwargs: Any) -> Any: ...
    def contourf(self, *args: Any, **kwargs: Any) -> Any: ...
    def triplot(self, *args: Any, **kwargs: Any) -> Any: ...
    def quiver(self, *args: Any, **kwargs: Any) -> Any: ...
    def scatter(self, *args: Any, **kwargs: Any) -> Any: ...
    def add_patch(self, *args: Any, **kwargs: Any) -> Any: ...
    def add_collection(self, *args: Any, **kwargs: Any) -> Any: ...
    def set_aspect(self, *args: Any, **kwargs: Any) -> Any: ...
    def set_axis_off(self, *args: Any, **kwargs: Any) -> Any: ...
    def set_xlim(self, *args: Any, **kwargs: Any) -> Any: ...
    def set_ylim(self, *args: Any, **kwargs: Any) -> Any: ...
    def get_xlim(self, *args: Any, **kwargs: Any) -> Any: ...
    def get_ylim(self, *args: Any, **kwargs: Any) -> Any: ...
    def set_xticks(self, *args: Any, **kwargs: Any) -> Any: ...
    def set_yticks(self, *args: Any, **kwargs: Any) -> Any: ...
    # Private plumbing shared by the mixins.
    def _next_color(self, patch: bool = False) -> Any: ...
    # Projection subclasses (polar, 3D, geographic) provide these.
    def _polar_xy(self, *args: Any, **kwargs: Any) -> Any: ...
    def _polar_segments(self, *args: Any, **kwargs: Any) -> Any: ...
    def _polar_grid(self, *args: Any, **kwargs: Any) -> Any: ...
    def _xdate(self, *args: Any, **kwargs: Any) -> Any: ...
    def _ydate(self, *args: Any, **kwargs: Any) -> Any: ...
    def _append_series(self, *args: Any, **kwargs: Any) -> Any: ...
    def _append_band(self, *args: Any, **kwargs: Any) -> Any: ...
    def _append_bar(self, *args: Any, **kwargs: Any) -> Any: ...
    def _append_scatter(self, *args: Any, **kwargs: Any) -> Any: ...
    def _add_contour(self, *args: Any, **kwargs: Any) -> Any: ...
    def _category_positions(self, *args: Any, **kwargs: Any) -> Any: ...
    def _size_or(self, *args: Any, **kwargs: Any) -> Any: ...
    def _stats_line(self, *args: Any, **kwargs: Any) -> Any: ...
    def _tick_style(self, *args: Any, **kwargs: Any) -> Any: ...


class _PlotAxes(_AxesMixinBase):
    """Plot families: lines, points, bars, fills and categorical plots."""

    def _split_groups(self, hue: Any, style: Any, data: Any, count: int,
                      patch: bool = False) -> Any:
        """`(name, colour, level, mask)` entries for `hue=` and `style=`, or None.

        `hue=` gives each entry its colour, in the order its value appears.
        `style=` gives it a level, which the caller maps to a linestyle, a
        marker or an alpha. With both, one entry is one pair of values and its
        name reads `"hue value, style value"`. A missing value gets no entry.
        """
        if hue is None and style is None:
            return None
        columns = {}
        for name, argument in (("hue", hue), ("style", style)):
            if argument is None:
                continue
            values = _group_column(argument, data, name)
            if values.size != count:
                raise ValueError(f"{name} must have one value per data point")
            groups = _hue_groups(values)
            if not groups:
                raise ValueError(f"{name} has no value to group by")
            columns[name] = groups
        full = np.ones(count, dtype=bool)
        entries = []
        for hue_key, hue_mask in columns.get("hue") or [(None, full)]:
            colour = self._next_color(patch=patch)
            for level, (style_key, style_mask) in enumerate(
                    columns.get("style") or [(None, full)]):
                mask = hue_mask & style_mask
                if not mask.any():
                    continue
                name = ", ".join(_group_name(key) for key in (hue_key, style_key)
                                 if key is not None)
                entries.append((name, colour, level, mask))
        return entries

    def plot(self, *args: Any, label: Any = "", color: Any = None, c: Any = None,
             linestyle: Any = None, ls: Any = None, linewidth: Any = None,
             lw: Any = None, marker: Any = None, markersize: Any = None,
             ms: Any = None, markerfacecolor: Any = None, mfc: Any = None,
             markeredgecolor: Any = None, mec: Any = None,
             markeredgewidth: Any = None, mew: Any = None, alpha: Any = None,
             drawstyle: Any = "default", fmt: Any = None, data: Any = None,
             x: Any = None, y: Any = None, hue: Any = None,
             style: Any = None, **kwargs: Any) -> list[Any]:
        """Line plot with matplotlib's styling keywords (`lw`, `ls`, `marker`, `ms`,
        `mfc`/`mec`, `alpha`, `drawstyle`) and fmt-string shorthand (`"r--o"`).
        `data=` accepts a DataFrame/Series and `x=`/`y=` may name its columns.
        `hue=` draws one line per group, each in the next colour of the axes
        cycle and labelled for the legend; a column name titles the legend and
        `color`/`c` are not used. `style=` draws one line per style group, each
        with the next dash pattern in turn. With both, each line is one pair of
        values, the hue group gives its colour, and the two share one legend."""
        args = _resolve_data_args(args, data, x, y)
        gid = str(kwargs.pop("gid", "") or "")
        xunits = kwargs.pop("xunits", None)
        yunits = kwargs.pop("yunits", None)
        _check_kwargs(kwargs, "plot", _LINE2D_KWARGS)
        if drawstyle is None:
            drawstyle = "default"
        if drawstyle == "steps":
            drawstyle = "steps-pre"
        if drawstyle not in ("default", "steps-pre", "steps-mid", "steps-post"):
            raise ValueError(f"unsupported drawstyle: {drawstyle!r}")
        pairs = list(_plot_args(args, fmt))
        if hue is not None or style is not None:
            if len(pairs) != 1:
                raise ValueError("hue and style work with one x, y pair")
            hx, hy, hfmt = pairs[0]
            xv, yv = (np.asarray(v) for v in _xy_defaults(hx, hy))
            common = dict(
                gid=gid, xunits=xunits, yunits=yunits, linestyle=linestyle,
                ls=ls, linewidth=linewidth, lw=lw, marker=marker,
                markersize=markersize, ms=ms, markerfacecolor=markerfacecolor,
                mfc=mfc, markeredgecolor=markeredgecolor, mec=mec,
                markeredgewidth=markeredgewidth, mew=mew, alpha=alpha,
                drawstyle=drawstyle, fmt=hfmt, **kwargs)
            handles = []
            for name, colour, level, mask in self._split_groups(
                    hue, style, data, yv.size):
                group_common = common
                if style is not None:
                    group_common = dict(
                        common, ls=None,
                        linestyle=_style_value(_STYLE_LINESTYLES, level))
                handles.extend(self.plot(xv[mask], yv[mask], label=name,
                                         color=colour, **group_common))
            self.legend(title=_group_title(hue, style))
            return handles
        handles = []
        for index, (gx, gy, gfmt) in enumerate(pairs):
            gx, gy = _xy_defaults(gx, gy)
            gfmt = gfmt or (fmt if index == 0 else None)
            if not label and getattr(gy, "name", None) is not None:
                glabel = str(gy.name)
            else:
                glabel = label if index == 0 else ""
            style = linestyle if linestyle is not None else (ls if ls is not None else "-")
            gcolor = color if color is not None else c
            gmarker = marker
            if gfmt:
                f_color, f_style, f_marker = _parse_fmt(gfmt)
                gcolor = gcolor if gcolor is not None else f_color
                if linestyle is None and ls is None:
                    style = f_style or style
                if not gmarker:
                    gmarker = f_marker
            style = _validate_linestyle(style)
            line_color = self._next_color() if gcolor is None else gcolor
            edge = markeredgecolor if markeredgecolor is not None else mec
            gx = _convert_units(gx, self.xaxis, xunits)
            gy = _convert_units(gy, self.yaxis, yunits)
            xvals = self._xdate(gx)
            gy = self._ydate(gy)
            xshape, yshape = np.asarray(xvals).shape, np.asarray(gy).shape
            if xshape != yshape:
                raise ValueError(
                    "x and y must have same first dimension, but have shapes "
                    f"{xshape} and {yshape}")
            series_style = drawstyle
            if drawstyle == "steps-mid":
                xvals, gy = _mid_steps(xvals, gy)
                series_style = "steps-post"
            handle = _series(
                xvals, gy, glabel, line_color, linestyle=style,
                linewidth=linewidth if linewidth is not None else (lw if lw is not None else rcParams.get("lines.linewidth", 2.0)),
                marker=gmarker or "",
                markersize=markersize if markersize is not None else (ms if ms is not None else rcParams.get("lines.markersize", 6.0)),
                mfc=(markerfacecolor if markerfacecolor is not None else mfc), mec=edge,
                mew=markeredgewidth if markeredgewidth is not None else (mew if mew is not None else rcParams.get("lines.markeredgewidth", 1.0)),
                alpha=alpha, drawstyle=series_style, gid=gid)
            self._append_series(handle)
            handles.append(Line2D(handle))
        return handles

    def specgram(self, x: Any, NFFT: Any = None, Fs: Any = None, Fc: Any = None, detrend: Any = None, window: Any = None,
                 noverlap: Any = None, cmap: Any = None, xextent: Any = None, pad_to: Any = None, sides: Any = None,
                 scale_by_freq: Any = None, mode: Any = None, scale: Any = None, vmin: Any = None, vmax: Any = None,
                 **kwargs: Any) -> Any:
        """Windowed FFT of `x` drawn as an image; returns (Pxx, freqs, t, image).

        The window, the one-sided bandwidth scaling, `pad_to`, `sides`, the
        modes (`psd`, `magnitude`, `angle`, `phase`) and the `linear`/`dB`
        scale all follow Matplotlib's `mlab.specgram`.
        """
        nfft = 256 if NFFT is None else int(NFFT)
        fs = 2.0 if Fs is None else float(Fs)
        fc = 0.0 if Fc is None else float(Fc)
        overlap = 128 if noverlap is None else int(noverlap)
        n_pad = nfft if pad_to is None else int(pad_to)
        if nfft < 2:
            raise ValueError("NFFT must be at least 2")
        if not 0 <= overlap < nfft:
            raise ValueError("noverlap must be less than NFFT")
        if not fs > 0.0:
            raise ValueError("Fs must be positive")
        which = "psd" if mode is None or mode == "default" else str(mode).lower()
        if which not in ("psd", "magnitude", "angle", "phase"):
            raise ValueError(f"unsupported specgram mode: {mode!r}")
        if scale is None or scale == "default":
            scale = "linear" if which in ("angle", "phase") else "dB"
        elif which in ("angle", "phase") and scale == "dB":
            raise ValueError("Cannot use dB scale with angle or phase mode")
        elif scale not in ("linear", "dB"):
            raise ValueError(f"unknown scale {scale!r}")
        data = _as_f64(x)
        if data.size < nfft:
            data = np.concatenate([data, np.zeros(nfft - data.size)])
        kind = str(sides).lower() if sides is not None else "default"
        if kind == "default":
            kind = "onesided"
        if kind not in ("onesided", "twosided"):
            raise ValueError(f"unsupported sides: {sides!r}")
        # The window: `None` is Matplotlib's Hann window, and a callable is
        # called with a length-NFFT block of ones.
        if window is None:
            taper = np.hanning(nfft)
        elif callable(window):
            taper = np.asarray(window(np.ones(nfft)), dtype=float)
        else:
            taper = np.asarray(window, dtype=float)
        if taper.size != nfft:
            raise ValueError("the window length must match NFFT")
        detrend_kind = "none" if detrend is None else str(detrend).lower()
        if detrend_kind not in ("none", "mean", "constant", "linear"):
            raise ValueError(f"unsupported detrend: {detrend!r}")
        step = nfft - overlap
        block = np.stack([data[i:i + nfft]
                          for i in range(0, data.size - nfft + 1, step)]).T
        if detrend_kind in ("mean", "constant"):
            block = block - block.mean(axis=0, keepdims=True)
        elif detrend_kind == "linear":
            block = block - block.mean(axis=0, keepdims=True)
            line = np.arange(nfft, dtype=float)
            line -= line.mean()
            block = block - ((line[:, None] * block).sum(axis=0)
                             / (line ** 2).sum()) * line[:, None]
        block = block * taper[:, None]
        spectrum = np.fft.fft(block, n=n_pad, axis=0)
        if kind == "twosided":
            num_freqs = n_pad
            scaling = 1.0
        else:
            num_freqs = (n_pad + 1) // 2 if n_pad % 2 else n_pad // 2 + 1
            scaling = 2.0
        spectrum = spectrum[:num_freqs]
        if which == "psd":
            spectrum = (np.conj(spectrum) * spectrum).real
            # The DC term and (for an even NFFT) the Nyquist term are not doubled.
            spectrum[slice(1, -1) if nfft % 2 == 0 else slice(1, None)] *= scaling
            if scale_by_freq is None or scale_by_freq:
                spectrum = spectrum / fs / (taper ** 2).sum()
            else:
                spectrum = spectrum / taper.sum() ** 2
        elif which == "magnitude":
            spectrum = np.abs(spectrum) / taper.sum()
        else:
            spectrum = np.angle(spectrum)
        freqs = np.fft.fftfreq(n_pad, 1.0 / fs)[:num_freqs]
        if kind == "twosided":
            center = (n_pad - 1) // 2 + 1 if n_pad % 2 else n_pad // 2
            freqs = np.roll(freqs, -center)
            spectrum = np.roll(spectrum, -center, axis=0)
        elif n_pad % 2 == 0:
            freqs[-1] *= -1.0
        bins = np.arange(nfft / 2, data.size - nfft / 2 + 1, step) / fs
        if which == "phase":
            spectrum = np.unwrap(spectrum, axis=0)
        with np.errstate(divide="ignore"):
            if scale == "linear":
                shown = spectrum
            elif which == "psd":
                shown = 10.0 * np.log10(spectrum)
            else:
                shown = 20.0 * np.log10(spectrum)
        finite = shown[np.isfinite(shown)]
        if vmin is None and finite.size:
            vmin = float(finite.min())
        if vmax is None and finite.size:
            vmax = float(finite.max())
        if not np.all(np.isfinite(shown)):
            # Matplotlib masks a non-finite cell; the renderer has no mask, so
            # draw it as the bottom of the colour range.
            shown = np.nan_to_num(shown, nan=vmin, posinf=vmax, neginf=vmin)
        if xextent is None:
            edge = step / fs / 2.0
            xextent = (float(bins.min()) - edge, float(bins.max()) + edge)
        if "origin" in kwargs:
            raise TypeError("specgram() got an unexpected keyword argument 'origin'")
        freqs = freqs + fc
        kwargs.setdefault("aspect", "auto")
        image = self.imshow(shown, cmap=cmap, vmin=vmin, vmax=vmax,
                            origin="upper",
                            extent=(float(xextent[0]), float(xextent[1]),
                                    float(freqs[0]), float(freqs[-1])), **kwargs)
        return spectrum, freqs, bins, image

    def psd(self, x: Any, NFFT: Any = None, Fs: Any = None, Fc: Any = None, detrend: Any = None, window: Any = None,
            noverlap: Any = None, pad_to: Any = None, sides: Any = None, scale_by_freq: Any = None,
            return_line: Any = None, **kwargs: Any) -> Any:
        """Plot a one-sided power spectral density estimate."""
        NFFT = 256 if NFFT is None else NFFT
        Fs = 2 if Fs is None else Fs
        Fc = 0 if Fc is None else Fc
        sides = "default" if sides is None else sides
        return_line = False if return_line is None else return_line
        pxx, freqs = _spectral_estimates(
            x, NFFT=NFFT, Fs=Fs, Fc=Fc, window=window, noverlap=noverlap,
            pad_to=pad_to)
        line = self.plot(freqs, 10.0 * np.log10(np.maximum(pxx, 1e-20)), **kwargs)
        return (line if return_line else (pxx, freqs))

    def csd(self, x: Any, y: Any, NFFT: Any = None, Fs: Any = None, Fc: Any = None, detrend: Any = None, window: Any = None,
            noverlap: Any = None, pad_to: Any = None, sides: Any = None, scale_by_freq: Any = None,
            return_line: Any = None, **kwargs: Any) -> Any:
        """Plot the cross spectral density of two signals."""
        NFFT = 256 if NFFT is None else NFFT
        Fs = 2 if Fs is None else Fs
        Fc = 0 if Fc is None else Fc
        sides = "default" if sides is None else sides
        return_line = False if return_line is None else return_line
        _, _, pxy, freqs = _spectral_estimates(
            x, y, NFFT=NFFT, Fs=Fs, Fc=Fc, window=window, noverlap=noverlap,
            pad_to=pad_to)
        line = self.plot(freqs, 10.0 * np.log10(np.maximum(np.abs(pxy), 1e-20)),
                         **kwargs)
        return (line if return_line else (pxy, freqs))

    def cohere(self, x: Any, y: Any, NFFT: Any = 256, Fs: Any = 2, Fc: Any = 0, detrend: Any = None, window: Any = None,
               noverlap: Any = 0, pad_to: Any = None, sides: Any = "default", scale_by_freq: Any = None,
               **kwargs: Any) -> Any:
        """Plot the magnitude-squared coherence of two signals."""
        pxx, pyy, pxy, freqs = _spectral_estimates(
            x, y, NFFT=NFFT, Fs=Fs, Fc=Fc, window=window, noverlap=noverlap,
            pad_to=pad_to)
        coh = np.clip(np.abs(pxy) ** 2 / np.maximum(pxx * pyy, 1e-20), 0.0, 1.0)
        self.plot(freqs, coh, **kwargs)
        return coh, freqs

    def magnitude_spectrum(self, x: Any, Fs: Any = None, Fc: Any = None, window: Any = None, pad_to: Any = None,
                           sides: Any = None, scale: Any = None, **kwargs: Any) -> Any:
        """Plot the single-sided magnitude spectrum of a signal."""
        Fs = 2 if Fs is None else Fs
        Fc = 0 if Fc is None else Fc
        sides = "default" if sides is None else sides
        scale = "linear" if scale is None else scale
        pxx, freqs = _spectral_estimates(
            x, NFFT=min(max(len(np.asarray(x).ravel()), 2), 256), Fs=Fs, Fc=Fc,
            window=window, pad_to=pad_to)
        magnitude = np.sqrt(pxx)
        if scale == "dB":
            magnitude = 20.0 * np.log10(np.maximum(magnitude, 1e-20))
        line = self.plot(freqs, magnitude, **kwargs)
        return magnitude, freqs, line[0]

    def angle_spectrum(self, x: Any, Fs: Any = None, Fc: Any = None, window: Any = None, pad_to: Any = None,
                       sides: Any = None, **kwargs: Any) -> Any:
        """Plot the wrapped phase spectrum of a signal."""
        Fs = 2 if Fs is None else Fs
        Fc = 0 if Fc is None else Fc
        sides = "default" if sides is None else sides
        x = _as_f64(x)
        taper = np.ones(x.size) if window is None else np.asarray(window(np.ones(x.size)))
        spectrum = np.fft.rfft(x * taper, n=max(int(pad_to or x.size), x.size))
        freqs = np.fft.rfftfreq(spectrum.size * 2 - 1, d=1.0 / float(Fs)) + float(Fc)
        angle = np.angle(spectrum)
        line = self.plot(freqs[:angle.size], angle, **kwargs)
        return angle, freqs[:angle.size], line[0]

    def phase_spectrum(self, x: Any, Fs: Any = None, Fc: Any = None, window: Any = None, pad_to: Any = None,
                       sides: Any = None, **kwargs: Any) -> Any:
        """Plot the unwrapped phase spectrum of a signal."""
        Fs = 2 if Fs is None else Fs
        Fc = 0 if Fc is None else Fc
        sides = "default" if sides is None else sides
        x = _as_f64(x)
        taper = np.ones(x.size) if window is None else np.asarray(window(np.ones(x.size)))
        spectrum = np.fft.rfft(x * taper, n=max(int(pad_to or x.size), x.size))
        freqs = np.fft.rfftfreq(spectrum.size * 2 - 1, d=1.0 / float(Fs)) + float(Fc)
        phase = np.unwrap(np.angle(spectrum))
        line = self.plot(freqs[:phase.size], phase, **kwargs)
        return phase, freqs[:phase.size], line[0]

    def xcorr(self, x: Any, y: Any, normed: Any = True, maxlags: Any = 10, usevlines: Any = True, **kwargs: Any) -> Any:
        """Plot the cross-correlation of two signals."""
        x = _as_f64(x)
        y = _as_f64(y)
        _check_same_length(x, y)
        maxlags = x.size - 1 if maxlags is None else max(int(maxlags), 0)
        corr = np.correlate(x, y, mode="full")[x.size - 1 - maxlags:
                                                x.size + maxlags]
        if normed:
            corr = corr / max(np.sqrt(np.sum(x ** 2) * np.sum(y ** 2)), 1e-20)
        lags = np.arange(-maxlags, maxlags + 1)
        line = self.vlines(lags, 0, corr, **kwargs) if usevlines else self.plot(
            lags, corr, **kwargs)
        if usevlines:
            self.axhline(0, color="black", linewidth=0.8)
        return lags, corr, line, None

    def acorr(self, x: Any, normed: Any = True, maxlags: Any = 10, usevlines: Any = True, **kwargs: Any) -> Any:
        """Plot the autocorrelation of a signal."""
        return self.xcorr(x, x, normed=normed, maxlags=maxlags,
                          usevlines=usevlines, **kwargs)

    def ecdf(self, x: Any, weights: Any = None, complementary: Any = False, orientation: Any = "vertical",
             **kwargs: Any) -> Any:
        """Plot the empirical cumulative distribution function of a sample."""
        x = np.sort(_as_f64(x))
        if weights is None:
            y = np.arange(1, x.size + 1) / max(x.size, 1)
        else:
            w = _as_f64(weights)
            if w.size != x.size:
                raise ValueError("weights must match the sample size")
            y = np.cumsum(w) / max(w.sum(), 1e-20)
        if complementary:
            y = 1.0 - y
        if orientation == "horizontal":
            line = self.step(y, x, where="post", **kwargs)
        else:
            line = self.step(x, y, where="post", **kwargs)
        return x, y, line

    def barbs(self, *args: Any, **kwargs: Any) -> Any:
        pivot = kwargs.get("pivot")
        if isinstance(pivot, (int, float, np.number)):
            kwargs["pivot"] = "middle"
        return self.quiver(*args, **kwargs)

    def hist(self, x: Any, bins: Any = None, range: Any = None, density: Any = False, weights: Any = None, cumulative: Any = False,
             bottom: Any = None, histtype: Any = "bar", align: Any = "mid", orientation: Any = "vertical", color: Any = None,
             label: Any = None, alpha: Any = None, edgecolor: Any = None, stacked: Any = False, data: Any = None, **kwargs: Any) -> Any:
        """Histogram of `x`, drawn as bars; returns `(counts, edges, handles)`."""
        if bins is None:
            bins = rcParams.get("hist.bins", 10)
        _check_kwargs(kwargs, "hist", _HIST_KWARGS)
        if histtype == "barstacked":
            histtype, stacked = "bar", True
        if histtype not in ("bar", "step", "stepfilled"):
            raise ValueError(
                f"{histtype!r} is not a valid value for histtype. "
                "Supported values are 'bar', 'barstacked', 'step', 'stepfilled'")

        if data is not None and isinstance(x, str):
            x = data[x]
        bins = _validate_bins(bins)
        datasets = _hist_datasets(x)
        if datasets is not None and len(datasets) > 1 and not stacked:
            # Overlaid histograms: one pass per data set, as Matplotlib draws them.
            counts_list, handles = [], []
            edges = None
            for i, dataset in enumerate(datasets):
                colour = (color[i] if isinstance(color, (list, tuple)) and i < len(color)
                          else color)
                label_i = (label[i] if isinstance(label, (list, tuple)) and i < len(label)
                           else label)
                counts, edges, handle = self.hist(
                    dataset, bins=bins, range=range, density=density, weights=weights,
                    cumulative=cumulative, bottom=bottom, histtype=histtype, align=align,
                    orientation=orientation, color=colour, label=label_i, alpha=alpha,
                    edgecolor=edgecolor, **kwargs)
                counts_list.append(counts)
                handles.append(handle)
            return counts_list, edges, handles
        if datasets is not None and len(datasets) > 1 and stacked:
            edges = np.histogram_bin_edges(np.concatenate(datasets), bins=bins, range=range)
            counts_list = []
            for dataset in datasets:
                count, _ = np.histogram(dataset, bins=edges, density=bool(density))
                if cumulative:
                    count = np.cumsum(count)
                counts_list.append(np.asarray(count, dtype=np.float64))
            widths = np.diff(edges)
            bar_align, centers = _hist_centers(edges, align)
            handles = []
            running = np.zeros(counts_list[0].size)
            for i, count in enumerate(counts_list):
                colour = (color[i] if isinstance(color, (list, tuple)) and i < len(color)
                          else color)
                label_i = (label[i] if isinstance(label, (list, tuple)) and i < len(label)
                           else label)
                text = "" if label_i is None else str(label_i)
                if histtype == "bar":
                    if orientation == "horizontal":
                        raise NotImplementedError("stacked hist bars need orientation='vertical'")
                    handles.append(self.bar(centers, count, width=widths, bottom=running,
                                            align=bar_align, color=colour,
                                            edgecolor=edgecolor, alpha=alpha, label=text, _hist=True))
                elif orientation != "vertical":
                    raise NotImplementedError("stacked hist steps need orientation='vertical'")
                else:
                    sx = _hist_step_x(edges, count.size)
                    if histtype == "stepfilled":
                        self.fill_between(sx, np.repeat(running, 2),
                                          np.repeat(running + count, 2),
                                          color=colour, alpha=alpha)
                    handles.append(self.plot(sx, np.repeat(running + count, 2),
                                             color=colour, label=text)[0])
                running = running + count
            return counts_list, edges, handles
        data = (datasets[0] if datasets is not None and len(datasets) == 1
                else _as_f64(x))
        counts, edges = np.histogram(data, bins=bins, range=range, weights=weights,
                                     density=bool(density))
        if cumulative:
            counts = np.cumsum(counts)
        widths = np.diff(edges)
        base = np.zeros(counts.size) if bottom is None else _fill(bottom, counts.size)
        bar_align, centers = _hist_centers(edges, align)
        lab = "" if label is None else str(label)
        if histtype == "bar":
            if orientation == "horizontal":
                handles = self.barh(centers, counts, height=widths, left=base,
                                    align=bar_align, color=color, edgecolor=edgecolor,
                                    alpha=alpha, label=lab, _hist=True)
            elif orientation == "vertical":
                handles = self.bar(centers, counts, width=widths, bottom=base,
                                   align=bar_align, color=color, edgecolor=edgecolor,
                                   alpha=alpha, label=lab, _hist=True)
            else:
                raise ValueError(f"unsupported orientation: {orientation!r}")
            return np.asarray(counts, dtype=np.float64), edges, handles
        if orientation == "horizontal":
            sx, sy = _hist_steps_horizontal(edges, counts)
            if histtype == "stepfilled":
                self.fill_betweenx(sy, np.repeat(base, 2), sx,
                                   color=color, alpha=alpha)
            handles = self.plot(sx, sy, color=color, label=lab)
            return np.asarray(counts, dtype=np.float64), edges, handles
        if orientation != "vertical":
            raise ValueError(f"unsupported orientation: {orientation!r}")
        sx, sy = _hist_steps(edges, counts)
        if histtype == "stepfilled":
            self.fill_between(sx, sy, np.repeat(base, 2), color=color, alpha=alpha)
        handles = self.plot(sx, sy, color=color, label=lab)
        return np.asarray(counts, dtype=np.float64), edges, handles

    def bar(self, x: Any, height: Any, width: Any = 0.8, bottom: Any = None, color: Any = None, edgecolor: Any = None, label: Any = "",
            align: Any = "center", alpha: Any = None, linewidth: Any = None, yerr: Any = None,
            hue: Any = None, style: Any = None, **kwargs: Any) -> Any:
        """Vertical bars; `color` may be a single colour or one per bar.

        `hue=` colours each bar by its group and returns one container per
        group, so the legend has one entry per group. The bars keep their
        positions: they are not moved side by side, and `color` is not used.
        `style=` gives each style group the next level of `alpha`, since a bar
        has no dash or marker to change; with both, each entry is one pair of
        values and they share one legend.
        """
        hist = kwargs.pop("_hist", False)
        _check_kwargs(kwargs, "bar", _BAR_KWARGS)
        x = _as_f64(self._xdate(x))
        n = x.size
        h, w, b = _fill(height, n), _fill(width, n), _fill(0.0 if bottom is None else bottom, n)
        splits = self._split_groups(hue, style, None, n, patch=True)
        if splits:
            yerrs = None if yerr is None else np.asarray(yerr)
            per_bar = yerrs is not None and yerrs.ndim and yerrs.shape[-1] == n
            first = len(self.bars)
            containers = []
            for name, colour, level, mask in splits:
                group_alpha = alpha
                if style is not None:
                    fade = _style_value(_STYLE_ALPHAS, level)
                    group_alpha = fade * (1.0 if alpha is None else float(alpha))
                containers.append(self.bar(
                    x[mask], h[mask], width=w[mask], bottom=b[mask],
                    color=colour, edgecolor=edgecolor, label=name, align=align,
                    alpha=group_alpha, linewidth=linewidth,
                    yerr=yerrs[..., mask] if per_bar else yerr, **kwargs))
            # Bars draw in list order and keep their positions, so draw the faint
            # groups first and leave the opaque one on top. The legend reads its
            # order from each entry's `_seq`, so it stays in group order.
            if style is not None:
                self.bars[first:] = sorted(
                    self.bars[first:],
                    key=lambda bar: 1.0 if bar["alpha"] is None else bar["alpha"])
            self.legend(title=_group_title(hue, style))
            return containers
        if align not in ("center", "edge"):
            raise ValueError(f"unsupported align: {align!r}")
        left = x - w / 2.0 if align == "center" else x
        # Matplotlib pins each bar's baseline so autoscaling keeps it on the axis.
        self._sticky_y += [float(v) for v in np.asarray(b).ravel()]
        colors = _bar_colors(color if color is not None else self._next_color(patch=True), n)
        self._append_bar(dict(
            left=np.ascontiguousarray(left), bottom=b, width=w, height=h,
            colors=colors,
            edgecolor=(_bar_colors(edgecolor, n) if edgecolor is not None else None),
            alpha=None if alpha is None else float(alpha), label=str(label),
            vertical=True), container=not hist)
        if yerr is not None:
            lo, hi = _err_pair(yerr, n, "yerr")
            ecolor = edgecolor or (colors[0] if colors else "#1f77b4")
            self.errors.append((np.ascontiguousarray(left + w / 2.0),
                                np.ascontiguousarray(b + h), lo, hi,
                                np.zeros(n), np.zeros(n), str(ecolor), 0.0))
        return _BarContainer([_BarHandle(self.bars[-1], i) for i in range(n)],
                             str(label))

    def bar_label(self, container: Any, labels: Any = None, fmt: Any = "%g", label_type: Any = "edge", padding: Any = 0,
                  **kwargs: Any) -> Any:
        """Annotate each bar with its length, at the bar end or centred."""
        if label_type not in ("edge", "center"):
            raise ValueError(f"unsupported label_type: {label_type!r}")
        handles = list(container) if isinstance(container, (list, tuple)) else [container]
        texts = None if labels is None else [str(v) for v in np.asarray(labels, dtype=object).ravel()]
        if texts is not None and len(texts) != len(handles):
            raise ValueError("labels must have one entry per bar")
        out = []
        for i, handle in enumerate(handles):
            box = getattr(handle, "_bar_label_box", None)
            if box is not None:
                # A polar bar keeps its box in theta/r, so its label anchor goes
                # through the same projection as the wedge.
                centre, _width, bottom, height = (float(v) for v in box)
                length = height
                radius = bottom + height if label_type == "edge" else bottom + height / 2.0
                x, y = (float(v) for v in self._polar_xy(centre, radius))
                ha, va = "center", "bottom" if label_type == "edge" else "center"
                shift = (0.0, float(padding)) if label_type == "edge" else (0.0, 0.0)
            elif hasattr(handle, "_e"):
                group = handle._e
                index = handle._index
                if group.get("vertical", True):
                    length = float(group["height"][index])
                    x = float(group["left"][index] + group["width"][index] / 2.0)
                    anchor = float(group["bottom"][index])
                    if label_type == "edge":
                        y, va, shift = anchor + length, "bottom", (0.0, float(padding))
                    else:
                        y, va, shift = anchor + length / 2.0, "center", (0.0, 0.0)
                    ha = "center"
                else:
                    length = float(group["width"][index])
                    y = float(group["bottom"][index] + group["height"][index] / 2.0)
                    anchor = float(group["left"][index])
                    if label_type == "edge":
                        x, ha, shift = anchor + length, "left", (float(padding), 0.0)
                    else:
                        x, ha, shift = anchor + length / 2.0, "center", (0.0, 0.0)
                    va = "center"
            else:
                raise TypeError("bar_label() needs bar handles, "
                                f"got {type(handle).__name__}")
            if texts is not None:
                text = texts[i]
            elif callable(fmt):
                text = str(fmt(length))
            elif "%" in str(fmt):
                text = str(fmt) % length
            else:
                text = str(fmt).format(length)
            self.text(x, y, text, color=kwargs.get("color", "black"),
                      fontsize=kwargs.get("fontsize", 10), ha=ha, va=va,
                      offset=shift)
            out.append(text)
        return out

    def barh(self, y: Any, width: Any, height: Any = 0.8, left: Any = None, color: Any = None, edgecolor: Any = None, label: Any = "",
             align: Any = "center", alpha: Any = None, linewidth: Any = None, **kwargs: Any) -> Any:
        """Horizontal bars, stored as the same rectangles as `bar`."""
        hist = kwargs.pop("_hist", False)
        _check_kwargs(kwargs, "barh", _BAR_KWARGS)
        y = (self._category_positions(y) if _looks_like_categories(y)
             else _as_f64(y))
        n = y.size
        w, h, l = _fill(width, n), _fill(height, n), _fill(0.0 if left is None else left, n)
        if align not in ("center", "edge"):
            raise ValueError(f"unsupported align: {align!r}")
        bottom = y - h / 2.0 if align == "center" else y
        self._sticky_x += [float(v) for v in np.asarray(l).ravel()]
        self._append_bar(dict(
            left=l, bottom=np.ascontiguousarray(bottom), width=w, height=h,
            colors=_bar_colors(color if color is not None else self._next_color(patch=True), n),
            edgecolor=(_bar_colors(edgecolor, n) if edgecolor is not None else None),
            alpha=None if alpha is None else float(alpha), label=str(label),
            vertical=False), container=not hist)
        return _BarContainer([_BarHandle(self.bars[-1], i) for i in range(n)],
                             str(label))

    def grouped_bar(self, heights: Any, *, positions: Any = None, group_spacing: Any = 1.5,
                    bar_spacing: Any = 0, tick_labels: Any = None, labels: Any = None,
                    orientation: Any = "vertical", colors: Any = None, **kwargs: Any) -> Any:
        """Side-by-side bars for several datasets, one `BarContainer` per dataset.

        Lays the bars out as Matplotlib does: each list entry, mapping value
        or 2-D array column is one dataset, and `group_spacing`/`bar_spacing`
        are in units of the bar width.
        """
        if hasattr(heights, "columns") and hasattr(heights, "to_numpy"):  # DataFrame
            if labels is None:
                labels = list(heights.columns)
            if tick_labels is None:
                tick_labels = list(heights.index)
            heights = heights.to_numpy().T
        elif hasattr(heights, "keys"):
            if labels is not None:
                raise ValueError("'labels' cannot be used if 'heights' is a mapping")
            labels = list(heights.keys())
            heights = list(heights.values())
        elif hasattr(heights, "shape"):
            heights = np.asarray(heights).T
        datasets = [_as_f64(h) for h in heights]
        num_datasets = len(datasets)
        num_groups = len(datasets[0])
        for i, dataset in enumerate(datasets):
            if len(dataset) != num_groups:
                raise ValueError(
                    "'heights' contains datasets with different number of elements. "
                    f"dataset 0 has {num_groups} elements but dataset {i} has "
                    f"{len(dataset)} elements.")
        if positions is None:
            centers = np.arange(num_groups, dtype=np.float64)
            distance = 1.0
        else:
            centers = _as_f64(positions)
            distance = 1.0
            if centers.size > 1:
                steps = np.diff(centers)
                if not np.allclose(steps, steps.mean()):
                    raise ValueError("'positions' must be equidistant")
                distance = float(steps[0])
        if orientation not in ("vertical", "horizontal"):
            raise ValueError(f"orientation must be 'vertical' or 'horizontal', got {orientation!r}")
        if labels is None:
            labels = [None] * num_datasets
        elif len(labels) != num_datasets:
            raise ValueError("'labels' must have one entry per dataset")
        palette = list(colors) if colors is not None else []
        bar_width = distance / (num_datasets + (num_datasets - 1) * bar_spacing + group_spacing)
        spacing = bar_spacing * bar_width
        margin = 0.5 * group_spacing * bar_width
        containers = []
        for i, values in enumerate(datasets):
            lefts = centers - 0.5 * distance + margin + i * (bar_width + spacing)
            colour = palette[i % len(palette)] if palette else None
            label = "" if labels[i] is None else str(labels[i])
            if orientation == "vertical":
                containers.append(self.bar(lefts, values, width=bar_width, align="edge",
                                           label=label, color=colour, **kwargs))
            else:
                containers.append(self.barh(lefts, values, height=bar_width, align="edge",
                                            label=label, color=colour, **kwargs))
        if tick_labels is not None:
            if orientation == "vertical":
                self.set_xticks(centers, labels=list(tick_labels))
            else:
                self.set_yticks(centers, labels=list(tick_labels))
        return _GroupedBarResult(containers)

    def fill_between(self, x: Any, y1: Any, y2: Any = 0, where: Any = None, interpolate: Any = False,
                     step: Any = None, *, data: Any = None, **kwargs: Any) -> Any:
        """Fill between two curves; `where` masks split the area into runs."""
        color, alpha, label = _fill_style(kwargs)
        x = _as_f64(self._xdate(x))
        a, b = _fill(y1, x.size), _fill(y2, x.size)
        c = color if color is not None else self._next_color(patch=True)
        bands = []
        for xs, ya, yb in _runs(x, a, b, where):
            entry = _band(np.concatenate([xs, xs[::-1]]),
                          np.concatenate([ya, yb[::-1]]), c, alpha, label)
            self._append_band(entry)
            bands.append(entry)
        return _FillHandle(bands, self)

    def fill_betweenx(self, y: Any, x1: Any, x2: Any = 0, where: Any = None, step: Any = None,
                      interpolate: Any = False, *, data: Any = None, **kwargs: Any) -> Any:
        """Fill between two vertical curves; `where` masks split the area into runs."""
        color, alpha, label = _fill_style(kwargs)
        y = _as_f64(y)
        a, b = _fill(self._xdate(x1), y.size), _fill(self._xdate(x2), y.size)
        c = color if color is not None else self._next_color(patch=True)
        bands = []
        for ys, xa, xb in _runs(y, a, b, where):
            entry = _band(np.concatenate([xa, xb[::-1]]),
                          np.concatenate([ys, ys[::-1]]), c, alpha, label)
            self._append_band(entry)
            bands.append(entry)
        return _FillHandle(bands, self)

    def fill(self, *args: Any, color: Any = None, alpha: Any = None,
             label: Any = "", **kwargs: Any) -> None:
        """Filled polygons: every `x, y` pair is one polygon, optionally
        followed by its own colour, as in Matplotlib (`fill(x, y, x2, y2)`
        draws two polygons, not one polygon through both)."""
        groups, pair = [], []  # type: ignore[var-annotated]
        for arg in args:
            if isinstance(arg, str):
                if not groups or groups[-1][1] is not None:
                    raise TypeError("fill expects x, y pairs, optionally followed by a colour")
                groups[-1] = (groups[-1][0], arg)  # type: ignore[assignment]
                continue
            pair.append(arg)
            if len(pair) == 2:
                groups.append((pair, None))
                pair = []
        if pair:
            raise TypeError("fill expects x, y pairs, optionally followed by a colour")
        for (x, y), spec in groups:
            c = spec or color or self._next_color(patch=True)
            self._append_band(_band(_as_f64(self._xdate(x)), _as_f64(y), c, alpha, label))

    def axhline(self, y: Any = 0.0, xmin: Any = 0.0, xmax: Any = 1.0, color: Any = None, linestyle: Any = None, linewidth: Any = None,
                alpha: Any = None, label: Any = "", **kwargs: Any) -> Any:
        """Horizontal line at data `y`, spanning an axes-fraction x range."""
        y = _as_f64(y)[0]
        self._hline_refs.append(dict(y=float(y), xmin=float(xmin), xmax=float(xmax), color=color,
                                linestyle=linestyle, linewidth=linewidth, alpha=alpha,
                                label=str(label)))

    def axvline(self, x: Any = 0.0, ymin: Any = 0.0, ymax: Any = 1.0, color: Any = None, linestyle: Any = None, linewidth: Any = None,
                alpha: Any = None, label: Any = "", **kwargs: Any) -> Any:
        """Vertical line at data `x`, spanning an axes-fraction y range."""
        x = _as_f64(self._xdate(x))[0]
        self._vline_refs.append(dict(x=float(x), ymin=float(ymin), ymax=float(ymax), color=color,
                                linestyle=linestyle, linewidth=linewidth, alpha=alpha,
                                label=str(label)))

    def axhspan(self, ymin: Any, ymax: Any, xmin: Any = 0.0, xmax: Any = 1.0, color: Any = None, alpha: Any = None, label: Any = "",
                **kwargs: Any) -> Any:
        """Horizontal band between two data y values, over an axes-fraction x range."""
        ymin, ymax = _as_f64((ymin, ymax))
        self.hspans.append(dict(ymin=float(ymin), ymax=float(ymax), xmin=float(xmin),
                                xmax=float(xmax), color=color, alpha=alpha, label=str(label)))

    def axvspan(self, xmin: Any, xmax: Any, ymin: Any = 0.0, ymax: Any = 1.0, color: Any = None, alpha: Any = None, label: Any = "",
                **kwargs: Any) -> Any:
        """Vertical band between two data x values, over an axes-fraction y range."""
        values = _as_f64(self._xdate((xmin, xmax)))
        self.vspans.append(dict(xmin=float(values[0]), xmax=float(values[1]), ymin=float(ymin),
                                ymax=float(ymax), color=color, alpha=alpha, label=str(label)))

    def scatter(self, x: Any, y: Any, s: Any = None, c: Any = None, alpha: Any = None, cmap: Any = None, label: Any = "", marker: Any = None,
                vmin: Any = None, vmax: Any = None, data: Any = None, norm: Any = None,
                hue: Any = None, style: Any = None, **kwargs: Any) -> Any:
        """Scatter markers; `s` is an area in points^2 and `c` a colour, a list of
        colours, or numeric values mapped through `cmap`. `data=` may supply columns.
        `hue=` draws one marker group per value, in the axes cycle colours, and
        returns their handles; `c` is then not used. `style=` draws one marker
        group per style value, each with the next marker shape in turn. With
        both, each group is one pair of values and they share one legend."""
        _check_kwargs(kwargs, "scatter", _SCATTER_KWARGS)
        if data is not None:
            def column(value: Any) -> Any:
                return data[value] if isinstance(value, str) and value in data else value
            x, y, s, c = column(x), column(y), column(s), column(c)
        x = _as_f64(self._xdate(x))
        y = _as_f64(self._ydate(y))
        _check_same_length(x, y)
        n = y.size
        splits = self._split_groups(hue, style, data, n, patch=True)
        if splits:
            scalar_s = s is None or np.asarray(s).ndim == 0
            sizes = None if scalar_s else _sizes(s, n)
            groups = []
            for name, colour, level, mask in splits:
                group_marker = marker if style is None else _style_value(_STYLE_MARKERS, level)
                groups.append(self.scatter(
                    x[mask], y[mask], s=s if scalar_s else sizes[mask], c=colour, alpha=alpha,
                    cmap=cmap, label=name, marker=group_marker, vmin=vmin,
                    vmax=vmax, norm=norm, **kwargs))
            self.legend(title=_group_title(hue, style))
            return groups
        values, colors = _scatter_colors(c if c is not None else self._next_color(patch=True), n)
        if norm is not None and values is not None:
            values, vmin, vmax = _norm_values(norm, values)
        entry = dict(
            x=np.ascontiguousarray(x), y=np.ascontiguousarray(y), sizes=_sizes(s, n),
            values=values, cmap=_cmap_name(cmap),
            clim=None if vmin is None and vmax is None else (vmin, vmax), colors=colors,
            marker=str(marker), alpha=1.0 if alpha is None else float(alpha),
            label=str(label))
        self._append_scatter(entry)
        return _ScatterHandle(entry, self)

    def errorbar(self, x: Any, y: Any, yerr: Any = None, xerr: Any = None, fmt: Any = "", ecolor: Any = None, elinewidth: Any = None,
                 capsize: Any = None, label: Any = "", color: Any = None, **kwargs: Any) -> Any:
        """Plot `y` against `x` with vertical (`yerr`) and/or horizontal (`xerr`)
        error bars; each error may be a scalar, a length-N array, or (2, N) lo/hi."""
        x = _as_f64(self._xdate(x))
        y = _as_f64(y)
        _check_same_length(x, y)
        n = y.size
        ylo, yhi = _err_pair(yerr, n, "yerr")
        xlo, xhi = _err_pair(xerr, n, "xerr")
        c = (color or ecolor or _FMT_COLORS.get(fmt[:1])
             or self._next_color())
        # matplotlib's default fmt='' still draws a solid line; marker-only formats
        # ('o', 's', ...) get bars only since markers are not rendered yet.
        elw = elinewidth if elinewidth is not None else rcParams.get("lines.linewidth", 1.5)
        if fmt != "none" and (fmt == "" or "-" in fmt):
            self._append_series(_series(x, y, label, c, linewidth=elw))
        self.errors.append((np.ascontiguousarray(x), np.ascontiguousarray(y), ylo, yhi,
                            xlo, xhi, c, float(capsize or 0.0) * 1.4))
        _, _, marker = _stem_fmt(fmt, "")
        if marker:
            self.scatter(x, y, s=36, c=c, marker=marker)

    def eventplot(self, positions: Any, orientation: Any = "horizontal", lineoffsets: Any = 1, linelengths: Any = 1,
                  colors: Any = None, linestyles: Any = "solid", linewidths: Any = None, **kwargs: Any) -> Any:
        """One short line per event position, one row per positions array."""
        data = kwargs.pop("data", None)
        if data is not None:
            # A string names a column only when the key exists; otherwise it is
            # a plain value or a style name such as 'solid'.
            def column(value: Any) -> Any:
                return data[value] if isinstance(value, str) and value in data else value
            positions = column(positions)
            colors = column(colors)
            lineoffsets = column(lineoffsets)
            linelengths = column(linelengths)
            linestyles = column(linestyles)
        rows = positions
        if isinstance(rows, np.ndarray) and rows.ndim == 2:
            rows = list(rows)
        elif not isinstance(rows, (list, tuple)) or (len(rows) and np.isscalar(rows[0])):
            rows = [rows]
        rows = [_as_f64(r) for r in rows]
        if not rows:
            return None
        n = len(rows)
        if np.isscalar(lineoffsets):
            # Matplotlib stacks rows from 0 in steps of a scalar offset, but a
            # single row sits at the offset itself.
            offsets = (np.array([float(lineoffsets)]) if n == 1
                       else float(lineoffsets) * np.arange(n))
        else:
            offsets = _fill(lineoffsets, n)
        lengths = _fill(linelengths, n)
        cols = _line_colors(colors, n)
        styles = _line_styles(linestyles, n)
        collections = []
        for i, row in enumerate(rows):
            half = float(lengths[i]) / 2.0
            if orientation == "horizontal":
                collections.append(self.vlines(
                    row, offsets[i] - half, offsets[i] + half,
                    colors=cols[i], linestyles=styles[i], linewidths=linewidths))
            elif orientation == "vertical":
                collections.append(self.hlines(
                    row, offsets[i] - half, offsets[i] + half,
                    colors=cols[i], linestyles=styles[i], linewidths=linewidths))
            else:
                raise ValueError(f"unsupported orientation: {orientation!r}")
        return collections

    def broken_barh(self, xranges: Any, yrange: Any, align: Any = "bottom", *,
                    data: Any = None, **kwargs: Any) -> Any:
        """Horizontal bars from `(xstart, width)` pairs over a shared y range."""
        if align not in ("bottom", "center", "top"):
            raise ValueError(f"align must be 'bottom', 'center' or 'top', got {align!r}")
        colors = kwargs.get("facecolors", kwargs.get("facecolor",
                            kwargs.get("colors", kwargs.get("color"))))
        edgecolor = kwargs.get("edgecolors", kwargs.get("edgecolor"))
        alpha = kwargs.get("alpha")
        pairs = [(float(a), float(b)) for a, b in xranges]
        if not pairs:
            return None
        n = len(pairs)
        position, height = yrange
        if isinstance(position, str):
            # A categorical y position labels the axis and sits at its index.
            position = self._category_positions([position])[0]
        # `align` says which edge of the band `position` names.
        position = float(position) - {"bottom": 0.0, "center": 0.5, "top": 1.0}[align] * float(height)
        self._append_bar(dict(left=np.array([a for a, _ in pairs]),
                              bottom=np.full(n, float(position)),
                              width=np.array([b for _, b in pairs]),
                              height=np.full(n, float(height)),
                              colors=_bar_colors(colors, n),
                              edgecolor=(_bar_colors(edgecolor, n)
                                         if edgecolor is not None else None),
                              alpha=None if alpha is None else float(alpha),
                              label="", vertical=True))
        return None

    def axline(self, xy1: Any, xy2: Any = None, slope: Any = None, **kwargs: Any) -> Any:
        """Infinite line through `xy1`/`xy2` (or `xy1` with `slope`), clipped to
        the axes. It never contributes to the data limits."""
        if (xy2 is None) == (slope is None):
            raise ValueError("axline needs exactly one of xy2 or slope")
        self._axlines.append(dict(
            p=(float(xy1[0]), float(xy1[1])),
            xy2=None if xy2 is None else (float(xy2[0]), float(xy2[1])),
            slope=None if slope is None else float(slope),
            color=kwargs.get("color") or kwargs.get("c"),
            linestyle=kwargs.get("linestyle") or kwargs.get("ls") or "-",
            linewidth=float(kwargs.get("linewidth") or kwargs.get("lw") or 1.5),
            alpha=kwargs.get("alpha"), label=str(kwargs.get("label", ""))))
        return None

    def hlines(self, y: Any, xmin: Any, xmax: Any, colors: Any = None, linestyles: Any = "solid", linewidths: Any = None,
               label: Any = "", **kwargs: Any) -> Any:
        """Horizontal segments from `xmin` to `xmax` at every `y`."""
        ys = _as_f64(y)
        lo, hi = _fill(self._xdate(xmin), ys.size), _fill(self._xdate(xmax), ys.size)
        cols, styles = _line_colors(colors, ys.size), _line_styles(linestyles, ys.size)
        widths = _fill(linewidths, ys.size) if linewidths is not None else None
        handles = []
        for i in range(ys.size):
            self._append_series(_series(
                [lo[i], hi[i]], [ys[i], ys[i]], label, cols[i], linestyle=styles[i],
                linewidth=2.0 if widths is None else float(widths[i])))
            handles.append(_LineHandle(self.lines[-1]))
        return handles

    def vlines(self, x: Any, ymin: Any, ymax: Any, colors: Any = None, linestyles: Any = "solid", linewidths: Any = None,
               label: Any = "", **kwargs: Any) -> Any:
        """Vertical segments from `ymin` to `ymax` at every `x`."""
        xs = _as_f64(self._xdate(x))
        lo, hi = _fill(ymin, xs.size), _fill(ymax, xs.size)
        cols, styles = _line_colors(colors, xs.size), _line_styles(linestyles, xs.size)
        widths = _fill(linewidths, xs.size) if linewidths is not None else None
        handles = []
        for i in range(xs.size):
            self._append_series(_series(
                [xs[i], xs[i]], [lo[i], hi[i]], label, cols[i], linestyle=styles[i],
                linewidth=2.0 if widths is None else float(widths[i])))
            handles.append(_LineHandle(self.lines[-1]))
        return handles

    def stem(self, *args: Any, linefmt: Any = None, markerfmt: Any = None, basefmt: Any = None, bottom: Any = 0, label: Any = None,
             orientation: Any = "vertical", **kwargs: Any) -> Any:
        """Stem plot: one segment per point plus a marker at the tip."""
        if len(args) == 1:
            y = _as_f64(args[0])
            x = np.arange(y.size, dtype=np.float64)
        elif len(args) == 2:
            x = _as_f64(self._xdate(args[0]))
            y = _as_f64(args[1])
        else:
            raise TypeError("stem expects y or x, y")
        _check_same_length(x, y)
        if orientation not in ("vertical", "horizontal"):
            raise ValueError(f"unsupported orientation: {orientation!r}")
        colour, style, _ = _stem_fmt(linefmt)
        colour = kwargs.get("color") or colour or _CYCLE[len(self.lines) % len(_CYCLE)]
        marker = baseline = None
        stemlines = _LineGroupHandle()
        if x.size:
            if orientation == "vertical":
                stemlines = _LineGroupHandle(self.vlines(
                    x, bottom, y, colors=colour, linestyles=style,
                    linewidths=rcParams.get("lines.linewidth", 1.5)))
            else:
                stemlines = _LineGroupHandle(self.hlines(
                    y, bottom, x, colors=colour, linestyles=style,
                    linewidths=rcParams.get("lines.linewidth", 1.5)))
            marker_colour, _, marker_fmt = _stem_fmt(markerfmt, "o")
            marker = self.scatter(x, y, s=36, c=marker_colour or colour,
                                  marker=marker_fmt)
            if basefmt != "none":
                if orientation == "vertical":
                    base_lines = self.hlines(
                        [float(bottom)], float(x.min()), float(x.max()),
                        colors=colour, linewidths=rcParams.get("lines.linewidth", 1.5))
                else:
                    base_lines = self.vlines(
                        [float(bottom)], float(y.min()), float(y.max()),
                        colors=colour, linewidths=rcParams.get("lines.linewidth", 1.5))
                baseline = _LineGroupHandle(base_lines)[0] if base_lines else None
        return _StemContainer(marker, stemlines, baseline)

    def pie(self, x: Any, labels: Any = None, colors: Any = None, autopct: Any = None, explode: Any = None, startangle: Any = 0,
            normalize: Any = True, shadow: Any = False, **kwargs: Any) -> Any:
        """Pie chart drawn as filled wedges; returns `(wedges, texts, autotexts)`."""
        values = _as_f64(x)
        if values.size == 0 or np.any(values < 0):
            raise ValueError("pie values must be non-negative")
        total = float(values.sum())
        if total <= 0.0:
            raise ValueError("pie values must sum to a positive number")
        if not normalize and total > 1.0:
            raise ValueError("pie values must sum to <= 1 when normalize=False")
        fracs = values / total
        angles = np.concatenate([[0.0], np.cumsum(fracs) * 360.0]) + float(startangle)
        offsets = np.zeros(values.size) if explode is None else _fill(explode, values.size)
        cols = _colors(colors) or list(_CYCLE)
        self.set_aspect("equal")
        self.set_xlim(-1.25, 1.25)
        self.set_ylim(-1.25, 1.25)
        texts, autotexts, wedges = [], [], []
        for i in range(values.size):
            a0, a1 = np.radians(angles[i]), np.radians(angles[i + 1])
            mid = (a0 + a1) / 2.0
            ex, ey = float(offsets[i]) * np.cos(mid), float(offsets[i]) * np.sin(mid)
            arc = np.linspace(a0, a1, 48)
            band = _band(np.concatenate([[ex], ex + np.cos(arc)]),
                         np.concatenate([[ey], ey + np.sin(arc)]),
                         cols[i % len(cols)], None)
            self._append_band(band)
            wedges.append(_Wedge(cols[i % len(cols)], center=(ex, ey),
                                 theta1=float(np.degrees(a0)),
                                 theta2=float(np.degrees(a1)), band=band,
                                 label=labels[i] if labels is not None else ""))
            if labels is not None:
                self.text(ex + 1.1 * np.cos(mid), ey + 1.1 * np.sin(mid), labels[i],
                          ha="center", va="center")
                texts.append(_TextLabel(labels[i]))
            if autopct is not None:
                pct = float(fracs[i]) * 100.0
                shown = autopct(pct) if callable(autopct) else str(autopct) % pct
                self.text(ex + 0.6 * np.cos(mid), ey + 0.6 * np.sin(mid), shown,
                          ha="center", va="center")
                autotexts.append(_TextLabel(shown))
        self.set_axis_off()
        return _PieResult(wedges, texts, autotexts, values=values, fracs=fracs)

    def stackplot(self, x: Any, *ys: Any, labels: Any = (), colors: Any = None, alpha: Any = None, baseline: Any = "zero",
                  **kwargs: Any) -> Any:
        """Stacked areas: each layer fills between the running total and itself."""
        if baseline not in ("zero", "sym", "wiggle", "weighted_wiggle"):
            raise NotImplementedError(f"baseline={baseline!r} is not supported yet")
        wiggle = baseline in ("wiggle", "weighted_wiggle")
        x = _as_f64(x)
        layers = []  # type: ignore[var-annotated]
        for y in ys:
            a = np.asarray(_as_list(y), dtype=np.float64)
            if a.ndim == 2 and a.shape[0] == x.size:
                layers.extend(a[:, i] for i in range(a.shape[1]))
            elif a.ndim == 2 and a.shape[1] == x.size:
                layers.extend(a[i] for i in range(a.shape[0]))
            else:
                layers.append(a.ravel())
        if not layers:
            raise ValueError("stackplot needs at least one y array")
        labels = list(_as_list(labels)) if labels else []
        cols = _colors(colors)
        if baseline == "sym":
            cum = -np.sum(np.stack(layers), axis=0) / 2.0
        elif baseline == "weighted_wiggle":
            stacked = np.stack(layers)
            total = stacked.sum(axis=0)
            weights = stacked.shape[0] - np.arange(1, stacked.shape[0] + 1)
            center = np.divide((stacked * weights[:, None]).sum(axis=0), total,
                               out=np.zeros_like(total), where=total != 0)
            cum = -center
        elif baseline == "wiggle":
            cum = -np.sum(np.stack(layers), axis=0) / 2.0
        else:
            cum = np.zeros(x.size)
        data_lo = data_hi = 0.0
        for i, layer in enumerate(layers):
            _check_same_length(layer, x)
            colour = cols[i % len(cols)] if cols else _CYCLE[i % len(_CYCLE)]
            lab = str(labels[i]) if i < len(labels) else ""
            self.fill_between(x, cum, cum + layer, color=colour, alpha=alpha, label=lab)
            data_lo = min(data_lo, float(cum.min()), float((cum + layer).min()))
            data_hi = max(data_hi, float(cum.max()), float((cum + layer).max()))
            cum = cum + layer
        # Like bars, a stack that stays on one side of zero meets the axis at
        # y=0 instead of autoscaling a margin below it.
        if (baseline == "zero" or wiggle) and self.ylim is None:
            lo, hi = self.get_ylim()
            if wiggle:
                reach = max(abs(data_lo), abs(data_hi))
                lo, hi = -reach, reach
            elif data_lo >= 0.0:
                lo = 0.0
            elif data_hi <= 0.0:
                hi = 0.0
            self.set_ylim(lo, hi)

    def step(self, x: Any, y: Any, fmt: Any = "", where: Any = "pre", label: Any = "", color: Any = None, **kwargs: Any) -> Any:
        """Staircase line through `x`/`y`; `where` picks the corner placement."""
        if where in ("pre", "post"):
            return self.plot(x, y, fmt, label=label, color=color,
                             drawstyle=f"steps-{where}", **kwargs)
        elif where == "mid":
            x_out, y_out = _mid_steps(x, y)
            return self.plot(x_out, y_out, fmt, label=label, color=color, drawstyle="steps-post", **kwargs)
        else:
            raise ValueError(f"unsupported where: {where!r}")

    def stairs(self, values: Any, edges: Any = None, baseline: Any = 0.0, orientation: Any = "vertical", fill: Any = False,
               color: Any = None, label: Any = "", **kwargs: Any) -> Any:
        """Step chart from bin `values` and `edges` (one longer than `values`)."""
        v = _as_f64(values)
        if edges is None:
            e = np.arange(v.size + 1.0)
        else:
            e = _as_f64(edges)
            if e.size != v.size + 1:
                raise ValueError("edges must have len(values) + 1 entries")
        if orientation not in ("vertical", "horizontal"):
            raise ValueError(f"unsupported orientation: {orientation!r}")
        # A `stairs` is a StepPatch, so it takes patch properties such as
        # `hatch`. The line renderer draws the same staircase but cannot hatch
        # it, so only the keys it knows reach it; the rest stay ignored.
        allowed = _PATCH_KWARGS | frozenset(["data"])
        unexpected = sorted(key for key in kwargs if key not in allowed)
        if unexpected:
            raise TypeError(
                f"stairs() got an unexpected keyword argument {unexpected[0]!r}")
        honoured = _LINE2D_KWARGS if not fill else frozenset(
            ["alpha", "ec", "edgecolor", "fc", "facecolor", "linewidth", "lw"])
        for key in kwargs:
            if key not in honoured:
                _ignored(f"stairs({key}=...)")
        base = None if baseline is None else _as_f64(baseline)
        if base is not None:
            # Matplotlib pins the baseline to the axis edge, so autoscaling
            # adds no margin beyond it.
            sticky = self._sticky_y if orientation == "vertical" else self._sticky_x
            sticky.append(float(np.min(base)))
        runs = _stairs_runs(v, base)
        outlines = [(xs, ys) for xs, ys in (_stairs_outline(e, v, base, i0, i1, orientation)
                                            for i0, i1 in runs)]
        edge = kwargs.get("edgecolor", kwargs.get("ec"))
        if not fill:
            stroke = edge if edge is not None else color
            if stroke is None:
                stroke = self._next_color()
            handles = []
            for index, (xs, ys) in enumerate(outlines):
                handles.extend(self.plot(
                    xs, ys, color=stroke,
                    label=label if index == 0 else "",
                    **{key: value for key, value in kwargs.items()
                       if key in _LINE2D_KWARGS}))
            return handles
        # A filled `stairs` is one StepPatch: `color` fills it, `alpha` applies to
        # the whole patch, and no edge is drawn unless one is asked for.
        alpha = kwargs.get("alpha")
        linewidth = kwargs.get("linewidth", kwargs.get("lw"))
        face = kwargs.get("facecolor", kwargs.get("fc")) or color
        if face is None:
            face = self._next_color(patch=True)
        for index, (xs, ys) in enumerate(outlines):
            ring_x = np.concatenate([xs, xs[:1]])
            ring_y = np.concatenate([ys, ys[:1]])
            self._append_band(_band(np.ascontiguousarray(ring_x),
                                    np.ascontiguousarray(ring_y), face,
                                    None if alpha is None else float(alpha),
                                    label if index == 0 else ""))
        if edge is not None:
            for xs, ys in outlines:
                self.plot(xs, ys, color=edge, alpha=alpha, label="",
                          linewidth=linewidth if linewidth is not None else 1.0)
        return None


def _stairs_runs(values: Any, base: Any) -> list[tuple[int, int]]:
    """Index ranges of the steps that have a place on the plot.

    Matplotlib's StepPatch breaks the staircase at a NaN value or baseline, so
    each run of finite steps is drawn on its own.
    """
    finite = np.isfinite(values)
    if base is not None:
        finite = finite & np.isfinite(base)
    runs, start = [], None
    for index, ok in enumerate(finite):
        if ok and start is None:
            start = index
        elif not ok and start is not None:
            runs.append((start, index))
            start = None
    if start is not None:
        runs.append((start, finite.size))
    return runs


def _stairs_outline(edges: Any, values: Any, base: Any, start: int, stop: int,
                    orientation: Any) -> Any:
    """The StepPatch path of one run, as `(x, y)` in plot coordinates."""
    along = np.repeat(edges[start:stop + 1], 2)
    steps = np.repeat(values[start:stop], 2)
    if base is None:
        across = np.concatenate([steps[:1], steps, steps[-1:]])
    elif np.asarray(base).size == 1:
        across = np.concatenate([[float(base[0])], steps, [float(base[0])]])
    else:
        under = np.repeat(base[start:stop], 2)[::-1]
        across = np.concatenate([[under[-1]], steps, under[:1], under[:1],
                                 under, under[-1:]])
        along = np.concatenate([along, along[::-1]])
    return ((along, across) if orientation == "vertical"
            else (across, along))


def _hist_datasets(x: Any) -> Any:
    """The per-dataset arrays of a multi-histogram call, or `None`."""
    if isinstance(x, (list, tuple)) and x:
        try:
            candidate = np.asarray(x, dtype=np.float64)
            if candidate.ndim == 2:
                return list(candidate)
            if candidate.ndim == 1:
                return [candidate]
        except (TypeError, ValueError):
            # Ragged sample sizes are the usual multi-histogram input.
            return [_as_f64(item) for item in x]
    elif isinstance(x, np.ndarray) and x.ndim == 2:
        return list(x)
    return None


def _hist_centers(edges: Any, align: Any) -> Any:
    """`(bar_align, centers)` for a histogram's bin edges."""
    bar_align = "edge" if align in ("left", "edge") else "center"
    centers = (edges[:-1] if bar_align == "edge"
               else (edges[:-1] + edges[1:]) / 2.0)
    return bar_align, centers


def _hist_step_x(edges: Any, count: Any) -> Any:
    """Staircase x coordinates with one repeated edge per bin."""
    sx = np.empty(2 * count)
    sx[0::2], sx[1::2] = edges[:-1], edges[1:]
    return sx


def _hist_steps(edges: Any, counts: Any) -> Any:
    """`(x, y)` staircase of a vertical step histogram."""
    sx = _hist_step_x(edges, counts.size)
    sy = np.empty(2 * counts.size)
    sy[0::2], sy[1::2] = counts, counts
    return sx, sy


def _xy_defaults(gx: Any, gy: Any) -> tuple[Any, Any]:
    """Fill the missing side of an `(x, y)` pair with point indices."""
    if gx is None:
        return np.arange(np.asarray(gy).size), gy
    if gy is None:
        return np.arange(np.asarray(gx).size), gx
    return gx, gy


def _hist_steps_horizontal(edges: Any, counts: Any) -> Any:
    """`(x, y)` staircase of a horizontal step histogram."""
    sx = np.repeat(counts, 2)
    sy = np.empty(2 * counts.size)
    sy[0::2], sy[1::2] = edges[:-1], edges[1:]
    return sx, sy


# Bound by `_plotting` once every module is imported: importing
# these at module scope would create cycles between the modules.
if TYPE_CHECKING:
    from ._cm import _norm_values
    from ._config import rcParams
    from ._plot_helpers import (
        _as_f64,
        _band,
        _bar_colors,
        _check_same_length,
        _colors,
        _convert_units,
        _err_pair,
        _fill,
        _line_colors,
        _line_styles,
        _mid_steps,
        _parse_fmt,
        _plot_args,
        _resolve_data_args,
        _runs,
        _scatter_colors,
        _series,
        _sizes,
        _stem_fmt,
    )

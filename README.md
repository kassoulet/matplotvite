# Matplotvite

[![CI](https://github.com/kassoulet/matplotvite/actions/workflows/ci.yml/badge.svg)](https://github.com/kassoulet/matplotvite/actions/workflows/ci.yml)
[![Version](https://img.shields.io/pypi/v/matplotvite?label=version)](https://pypi.org/project/matplotvite/)
[![Python](https://img.shields.io/pypi/pyversions/matplotvite?label=python)](https://pypi.org/project/matplotvite/)
[![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](https://github.com/kassoulet/matplotvite#license)
[![OpenSSF Scorecard](https://api.securityscorecards.dev/projects/github.com/kassoulet/matplotvite/badge)](https://securityscorecards.dev/viewer/?uri=github.com/kassoulet/matplotvite)
[![lintlint star rating](https://img.shields.io/static/v1?label=lintlint&message=%E2%98%85%E2%98%86%E2%98%86%E2%98%86%E2%98%86&color=orange)](https://github.com/kassoulet/lintlint)

**Matplotlib's plotting API, Rust speed.**

Matplotvite aims to be a drop-in replacement for matplotlib when you only need
to save figures to files. Change one import:

```python
import matplotvite as plt   # instead of: import matplotlib.pyplot as plt
```

Your existing `plot` / `scatter` / `imshow` / `savefig` code then produces the
same kind of figure, typically **10–35× faster**, and the only Python package it
needs is **NumPy**.

### Why

Matplotlib is the standard way to plot from Python, but it is slow and heavy
when all you want is a static image: report generators, web services, CLI tools,
CI jobs, containers. Matplotvite keeps the API people already know and replaces
everything underneath:

- **Same API.** Covers 95% of the matplotlib call sites found in matplotlib's
  own test suite, and renders 389 of the 507 scripts in matplotlib's example
  gallery unchanged. Also usable as a [pandas plotting backend](docs/pandas.rst).
- **Fast.** Layout, drawing, rasterisation and encoding all run in Rust, and
  subplots render in parallel. See [measured performance](#measured-performance).
- **Light.** One `abi3` wheel per platform, with fonts and all 182 colormaps
  built in. There is no matplotlib, Pillow, Cairo or fontconfig to install.
- **Outputs.** PNG, SVG, vector PDF (with selectable text), lossless WebP, and
  EPS.

### What it is not

- **Not interactive.** `show()` draws nothing. Interactive display is planned
  for a later, GPUI-based version.
- **Not 3-D.** `Axes3D` accepts the API but draws flat. `tripcolor`/`tricontour`
  and other specialised matplotlib modules are not implemented.
- **Not finished.** The project is experimental and does not cover the full
  matplotlib API. The API may change between releases, so check the output
  before relying on it in production.

Links: [example gallery](https://kassoulet.github.io/matplotvite/) ·
[benchmarks](https://kassoulet.github.io/matplotvite/benchmarks.html) ·
[architecture](architecture.md) · [supported API](#whats-supported) ·
[roadmap](ROADMAP.md)

## Quick start

```bash
uv pip install matplotvite
```

```python
import numpy as np
import matplotvite as plt

x = np.linspace(0, 10, 200)
plt.figure(figsize=(8, 5))
plt.plot(x, np.sin(x), label="sin", color="red")
plt.plot(x, np.cos(x), label="cos")
plt.xlabel("x"); plt.ylabel("y"); plt.title("Demo"); plt.legend()
plt.savefig("demo.png")  # or "demo.svg" / "demo.pdf" / "demo.webp" / "demo.eps"
```

Gridded data, contours and a colorbar:

```python
import numpy as np
import matplotvite as plt

x = np.linspace(-3, 3, 120)
y = np.linspace(-3, 3, 120)
z = np.exp(-(x[None, :] ** 2 + y[:, None] ** 2))

plt.figure(figsize=(6, 4))
plt.contourf(x, y, z, levels=8)
plt.colorbar(label="density")
plt.title("Gaussian bump")
plt.savefig("contours.png")
```

With pandas:

```python
import pandas as pd
import matplotvite

pd.options.plotting.backend = "matplotvite"
frame.plot(kind="bar")
```

The [installation and quickstart guide](https://kassoulet.github.io/matplotvite/api/quickstart.html)
goes further.

## Install

Wheels are published to PyPI from each `v*` version tag:

- Linux glibc and musl 1.2 (x86_64, aarch64)
- macOS (arm64, x86_64)
- Windows (x64, arm64)

The wheels use CPython's stable ABI (`cp310-abi3`), so one wheel covers CPython
3.10 and newer. A free-threaded CPython 3.14 cannot load that wheel, because the
stable ABI does not cover free-threaded builds before 3.15, so `cp314-cp314t`
wheels are published for Linux x86_64, macOS (arm64, x86_64) and Windows (x64)
as well. Every other platform, and the remaining free-threaded ones, installs
from the sdist. The latest release is 0.7.0, and every later version tag
publishes automatically.

The default `matplotvite` wheels use the `ruviz` backend:

```bash
uv pip install matplotvite
```

The `matplotvite-ruviz` wheel distribution remains available with the same
backend and platform coverage, and installs the same `matplotvite` import name,
so install either `matplotvite` or `matplotvite-ruviz`, not both:

```bash
uv pip install matplotvite-ruviz
```

No compiler is needed. `matplotvite.backend_name()` returns `"ruviz"` for both.

### Build from source

```bash
uv pip install maturin numpy
maturin develop --release
```

The build needs Rust 1.92+ (the MSRV), `maturin`, and CPython with development
headers.

### Plotting backends

The default build uses the `ruviz` backend. The optional `plotters` backend
stays available as a Cargo feature. Build the native builder with plotters:

```bash
cargo build -p matplotvite --no-default-features --features plotters
```

For a Python development build with plotters:

```bash
maturin develop --release --no-default-features --features python,abi3,plotters
```

When both `plotters` and `ruviz` are enabled, `ruviz` takes precedence. The
`ruviz` backend needs Rust 1.92 or newer, which is the project MSRV. Call
`matplotvite.backend_name()` to check which backend a build uses.

### Python support

Matplotvite supports CPython 3.10 through 3.14. CI tests every supported minor
version at least once, using the stable-ABI wheel on Linux. On macOS and
Windows it uses the current hosted interpreters. The free-threaded 3.14 build
runs the full test suite from a source build in the full test suite workflow.
PyPy is not tested.

CPython 3.9 reached its upstream end-of-life on 31 October 2025 and is no longer
supported. 3.10 reached its end-of-life on 31 October 2026 but is still
supported for now. When a Python version is dropped, the changelog records it;
under the pre-1.0 compatibility policy this counts as a minor change.

### API stability

The public API is every name listed in `matplotvite.__all__`, plus the
documented methods and attributes of exported classes. Versions follow
[Semantic Versioning](https://semver.org/spec/v2.0.0.html). Before 1.0, minor
releases may break compatibility, and patch releases contain only fixes and
backward-compatible additions. A deprecated public API emits a `FutureWarning`
for at least one minor release before it is removed, and the change is listed
in [CHANGELOG.md](CHANGELOG.md). The
[compatibility policy](CONTRIBUTING.md#compatibility-and-deprecation-policy)
has the details. The Rust crate is not published yet and has no stability
promise of its own.

Type stubs (`.pyi`) and the PEP 561 `py.typed` marker ship in the wheel, so
editors and type checkers see the public API. CI runs `stubtest` against the
installed wheel to catch stubs that no longer match the code.

## Measured performance

These are typical end-to-end timings from `tools/benchmark.py`, comparing
Matplotvite's plotters and ruviz backends against matplotlib's Agg backend on
the same figures and data. Timings depend on the machine and its load, so they
are not a general guarantee.

| Workload | plotters | ruviz | matplotlib |
|---|---:|---:|---:|
| Single line, 100 points, PNG | 6.80 ms | 6.41 ms | 83.43 ms |
| Single line, 1,000 points, PNG | 3.90 ms | 6.51 ms | 85.19 ms |
| Single line, 10,000 points, PNG | 5.03 ms | 7.14 ms | 85.21 ms |
| Single line, 100,000 points, PNG | 7.00 ms | 8.18 ms | 120.45 ms |
| Five series, 2,000 points each, PNG | 7.22 ms | 12.14 ms | 129.29 ms |
| 2×2 subplot grid, PNG | 7.76 ms | 13.01 ms | 141.67 ms |
| Scatter, 5,000 points, PNG | 6.35 ms | 11.57 ms | 176.56 ms |
| Scatter, 50,000 points, PNG | 7.01 ms | 10.92 ms | 138.21 ms |
| Bar chart, 20 categories, PNG | 7.07 ms | 7.32 ms | 118.64 ms |
| Filled contours, 160×160, PNG | 11.86 ms | 16.81 ms | 71.14 ms |
| Hexagonal bins, 5,000 points, PNG | 12.93 ms | 30.16 ms | 105.84 ms |
| SVG export, 1,000 points | 0.59 ms | 0.67 ms | 70.13 ms |
| PDF export, 1,000 points | 2.93 ms | 3.97 ms | 70.67 ms |
| Cold CLI process, plot, and save | 247.90 ms | 253.70 ms | 832.30 ms |

Measured on a Linux x86_64 host (Python 3.12.3, matplotlib 3.11.2, Matplotvite
0.7.0). Timings vary with machine load, so reproduce them on your target
system. The full suite has 34 workloads and also covers histograms, box and
violin plots, contour lines, images and quad meshes, 2-D histograms, quiver
fields, datetime axes and repeated saves. The
[benchmark page](https://kassoulet.github.io/matplotvite/benchmarks.html) has
the full matrix, ratios and methodology.

### Why it is fast

- Dense line series are simplified to sub-pixel resolution before drawing.
- For PNG/WebP, dense series, scatter and collection markers are drawn into a
  single raster layer, and hexbin cells and filled-contour interiors are drawn
  in batches. As a result, the slow paths scale with output resolution, not
  with input size.
- Opaque PNG figures with several panels, or with at least 1,000 plotted
  primitives, render through a 2× oversampled bitmap backend that skips SVG
  generation and resvg. Small single-panel plots, marker-heavy panels,
  transparent output, embedded images, WebP, SVG and PDF use the vector path.
- Subplot panels render in parallel with Rayon. Calling `savefig()` again on an
  unchanged figure reuses the bytes it already encoded.

### Thread safety

The pyplot helpers keep a process-wide figure registry protected by a lock,
and each thread has its own current figure: `plt.plot()` draws on the figure its
thread created or activated last. Two threads must not change one `Figure` or
`Axes` at the same time. `Figure` objects are independent of each other, so the
object-oriented API is the simplest path for concurrent work.

## Dependencies

The wheel is a compiled Rust extension. Nearly all of it is Rust; lossless WebP
encoding compiles the bundled libwebp C sources. You do not need to install any
system graphics stack (Cairo, Pango, fontconfig). At runtime, Python needs only
NumPy.

| Layer | Direct dependency | Language / boundary |
|---|---|---|
| Python runtime | `numpy` | the only required Python package |
| Native FFI | `pyo3` → CPython, `numpy` crate → NumPy C API | **non-Rust boundary**: CPython and NumPy are C/C++; these crates contain `unsafe` FFI code |
| Rendering | `ruviz` (default), optional `plotters` | Rust |
| Rendering | `resvg`, `usvg`, `tiny-skia` | Rust (`tiny-skia` contains some `unsafe` SIMD internals) |
| Rendering | `svg2pdf`, `pdf-writer`, `png` | Rust |
| WebP | `webp` → bundled `libwebp-sys` | C library compiled into the extension |
| Text | `ab_glyph` plus the `usvg`/`svg2pdf` font stack | Rust; only the embedded DejaVu Sans and Geist faces are loaded |
| Data / parallelism | `ndarray`, `rayon` | Rust |
| Fonts | DejaVu Sans regular/bold, Geist serif/mono TTFs | Bitstream Vera / OFL, embedded in the binary (see `assets/fonts/`) |
| Build | Rust 1.92+ (MSRV), `maturin`, CPython (with development headers) | NumPy is only needed to import the built module |

The font stack also pulls in `fontdb`, `ttf-parser`, `rustybuzz`, `subsetter`,
`libc` and `memmap2` indirectly. They are not direct dependencies and need no
system packages.

Matplotvite's own code contains no `unsafe`. Unsafe and foreign code exists
only in dependencies: the `pyo3`/`numpy` FFI, OS bindings in indirect
dependencies, and libwebp's C sources. The drawing path never starts another
process and never links a system graphics library.

## What's supported

### Line, marker and statistical plots
- `plot(x, y, label=, color=)` — NumPy arrays are passed to Rust without copying (zero-copy through PyO3)
- `plot(data=df, x="col_x", y="col_y")` — pandas DataFrame/Series input. The
  Series name is the default label, and its index is used when `x` is omitted
- `datetime`/`datetime64`/pandas `Timestamp` x values — matplotlib date numbers,
  date ticks aligned to calendar units, explicit date limits/ticks, and time-of-day labels
- string x values — categorical positions with tick labels and normal bar alignment
- `plot` styling: `linestyle`/`ls`, `linewidth`/`lw`, `marker`, `markersize`/`ms`,
  `markerfacecolor`/`mfc`, `markeredgecolor`/`mec`, `markeredgewidth`/`mew`, `alpha`,
  `drawstyle="steps-pre"|"steps-post"`, and fmt shorthand (`plot(x, y, "r--o")`)
- `scatter(x, y, s=, c=, alpha=, cmap=, marker=)` — per-point sizes and colours,
  markers `o s ^ v < > D x + .`, with a legend handle when labelled
- `errorbar(x, y, yerr=, xerr=, fmt=, capsize=, ecolor=)` — scalar, per-point or
  `(2, N)` asymmetric errors, optional caps, and `fmt` markers
- `quiver(X, Y, U, V)` / `quiver(U, V)` — vector-field arrows with `scale`,
  `pivot`, per-arrow colours and head sizing
- `specgram(x, NFFT=, Fs=, noverlap=, cmap=)` — short-time spectrum computed with
  NumPy and drawn through `imshow`
- `bar(x, height, width=, bottom=, color=, edgecolor=, align=, alpha=, yerr=)` and
  `barh(...)` — one colour or one per bar, optional edges and error bars. Returns a
  `BarContainer` whose handles support `set_facecolor`/`set_alpha`, with a legend swatch
  when labelled
- `hue=` and `style=` — split one `plot`, `scatter` or `bar` call into groups, from a
  column name with `data=` or one value per point. `hue` gives each group the next
  cycle colour, `style` the next dash pattern, marker shape or alpha level; the
  legend gets one entry per group, titled by a named column, and the two keywords
  share that one legend
- `bar_label(container, labels=, fmt=, label_type=, padding=)` — value labels on bars;
  `padding` is in points, as in matplotlib
- `grouped_bar(data, tick_labels=, labels=, bottom=)` — side-by-side bars for a
  mapping or 2-D array, returning one `BarContainer` per series
- Figure-level wrappers: `relplot(x=, y=, data=, kind="scatter"|"line", row=, col=,
  col_wrap=, hue=, palette=, legend=)` draws scatter or line panels on a
  `FacetGrid`; `displot(..., kind="hist"|"kde"|"ecdf")` draws histogram, KDE or
  ECDF panels; `catplot(..., kind="strip"|"swarm"|"bar"|"point"|"violin")` draws
  categorical panels. All three split data with `row`/`col`/`col_wrap`, group
  with `hue` (dodging where the panel plot supports it), and add a figure-level
  legend. `pairplot(data=, vars=, hue=, kind="scatter"|"reg",
  diag_kind="auto"|"hist"|"kde", corner=)` builds a `PairGrid` with scatter or
  regression off-diagonal cells and histogram or KDE diagonals
- `hist(x, bins=, density=, cumulative=, orientation=, color=)` — drawn with `bar`
  (or as a `step`/`stepfilled` outline), returning `(counts, edges, handles)`. As a
  safety limit, a 1-D histogram has at most 4096 bins (matplotlib has no such limit)
- `step(x, y, where="pre"|"post"|"mid")` and `stairs(values, edges=, baseline=, fill=)` —
  staircase lines, with optional fill to a baseline
  (`where="mid"` places corners at interval midpoints)
- `boxplot(x, notch=, vert=, patch_artist=, labels=)` / `bxp(stats, ...)` — boxes,
  whiskers, caps, medians and fliers (outliers beyond 1.5 × IQR), with notched
  outlines, horizontal orientation and optional filled boxes. `cbook.boxplot_stats`
  exposes the same statistics so you can plot them separately
- `violinplot(dataset, positions=, vert=, widths=)` — Gaussian-KDE violins with
  optional mean, median, extrema and quantile lines
- `stem(x, y, linefmt=, markerfmt=, basefmt=)` — segments plus markers and a baseline (`orientation="horizontal"` works)
- `pie(x, labels=, autopct=, colors=, explode=, startangle=)` — filled wedges with
  equal aspect, returning `(wedges, texts, autotexts)`
- `stackplot(x, *ys, colors=, alpha=)` — cumulative filled layers (`baseline="zero"` or `"sym"`)
- `eventplot(positions, lineoffsets=, linelengths=, colors=)` — one short line per
  event, one row per positions array
- `broken_barh(xranges, yrange, colors=)` — draws `(start, width)` pairs as bars; edge colour and alpha are applied
- `fill_between(x, y1, y2, where=, color=, alpha=)`, `fill_betweenx` and `fill(...)` —
  filled polygons. A `where` mask splits the fill into separate runs, and `label=` adds a legend swatch
- `axhline`/`axvline`/`axhspan`/`axvspan` — reference lines and bands spanning a
  fraction of the axes, placed using the final axis limits
- `axline(xy1, xy2=, slope=)` — infinite line clipped to the axes; it does not affect the axis limits
- `hlines(y, xmin, xmax, colors=, linestyles=)` / `vlines(...)` — groups of line segments, with optional `linewidths`
- `Path` / `PathPatch` — unit shapes, compound and transformed paths, deepcopy and clip helpers
- `collections.EventCollection` — positions, orientation, offsets, lengths, colors and generic property setters
- `data=` dictionaries: string arguments are looked up as keys in `data=` for
  the main plotting and fill functions (`plot`, `step`, `bar`, `barh`, `errorbar`,
  `stackplot`, `boxplot`, `violinplot`, `pie`, `imshow`, `fill`, `fill_between`,
  `fill_betweenx`)

### Gridded data
- `imshow(X, cmap=, vmin=, vmax=, extent=, origin=, aspect=, interpolation=, alpha=)` —
  2-D arrays mapped through a colormap, or `(H, W, 3|4)` RGB(A) arrays. Supports
  nearest/antialiased/bilinear interpolation hints and a constant opacity
- `imread(path | file-like)` — reads PNGs with a decoder written on the standard
  library alone, covering grayscale, palette, RGB and alpha images at 1/2/4/8/16-bit
  depth. Other formats use Pillow when it is installed
- `contour(X, Y, Z, levels=, colors=, cmap=, linewidths=, alpha=)` — contour
  lines computed by marching squares
- `contourf(X, Y, Z, levels=, colors=, cmap=, alpha=, hatches=)` — filled contour
  bands, with hatched bands when `hatches=` gives one pattern per band
  (`contour` takes `hatches=` too, and an explicit `colors=` list colours the
  hatch, as matplotlib draws it in the band's edge colour)
- `contours.clabel(levels=, fmt=, colors=, fontsize=)` — labels each contour level
  at the midpoint of its longest segment (`manual=True` raises)
- `pcolormesh(X, Y, Z, cmap=, vmin=, vmax=)` — quad mesh, drawn as an image
  (also `pcolor`/`pcolorfast`; accepts cell edges or cell centres)
- `hist2d(x, y, bins=, cmap=, cmin=, cmax=)` — 2-D histogram, drawn as an image;
  returns `(counts, xedges, yedges, image)`
- `hexbin(x, y, gridsize=, C=, cmap=, mincnt=)` — hexagonal binning with cells
  coloured by the colormap; returns a collection holding the counts and cell centres
- `matshow(Z, ...)` — shows a 2-D array with `imshow`, using an equal aspect and
  the origin at the top by default
- `colormaps`, `get_cmap(name)`, `cm` and `set_cmap` — all 182 matplotlib colormap
  names (including every `_r` reversal). The colour tables are embedded
  in the wheel, so matplotlib is not needed at runtime
- `colorbar(mappable, ax=, label=, location=, orientation=, extend=, extendfrac=,
  fraction=, aspect=, shrink=)` — gradient strip with min/mid/max ticks, one per
  axes. `location=`/`orientation=` pick the side, `extend=` draws the open ends
  inside the bar's box, and a bar for a contour set takes the set's `extend` and
  `extendfrac` when the call gives none
- `Colorbar(ax, cmap=, norm=, boundaries=, orientation=, drawedges=, extend=, extendfrac=)`
  — builds a vertical or horizontal colorbar directly, with its own axes geometry.
  `extend=` adds triangular or rectangular ends, with `extendfrac` lengths
  set explicitly or computed. `ColorbarBase` is also accepted.
  `cbar.ax.set_yscale("log")` / `set_ylim(...)` and their x-axis equivalents
  change the colorbar's scale or range

### Axes, ticks and layout
- `figure(figsize=, dpi=, facecolor=, edgecolor=)` / `subplots(...)`,
  `subplot`, `gca`, `gcf`, `axes`
- `xlabel` / `ylabel` / `title` (all with `fontsize=`), `xlim` / `ylim`
- `legend(loc=, ncol=, frameon=, fontsize=, title=, title_fontsize=, bbox_to_anchor=)` —
  named or `(x, y)` locations, multi-column layouts, titles and `bbox_to_anchor`
  positions in axes fractions. Entries follow the order artists were created, except
  that bar containers come last; histogram bars keep their creation position
- `xticks(ticks, labels=, rotation=, fontsize=)` / `yticks(...)` — manual ticks, drawn
  with their labels, rotation and size
- Tick locators and formatters through `ax.xaxis` / `ax.yaxis`: `MultipleLocator`,
  `MaxNLocator`, `LinearLocator`, `LogLocator`, `FixedLocator` and `FixedFormatter`
  set the tick positions and labels that are drawn
- `tick_params(axis=, labelsize=, length=, width=, color=, rotation=)` — styling for
  tick labels and tick marks
- `minorticks_on()`/`minorticks_off()` — the setting is stored, but minor ticks are not drawn
- `grid(visible, axis="both", linestyle=, linewidth=, alpha=, color=)` — styled gridlines
- `set_xscale`/`set_yscale`, `semilogx`, `semilogy`, `loglog` and the pyplot
  `xscale`/`yscale` functions — linear, log (any positive base), `symlog`, `logit`, `asinh`, and
  `function`/`functionlog` scales, plus classes registered with `register_scale`.
  Positions and limits are transformed, while tick labels keep data values
- `set_aspect("equal" | "auto" | <number>)` — shrinks the plotting box, like
  matplotlib's `adjustable="box"` (images default to `"equal"`)
- `set(**kwargs)` shorthand, `axis("off" | "on" | "equal" | "scaled" | [limits])`,
  `invert_xaxis`/`invert_yaxis`
- `GridSpec` and `SubplotSpec` via `fig.add_gridspec(...)`, including row/column spans
  and `width_ratios`/`height_ratios`. `subplot2grid((rows, cols), (row, col),
  rowspan=, colspan=)` is a shortcut for the same layouts
- `subplot_mosaic(...)` with named panels and empty cells
- `fig.suptitle(...)` and `fig.subplots(..., sharex=, sharey=, squeeze=)`
- `twinx()` / `twiny()` for independent scales on a shared panel
- `ax.inset_axes([x, y, w, h])` creates a child axes, placed as fractions of the parent axes
- `fig.add_axes([x, y, w, h])` — the rectangle is the plotting area itself, not
  a panel that also includes tick and label margins
- `matplotvite.mpl_toolkits.axes_grid1.inset_locator.inset_axes` /
  `zoomed_inset_axes` for the common inset-locator calls
- `figaspect(aspect)` returns a `(width, height)` pair for an aspect ratio
- `subplot(projection="polar")` / `polar=True` and the geographic `aitoff`,
  `hammer`, `lambert` and `mollweide` projections. `Axes3D` and `SkewXAxes` are
  registered so that code using them runs, but they draw flat. Custom projection
  classes registered with `register_projection` receive the
  base `_set_lim_and_transforms` hook
- `tight_layout`/`subplots_adjust`/`set_in_layout` — accepted and ignored, because
  panels are already sized to fit the figure

The inset-locator module lives under `matplotvite.mpl_toolkits`. The wheel does
not install a top-level `mpl_toolkits` package, so it cannot replace or hide
matplotlib's `axes_grid1`, `mplot3d` or `axisartist`. Code that imports
`mpl_toolkits.axes_grid1.inset_locator` must import from
`matplotvite.mpl_toolkits` instead when matplotlib is not installed.

### Text, colours and styles
- `text(x, y, s, color=, fontsize=, ha=, va=, transform=)` — data, `ax.transAxes` or
  `fig.transFigure` coordinates, with `\n` line breaks. `annotate(text, xy, xytext=)`
  adds a straight arrow, and `fig.text(...)` / `plt.figtext(...)` place text in
  figure fractions, above the panels
- Titles, labels, legends and text accept a small `$...$` math subset: `x^2`,
  `e^{-x}`, subscripts, fractions, roots and Greek/symbol commands such as `\alpha`.
  With DejaVu Sans, superscripts, subscripts and symbols are drawn as Unicode
  characters. The Geist faces lack some of those glyphs and write them in
  parentheses instead
- Colors: all 148 CSS4 names (plus `tab:*` aliases), hex strings, RGB/RGBA tuples,
  `C0`–`C9` and `0`–`9` cycle references, and `"none"`/`"transparent"`
- `rc("lines", linewidth=2)`, `rc_context`, `rcParams`, `rcdefaults` — settings are
  stored, and `rc_context` restores them on exit. Only these keys change the output:
  `lines.linewidth`, `lines.markersize`, `lines.markerlinewidth`,
  `axes.labelsize`, `axes.titlesize`, `font.size`, `font.family`, `legend.fontsize`,
  `figure.dpi` and `image.interpolation`. `font.family` selects one of
  the embedded faces (`sans-serif`/`DejaVu Sans`, `serif`/`Geist Serif`,
  `monospace`/`Geist Mono`); `title`/`xlabel`/`ylabel`/`text`/`suptitle`/`legend`
  accept `fontfamily=` to override it for one text element
- `style.use`, `style.context`, `style.available`, and `rcParams` style presets
- `setp(artist, **kwargs)` / `getp(artist, *names)` — call the matching `set_*`/`get_*`
  methods by name. Unknown names raise `AttributeError`; values are not validated

### Saving
- `savefig(path | file-like | None, format=, dpi=, bbox_inches="tight", transparent=,
  facecolor=, edgecolor=, compression=)` — PNG, SVG, vector PDF (text stays selectable;
  the page is sized from `figsize`), lossless WebP, and EPS (which wraps a raster
  image). With no path it returns the encoded `bytes`. PNG compression is `"fast"`
  (default), `"default"`, or `"best"`

### Pandas plotting backend

Matplotvite implements pandas' backend protocol, so you can draw pandas
objects with the normal `.plot()` API (see [Quick start](#quick-start)).
`DataFrame.plot()` / `Series.plot()` support `line`, `bar`, `barh`, `hist`,
`box`, `area`, `scatter` and `pie`, including datetime, categorical and
MultiIndex indexes. An unknown `kind` raises `ValueError` rather than drawing a
different chart, and `subplots=True` is not implemented. The
[pandas backend guide](docs/pandas.rst) lists the supported pandas versions and
the defaults for each kind.

### Introspection

`get_xlim`/`get_ylim`, `get_position`, `get_window_extent`, `get_visible`/`set_visible`,
`remove`, `clear`, `add_artist`/`add_patch`, `get_children`, `get_transform`,
`get_figure`, `get_facecolor`, and `get_alpha`. Visibility changes, removed
artists and custom tick positions/labels all show up in the output. `FT2Font` exposes glyph names,
`load_char`, and `get_kerning`/`Kerning` for scripts that inspect fonts.

### Accepted but ignored

So that existing scripts run unchanged, these calls are accepted but do nothing:
`show`, `draw`, `pause`, `ion`, `ioff`, `update`, `margins`, `autoscale`,
`set_clip_on`, `set_path_effects`, `xkcd`, `quiverkey`, `label_outer`,
`secondary_xaxis`/`secondary_yaxis`, `set_xmargin`/`set_ymargin` and
`locator_params`. `psd` and `magnitude_spectrum` draw nothing, and `barbs` draws
quiver arrows instead of wind barbs. The first time you call a function that
cannot change the output, it emits a `RuntimeWarning`. The harvested gallery
manifests count how many ignored calls each case makes. Known matplotlib
artist, legend and figure properties are accepted and ignored in the same way.
Unknown keyword arguments raise `TypeError`, so a misspelt argument is never
silently dropped.

### Not supported

- True 3-D projection geometry (`Axes3D` accepts the API but draws flat),
  tripcolor/tricontour, and other specialised matplotlib modules
- Interactive display (planned for a future GPUI-based version)

## Compatibility testing

### API coverage

[TRACE.md](TRACE.md) sorts the matplotlib calls in matplotlib's own test suite
into implemented, accepted-and-ignored, and missing APIs. It currently reports
**9 558 / 10 098 (95%) implemented**, 540 accepted and ignored, and none missing.
CI re-runs the trace against matplotlib 3.11.2 and fails if the implemented
count drops (`tools/trace_unsupported.py --check`).

### Gallery and visual comparison

The gallery and performance pages are generated from the repository:

```bash
python tools/build_pages.py --out dist
# open dist/index.html or dist/benchmarks.html
```

The gallery examples are defined in `examples/samples.py`. Both the page
generator and `tests/test_samples.py` run every example. The "Complex app"
category shows a whole application module instead of a snippet: the KARIOS
image-registration report figures from `examples/karios_figures.py`.

To run the benchmark suite and the visual comparison:

```bash
python tools/benchmark.py
python tools/benchmark.py --both \
  --plotters-python .venv-plotters/bin/python
python tools/visual_compare.py visual --json visual_diff.json
```

The `--both` command measures both builds in separate processes and writes the
combined data to `tools/benchmarks_data.json`, plus `dist/benchmarks.html` and
`dist/benchmark_scaling.png`. The current Python is used for ruviz unless
`--ruviz-python` is given. Add `--quick` for a faster check. If one backend
cannot run a case, the case is skipped and shown as `n/a` on the page.

The visual comparison renders every gallery example with both matplotlib and
matplotvite and records, for each one, the RMS pixel difference and the
percentage of pixels that differ visibly. It skips examples whose optional
dependency is missing, so it covers the same material as the gallery. CI
uploads `visual_diff.json` together with a side-by-side HTML gallery. With
`--format svg`, both sides are exported as SVG first; the Pages build uses this
to write `dist/svg-comparison.html`, which the galleries page links to. It also
writes `dist/svg-comparison-plotters.html` from `dist/visual-svg-plotters` when
the plotters backend gallery was generated.

### Harvested comparison galleries

Three more galleries are built from other projects' material instead of
`examples/samples.py`. Build the extension first with `maturin develop --release`:

```bash
# Matplotlib's @image_comparison cases. This needs an sdist or git checkout,
# because the wheel ships the tests but not their baseline images.
python tools/harvest_matplotlib.py --out dist/mpl-corpus
# Matplotlib's gallery examples (a sparse checkout of galleries/examples is enough).
python tools/harvest_matplotlib.py --examples path/to/matplotlib --out dist/mpl-examples
# Seaborn's examples, sorted into pass / needs-API / unsupported.
python tools/harvest_seaborn.py --out dist/seaborn-gallery
```

Each command writes an `index.html` and a `manifest.json`. The baseline gallery
copies its reference images next to the page, so the page still works when the
folder is moved. The default ruviz build uses those commands directly. To
generate the comparison galleries with the optional plotters backend, build the
extension with `maturin develop --release --no-default-features --features
python,abi3,plotters`, set `MATPLOTVITE_GALLERY_BACKEND=plotters`, and use the
same commands with `-plotters` output directories (for example
`--out dist/mpl-corpus-plotters`, `--out dist/mpl-examples-plotters` and
`dist/visual-svg-plotters`). The gallery tools fail when
`MATPLOTVITE_GALLERY_BACKEND` does not match `matplotvite.backend_name()`. The
Pages build runs both backends and links the plotters gallery beside each
default gallery.

Results on the matplotlib 3.11.2 checkout used here:

- **Examples gallery: 389 of 507** scripts render, with no remaining API errors.
  114 are interactive, 3-D, GUI/toolkit or otherwise depend on their
  environment, and 4 are blank because they only print text or save no figure.
- **Matplotlib corpus: 495 of 526** cases render (0 failed, 26 unsupported,
  5 blank), with no remaining backend or projection failures.

The pixel metrics read PNGs through matplotlib. Without it, the corpus gallery
still renders, and each case records a `metrics_error`. PDF, SVG and EPS
baselines are rasterised at the size of the rendered PNG when `pypdfium2`,
`cairosvg` and Ghostscript, respectively, are available. These outputs are
build artifacts under `dist/` and are not committed (they are in `.gitignore`).

The baseline corpus is committed as `tests/mpl_corpus.json`: 526 rewritten
snippets plus the SHA-256 hash of every expected image. Refresh it with
`--write-metadata`, check it with `--check-metadata` (CI does), and render only
added or changed cases with `--changed-from`. Six simple Seaborn wrapper scenes
(`lineplot`, `scatterplot`, `barplot`, `histplot`, `boxplot`, `heatmap`) have
committed matplotlib reference images and RGBA pixel-RMS tests in
`tests/test_seaborn_parity.py`.

To regenerate all three galleries as a check:

```bash
pytest -m gallery
```

The default test run skips the `gallery` tests, and each one also skips itself
when its checkout is missing. CI rebuilds the same galleries, uploads them as
the `galleries-<sha>` artifact for each commit, and writes each gallery's status
counts and the artifact link into the job summary.

The harvested snippets run inside the Python process, with the same filesystem
and network access as the user running them. Only run them against the pinned
matplotlib and Seaborn versions that CI uses, never against an unpinned
checkout. The counts are an upper bound, because helper code imported from
those projects may do part of the work.

## Development

### Test

```bash
maturin develop --release
uv pip install pytest ruff ty
pytest
ruff check python tests tools examples
ty check python/matplotvite  # advisory until existing diagnostics are cleared
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
cargo test -p matplotvite-core --no-default-features
cargo deny check
```

The Python suite runs every gallery example, both through the gallery runner
and as a standalone snippet. It also checks a matrix that maps each feature to
the examples that use it. `pytest -m gallery` also regenerates the harvested
matplotlib/Seaborn galleries; it is skipped by default and when the external
checkouts are missing.

The `prek` commit-msg hook rejects `Co-Authored-By` trailers, so leave
attribution out of commit messages. To run the same check by hand, use
`python tools/check_commit_message.py <file>`.

### Benchmark regression checks

CI compares the benchmark suite against `tools/benchmark_baseline.json` and
reports when the speedup over matplotlib drops by more than 30%
(`tools/benchmark_guard.py`). The budget is wide because a single run on a
shared CI host is noisy. The guard only warns by default and exits non-zero
only with `--fail`, so benchmark noise never fails a CI run.

For less noisy measurements of the Rust output stages, there is a separate
Criterion suite:

```bash
cargo bench -p matplotvite-core --bench render
```

It measures SVG rasterisation at three figure sizes, plus dense-line and
filled-polygon cases, PNG encoding at fast/default/best compression, lossless
WebP encoding, and vector PDF conversion. Results are written under
`target/criterion/`; use `--quick` for a short smoke run. CI runs the quick
suite, compares it against `benches/criterion_baseline.json` with
`tools/criterion_guard.py` (25% budget, warning only; `--fail` makes it fail
the run), and uploads the estimates as workflow artifacts. To refresh the
baseline:

```bash
cargo bench -p matplotvite-core --bench render -- --quick
python tools/criterion_guard.py target/criterion benches/criterion_baseline.json --write
```

### Security

The same required scan runs before every push (through `prek`) and in the CI
security job. It checks Cargo.lock with `cargo audit`, scans the shipped Python
package with Bandit, and audits the installed Python packages with `pip-audit`:

```bash
cargo install cargo-audit --locked
uv pip install "bandit>=1.9" "pip-audit>=2.9" numpy
python tools/security_audit.py
```

`cargo audit` currently reports two crates as unmaintained, `rustybuzz` and
`ttf-parser`. Both come in indirectly through `svg2pdf 0.13`, which pins
`usvg 0.45`, while the renderer itself uses resvg/usvg 0.50 directly. There
are no known vulnerabilities. This should be revisited once `svg2pdf` updates
its usvg dependency. The tight-PDF tests must pass before that upgrade, so the
hand-assembled PDF path is not changed on its own.

CI also runs `cargo deny check` to enforce the licence, duplicate-version,
banned-crate and registry-source policies. The `svg2pdf 0.13` dependency tree
is the one documented exception to the duplicate-version rule. The MSRV check
compiles with Rust 1.92.

## Contributing

[CONTRIBUTING.md](CONTRIBUTING.md) covers the development setup, the checks to
run, and the compatibility policy. Everyone taking part is expected to follow
the [Code of Conduct](CODE_OF_CONDUCT.md). Report vulnerabilities privately as
described in [SECURITY.md](SECURITY.md). Released changes are listed in
[CHANGELOG.md](CHANGELOG.md).

## License

Licensed under either of

* Apache License, Version 2.0 ([`LICENSE-APACHE`](LICENSE-APACHE))
* MIT license ([`LICENSE-MIT`](LICENSE-MIT))

at your option. Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work shall be dual licensed as above, without any additional terms or conditions.

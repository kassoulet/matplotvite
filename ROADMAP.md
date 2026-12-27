# Matplotvite — Roadmap

> Tracking progress toward a NumPy-only, Rust-rendered subset of Matplotlib's static API.
> TRACE.md baseline: **9 558 / 10 098 call sites implemented (95%)** across 91 real-world matplotlib test files; 540 are accepted-and-ignored and none are missing.
> CI runs `tools/trace_unsupported.py --check` against `tools/trace_baseline.json` and fails on any drop.
> Regenerate with `python tools/trace_unsupported.py <matplotlib/tests> TRACE.md` — it introspects the live
> `matplotvite` module/`Axes`/`Figure` API and each callable's accepted kwargs, so counts can't go stale again.

## Release status

- **Current version: 0.7.0** — milestones 0.1 through 0.7 are complete. Since 0.6.0 it clips series to the axes rectangle and closes the remaining Matplotlib gallery API errors: custom and function scales, custom and geographic projections, 3-D/skew compatibility shims, `polar=True` axes construction, standard-library PNG `imread`, polar bar linewidths, `FT2Font` glyph/kerning queries, and `cbook.boxplot_stats`. It also adds musllinux wheels and creation-order legend entries. The Rust code is now a Cargo workspace: `matplotvite-core` builds without Python, `matplotvite` exposes the native builder, and `matplotvite-py` is the thin extension module. On the Python side, `Axes` is split into plotting, statistics, field and decoration mixins.
- **0.7 (released)** — widens the parity corpus (Matplotlib's own tests and example gallery, Seaborn's gallery) and adds pandas `.plot()` compatibility. The checked-in corpus metadata, Seaborn wrapper pixel diffs and pandas backend are all included.
- **0.8** turns the Seaborn needs-API ranking into plot families: joint/marginal axes, FacetGrid/PairGrid grids, hue grouping with confidence bands, and the distribution/composition plots. Every item below is done except `clustermap`, which is not planned.
- **After 0.8 — static parity** — the work now follows the Matplotlib corpus metric: sum of `mismatch_pct` over the scored cases, currently **5826.40** over 423 scored cases. Each change is measured with a full run and must not raise that sum. The remaining gaps are listed in *Static parity gaps* below.
- Interactive/GUI work built on **GPUI** is planned for a later version, after 0.6.

---

## ✅ 0.1 — Core line chart (done)

- [x] `figure(figsize)` / `close()`
- [x] `plot(x, y, label=, color=)` — NumPy arrays, zero-copy via PyO3; repeated data sets (`plot(x1, y1, x2, y2, ...)`) return one `Line2D` handle each, and the handle's `set_color`/`set_data`/`set_label` setters mutate the drawn series
- [x] `xlabel` / `ylabel` / `title`
- [x] `legend()`
- [x] `savefig(path)` — PNG & SVG encoded in Rust, written by the Python layer; no Pillow
- [x] `subplots(nrows, ncols)`, `subplot(r,c,i)`, `gca()`, `gcf()`
- [x] `Axes`: `plot`, `set_title/xlabel/ylabel`, `legend`, `set_xlim/ylim`, `xlim/ylim`
- [x] Color: named (`red/r/green/g/blue/b/orange/black/k`) + hex strings + tab10 auto-cycle
- [x] Embedded DejaVu Sans (regular/bold) and Geist (serif, mono) fonts — no system font deps

---

## ✅ 0.2 — Plot style & axis control (done)

> TRACE priorities: `plot` kwargs (lw ×44, marker ×35, linestyle ×14, alpha ×10), `savefig` kwargs (format ×112, dpi ×8, bbox_inches ×10), `axis` ×11, `grid` ×28, `xticks/yticks`.

### 0.2.1 `plot()` kwargs
- [x] `linestyle` / `ls` — solid, dashed, dotted and dashdot (dashdot is approximated); fmt shorthand `"r--o"` / positional `plot(x, y, "g--")`
- [x] `linewidth` / `lw`
- [x] `marker` on `plot()` — `o s ^ v < > D x + .` drawn with the scatter marker primitives
- [x] `markersize` / `ms`, `markerfacecolor` / `mfc`, `markeredgecolor` / `mec`, `markeredgewidth` / `mew`
- [x] `alpha` (line + marker transparency)
- [x] `drawstyle` — `"default"`, `"steps-pre"`, `"steps-post"` (other values raise)

### 0.2.2 Color system
- [x] Full CSS named colors (148) in `_colors.py` — CSS4 names plus `tab:*` aliases for the tab10 palette
- [x] RGB tuple `(r, g, b)` and RGBA tuple `(r, g, b, a)` — 0–1 floats, plus hex strings
- [x] `C0`–`C9` shorthand (tab10 cycle references) and bare `0`–`9` aliases
- [x] `"none"` / `"transparent"` color

### 0.2.3 Axes control
- [x] `grid(visible, axis, which, linestyle, linewidth, alpha, color)` — styled major gridlines on x, y or both
- [x] `xticks(ticks, labels, rotation, fontsize)` / `yticks(...)` — manual ticks and labels, ticks are drawn by the renderer
- [x] `tick_params(axis, labelsize, length, width, color, rotation)` — label size/colour/rotation and tick mark length/width/colour
- [x] `axis("off" | "on" | "equal" | "scaled" | "auto" | [xmin,xmax,ymin,ymax])`
- [x] `set_aspect("equal" | float)` — box shrink, see 0.4
- [x] `axhline(y, color=, linestyle=, linewidth=, xmin=, xmax=)` / `axvline(x, ...)` — axes-fraction ends resolved against the final limits at draw time; `zorder` ignored
- [x] `axhspan(ymin, ymax, xmin=, xmax=)` / `axvspan` (shaded band) — drawn as an unedged bar rectangle over an axes-fraction span

### 0.2.4 Text & annotations
- [x] `text(x, y, s, color=, fontsize=, ha=, va=)`
- [x] `text(..., transform=)` — `ax.transAxes`, `fig.transFigure` and data coordinates
- [x] `fig.text(...)` / `plt.figtext(...)` — figure-fraction text drawn above the panels so it is never clipped, with no axes required; other `Text` properties (`rotation`, `usetex`, `math_fontfamily`, font families, ...) are accepted but not drawn yet
- [x] `annotate(text, xy, xytext=)` — label plus straight arrow; `arrowprops` styling is accepted but ignored

### 0.2.5 Fill
- [x] `fill_between(x, y1, y2, where=, color=, alpha=)` / `fill_betweenx` / `fill(...)` — polygons in data space, `where` runs emitted separately (`interpolate`/`step`/`hatch` ignored); `label=` adds a legend swatch

### 0.2.6 Legend kwargs
- [x] `loc` — `"best"`, cardinal strings, 2-tuple
- [x] `ncol` / `ncols`, `frameon`, `fontsize`, `title`, `title_fontsize`
- [x] `bbox_to_anchor` — axes-fraction or data coordinates
- [x] Creation-order entries, with bar containers listed last and histogram bars kept in creation order

### 0.2.7 savefig / figure kwargs
- [x] `savefig(format=, dpi=)` — `format` overrides the file extension
- [x] `savefig(bbox_inches="tight", transparent=)` — tight crops PNG pixels / rewrites the SVG viewBox
- [x] `savefig(facecolor=, edgecolor=)`
- [x] `figure(dpi=, facecolor=, edgecolor=)` / `subplots(...)` pass-through
- [x] `savefig()` returning bytes (no path) and writing to file-like objects

### 0.2.8 Font sizes
- [x] `title(fontsize=)`, `xlabel(fontsize=)`, `ylabel(fontsize=)`, and `text(fontsize=)`
- [x] Global `rcParams` font size (`font.size`, `axes.labelsize`, `axes.titlesize`, `legend.fontsize`)
- [x] Font families backed by the embedded faces: `rcParams["font.family"]` selects DejaVu Sans / Geist Serif / Geist Mono, and `title`, `xlabel`, `ylabel`, `text`, `suptitle` and `legend` accept `fontfamily=`

---

## ✅ 0.3 — New plot types & layout (done)

> TRACE priorities: `scatter` ×176 Axes / ×30 pyplot, `bar` ×81, `hist` ×74, `twinx` ×31, `tight_layout` ×20.

### 0.3.1 New plot types
- [x] `scatter(x, y, s=, c=, alpha=, cmap=, label=, marker=)` — per-point sizes, explicit colours or cmap-mapped values, markers `o s ^ v < > D x + .`, legend handle for labelled series
- [x] `errorbar(...)` — includes scalar / per-point / `(2, N)` errors, caps, `ecolor`, and `fmt` colours/markers
- [x] `bar(x, height, width=, bottom=, color=, edgecolor=, align=, alpha=, yerr=)` / `barh(...)` — rectangles drawn in pixel space, returning a `BarContainer` of mutable handles; labelled bars get a legend swatch
- [x] `bar_label(container, labels=, fmt=, label_type=, padding=)` — values placed at the bar end or centred
- [x] `hist(x, bins=, density=, cumulative=, color=, alpha=, label=, orientation=)` — implemented over `bar`, returns `(counts, edges, handles)`; `histtype` covers `bar`/`step`/`stepfilled` and `bottom` offsets
- [x] `step(x, y, where="pre"|"post"|"mid", color=, label=)` — delegates to `plot` with `steps-pre`/`steps-post`/`steps-mid`; `where="mid"` now supported
- [x] `stairs(values, edges=, baseline=, fill=)` — staircase built from bin values and edges, optionally filled to a baseline
- [x] `hlines(y, xmin, xmax, colors=, linestyles=)` / `vlines(x, ymin, ymax, ...)` — one segment per entry, per-segment colour and style

### 0.3.2 Log / symlog scales
- [x] `xscale("log" | "linear")` / `yscale(...)` (pyplot + Axes) — layout and every artist map through log10/base, tick labels are converted back; any positive `base` works, `symlog` raises
- [x] `semilogx`, `semilogy`, `loglog` convenience wrappers

### 0.3.3 Layout
- [x] `tight_layout(pad=, h_pad=, w_pad=)` — accepted as a no-op: panels always fill their grid cells, so nothing can clip
- [x] `suptitle(t, fontsize=)` — figure-level title, placed above the panel grid
- [x] `subplots_adjust(left, right, top, bottom, wspace, hspace)` and `set_in_layout`/`set_layout_engine` — `subplots_adjust` updates the subplot grid and spacing; `set_in_layout`/`set_layout_engine` are accepted as no-ops
- [x] Matplotlib default subplot layout — `GridSpec`/`subplots` use Matplotlib's default margins and spacing, `get_position()` returns the subplot cell, and the ruviz renderer places the plot area on that exact figure-fraction box across figure size, dpi and aspect ratio
- [x] `GridSpec` / `subplot_mosaic` — irregular grid layouts through explicit panel bounds
- [x] `twinx()` / `twiny()` — dual axes on same panel, with the second axis on the right/top
- [x] `sharex` / `sharey` in `subplots()` — explicit limits propagate through a shared group; inner tick labels are dropped

### 0.3.4 Style & theming
- [x] `plt.style.use("dark_background" | "ggplot" | "seaborn-v0_8")` — presets change figure/axes colours, text colour and the colour cycle
- [x] `rc`/`rc_context`/`rcParams`/`rcdefaults` — settings are recorded, `rc_context` restores them on exit, and the documented subset below changes rendered output
- [x] `grid(True|False, which=, axis=)` — light gridlines under the data; `visible=None` flips the current state, styling is passed through
- [x] `tick_params(...)` — label size/rotation/colour and tick length/width/colour are rendered
- [x] `axline(xy1, xy2=, slope=)` — infinite line clipped to the axes, excluded from the data limits
- [x] `rcParams` subset that actually changes output: `lines.linewidth`, `lines.markersize`, `lines.markerlinewidth`, `axes.labelsize`, `axes.titlesize`, `font.size`, `legend.fontsize`, `figure.dpi`
- [x] Color cycle customization (`set_prop_cycle`) — lines, scatter, bars and fills consume the cycle
- [x] `plt.show()` as a silent no-op (compatibility)
- [x] `plt.draw()` as a no-op (compatibility)
- [x] `plt.axes()` / `plt.pause()` / `plt.ion()` / `plt.ioff()` compatibility shims

### 0.3.5 Axes introspection (compatibility surface)
- [x] State getters: `get_xlim`/`get_ylim`/`get_xbound`/`get_ybound`, `get_position`/`set_position`, `get_visible`/`set_visible`, `get_facecolor`/`set_facecolor`, `get_alpha`/`set_alpha`, `get_label`/`set_label`, `get_zorder`/`set_zorder`, `get_title`/`get_xlabel`/`get_ylabel`, `get_figure`, `get_children`
- [x] No-ops that keep scripts running: `draw`, `update`, `margins`, `relim`, `autoscale`, `autoscale_view`, `set_clip_on`/`set_clip_path`, `set_path_effects`, `add_artist`/`add_patch`/`add_collection`/`add_line`
- [x] Real behaviour: `remove()` and `set_visible(False)` drop the panel, `axis("off")` hides axes/ticks/labels, `axis("equal"|"auto"|[limits])`, `invert_xaxis`/`invert_yaxis`, `clear`/`cla`, `set(**kwargs)` dispatch
- [x] Tick/label storage: `set_xticks`/`set_yticks`, `set_xticklabels`/`set_yticklabels`, `get_xticks`/`get_yticks`, `get_xticklabels`/`get_yticklabels` — custom ticks and labels are rendered
- [x] `get_window_extent` that accounts for labels/titles rather than the raw grid cell
- [x] `setp`/`getp` cover bar handles (`set_height`/`set_width`/`set_x`/`set_y`, `get_facecolor`) but only artists that expose matching `set_*`/`get_*` methods
- [x] Render artists registered through `add_patch`/`add_collection` — Rectangle/Circle/Polygon-like patches and offset/segment collections

---

## ✅ 0.4 — Advanced plot types (done)

> TRACE: `imshow` ×235, `errorbar` ×82, `boxplot` ×48, `contourf` ×32, `pie` ×26, `stem` ×33.

- [x] `errorbar(x, y, yerr=, xerr=, fmt=, capsize=, ecolor=)`
- [x] `stem(x, y, linefmt=, markerfmt=, basefmt=, bottom=)` — segments over `vlines`, tips via `scatter`, baseline via `hlines`; `orientation="horizontal"` draws sideways stems
- [x] `pie(x, labels=, autopct=, colors=, explode=, startangle=, normalize=)` — wedges as filled polygons with equal aspect, axis off, returns `(wedges, texts, autotexts)`; `shadow` ignored
- [x] `boxplot(x, notch=, vert=, patch_artist=, labels=)` — boxes, whiskers, caps, medians and fliers from 1.5-IQR statistics; notched outlines, horizontal orientation, optional filled boxes and per-dataset labels
- [x] `violinplot(dataset, positions=, vert=, widths=)` — Gaussian KDE per dataset drawn as a filled violin, with optional mean/median/extrema lines, one-sided bodies and quantile markers
- [x] `imshow(X, cmap=, vmin=, vmax=, origin=, extent=, aspect=)` — 2-D arrays via colormap and RGB(A) arrays, embedded as fast PNG data URIs; `interpolation`, scalar or per-pixel `alpha`, and shared `Colorizer` norms honoured
- [x] `imread(path | file-like)` — top-level PNG reader with a standard-library decoder for grayscale, palette, RGB and alpha images at 1/2/4/8/16-bit depth; other formats fall back to Pillow when installed
- [x] `set_aspect('equal' | 'auto' | <number>)` — shrinks the plotting box to fix the data scale (matplotlib's `adjustable="box"`)
- [x] `contour(X, Y, Z, levels=, colors=, cmap=)` — marching-squares iso-lines (`linewidths`/`alpha` accepted but ignored)
- [x] `contourf(X, Y, Z, levels=, colors=, cmap=)` — filled iso-bands by clipping each grid triangle against the level pair (`alpha` accepted but ignored)
- [x] `contour(X, Y, Z, levels=)` / `contourf(...)` with colorbar
- [x] `colorbar(mappable, ax=, label=)` — gradient strip with min/mid/max ticks, one per axes (including multi-panel figures)
- [x] `Colorbar(ax, cmap=, norm=, boundaries=, orientation=, drawedges=, extend=, extendfrac=)` — standalone colorbar construction, including divider geometry for `drawedges`, `ColorbarBase` compatibility, horizontal/vertical orientation, `extend=` triangles or rectangles with explicit or automatic `extendfrac` lengths, and `cbar.ax.set_yscale("log")` / `set_ylim(...)` / x-axis equivalents
- [x] `pcolormesh(X, Y, Z, cmap=, vmin=, vmax=)` / `pcolor` / `pcolorfast` — cells rasterised through the image path, edges or centres accepted (`shading`/`norm` accepted but ignored)
- [x] `hist2d(x, y, bins=, cmap=)` / `hexbin(x, y, gridsize=, cmap=)` — 2-D histograms through the image path and hexagonal binning with colormap-mapped cells, including `C=`, `mincnt=` and per-axis `bins`
- [x] `stackplot(x, *ys, colors=, alpha=)` — cumulative layers over `fill_between` with zero, symmetric and streamgraph (`baseline="wiggle"`) baselines
- [x] `quiver(X, Y, U, V)` — vector field arrows, including the `quiver(U, V)` grid form, `scale`, `pivot` and head sizing
- [x] `stairs(values, edges=, baseline=, fill=)` — staircase built from bin values and edges, optionally filled to a scalar or per-bin baseline, vertical or horizontal; `StepPatch` is exposed for direct use
- [x] `eventplot(positions, orientation=, lineoffsets=, linelengths=, colors=, linestyles=)` — one short line per event, one row per positions array; `linewidths` honoured
- [x] `broken_barh(xranges, yrange, colors=, edgecolor=, alpha=)` — `(start, width)` pairs drawn as bars over a shared y range, edge colour and alpha honoured
- [x] `minorticks_on()` / `minorticks_off()` — recorded only; minor ticks are not rendered
- [x] `setp(artist, **kwargs)` / `getp(artist, *names)` — generic `set_*`/`get_*` dispatch, raising `AttributeError` for unknown names (no validation of values)

---

## ✅ 0.5 — Ecosystem & output (done)

### 0.5.1 Output formats
- [x] PDF output via `svg2pdf` (real vector text, page size from `dpi`)
- [x] `savefig()` to `io.BytesIO` / file-like object
- [x] `savefig()` → `bytes` return (no path argument)
- [x] WebP output option (lossless, alpha-aware)

### 0.5.2 Data integration
- [x] Pandas `DataFrame` / `Series` input (`data=` kwarg, label from Series name)
- [x] `plot(x="col_x", y="col_y", data=df)` sugar
- [x] `datetime64` / `Timestamp` x-axis (date ticks + formatting)
- [x] Categorical x-axis (string ticks, bar alignment)

### 0.5.3 Math text
- [x] LaTeX-ish math subset in titles/labels — `$x^2$`, Greek letters via Unicode fallback

### 0.5.4 Packaging & distribution
- [x] Type stubs (`.pyi`) and `py.typed` for IDE autocomplete and mypy
- [x] Wheel CI: `cp39-abi3` wheels for manylinux and musllinux (x86_64, aarch64), macOS (arm64, x86_64) and Windows (x86_64, arm64); the full test suite runs against the installed wheel, and the sdist is built and rebuilt into a wheel to prove the source distribution is complete
- [x] `maturin publish` GitHub Action on tag push

### 0.5.5 Performance
- [x] Parallel subplot rendering with **Rayon** (independent panels rendered concurrently)
- [x] Incremental re-render: cache unchanged panels, only redraw dirty ones
- [x] Comparison benchmark suite in CI (25 workloads) with an advisory 30% regression report
- [x] Criterion benchmarks for the Rust output stages (rasterize, PNG, WebP, PDF)

---

## Fidelity follow-ups — static render

- [x] Default data margins — autoscaled axes expand by matplotlib's 5% margin on each side, with flat data widened symmetrically and explicit `xlim`/`ylim` left untouched
- [x] Legend `loc="best"` — scores matplotlib's candidate corners in its own order (upper right → center), using the same badness formula (contained line vertices and point offsets, patch overlaps, one per crossing line) against the drawn series, bars, fills, patches and collections, and takes the least-overlapping placement

---

## ✅ 0.6 — Performance & fidelity (done)

> Goal: widen the speed gap and tighten visual parity without giving up vector output.
> Target: no workload below 4× matplotlib and a tracked gallery pixel-diff budget.

### Performance
- [x] Render PNG panels directly instead of building and re-parsing an SVG (2× oversampled bitmap for multi-panel/large figures; WebP, transparent, and image output still use the vector path)
- [x] Extend raster marker layers to every marker source (series markers, error bars, collections)
- [x] Merge filled-contour interiors into runs and clip only boundary cells
- [x] Share cached panel fragments across figures with identical content
- [x] Add an advisory Criterion budget report alongside the end-to-end benchmark guard

### Fidelity
- [x] Pixel-diff the gallery against Matplotlib and track a per-snippet mismatch metric
- [x] Match marker shapes and cap/join styles exactly — every documented marker (`o s p P h H 8 * X d v ^ < > 1-4 x + | _`) is drawn from matplotlib's own unit paths in both the vector and raster marker layers; solid lines use `projecting` caps and `round` joins (the backend union's false miter point and inner notch are filled and split away), and dashes keep `butt` caps with `round` joins (dash sequences follow Matplotlib's linewidth-scaled lengths)
- [x] Honour `imshow(interpolation=, alpha=)` and `contour(linewidths=, alpha=)`
- [x] Use real glyph metrics for text alignment and legend packing
- [x] Verify alpha compositing and colour conversion against Matplotlib

---

## ✅ 0.7 — Corpus & ecosystem compatibility (done)

> Goal: stop relying on a hand-written gallery as our only parity evidence. Harvest other projects' own
> reference outputs, and widen the entry points users actually call.
> Every harvested snippet is tracked by its per-snippet `mismatch_pct` / `rms`, the same metric
> `tools/visual_compare.py` uses against Matplotlib Agg.

### Matplotlib test corpus
- [x] Harvest `lib/matplotlib/tests/baseline_images` — `tools/harvest_matplotlib.py` pulls every `@image_comparison` case out of a checkout, rewrites the standalone ones into snippets, renders them with matplotvite and writes a baseline-vs-ours gallery plus a JSON manifest. The current Matplotlib 3.11.2 corpus run has 526 cases: 495 rendering, 0 failing, 26 unsupported and 5 blank. Backend PDF/PS/SVG and projection cases now render; the two blank PS transparency cases are intentionally transparent. The failures remain the concrete gap list. The wheel ships `test_*.py` but not the images, so the tool needs an sdist or git clone (its default search is `dist/mpl-sdist/`)
- [x] Harvest the gallery examples — `tools/harvest_matplotlib.py --examples <checkout>` rewrites every script under `galleries/examples`, strips the interactive tail, renders it and writes a per-category gallery whose failures are the gap list. On Matplotlib 3.11.2, 389 of 507 render; 0 need API, 114 are interactive, 3-D, GUI/toolkit or otherwise environment-specific, and 4 are blank because their scripts print text or create no saved figure. `examples/` now lives at `galleries/examples` in the checkout, so a sparse checkout of that path is enough
- [x] Keep the galleries reproducible — `pytest -m gallery` regenerates all three from local checkouts and skips when they are absent (the default `pytest` run deselects the marker), and CI publishes the HTML plus relative baseline copies as a build artifact
- [x] Check in the corpus as generated metadata (snippet source + expected-image hash), refreshed by a tool rather than hand-copied, and diff only the snippets a change actually touches — `tests/mpl_corpus.json` holds all 526 Matplotlib 3.11.2 cases with their rewritten snippets and SHA-256 baseline hashes. `--write-metadata` regenerates it, `--check-metadata` fails CI when it is stale, and `--changed-from` renders only added or changed snippets.

### Seaborn gallery
- [x] Harvest Seaborn's `examples/` gallery — `tools/harvest_seaborn.py` parses every script and classifies each `sns.*` call against our Matplotlib surface. Seaborn's gallery images are docs build artifacts, so statuses are static capability statements rather than image diffs. The current gallery has no theming-only example: 0 pass, 48 needs-API, 1 unsupported (`clustermap`)
- [x] Report Seaborn compatibility as pass / needs-API / unsupported, and feed the needs-API list back into TRACE priorities — the report ranks the missing capabilities (`jointplot`/`JointGrid` and `FacetGrid`/`PairGrid` at the top, then `relplot`, `displot`, `lmplot`, `lineplot`, `catplot`, `violinplot`), alongside any `plt.*` call we cannot express
- [x] Cover the Seaborn plots that are thin wrappers over API we already have with pixel-diff tests — `tests/test_seaborn_parity.py` renders six shared scenes for `lineplot`, `scatterplot`, `barplot`, `histplot`, `boxplot` and `heatmap`, then diffs them against committed Matplotlib references. The scenes exercise the underlying bands, markers, grouped bars, density bars, box statistics and annotated matrices our API exposes.

### Pandas `.plot()`
- [x] Ship a `pandas` plotting backend module so `pd.options.plotting.backend = "matplotvite"` works, covering `kind=` line, bar, barh, hist, box, area, scatter and pie — `_pandas.py` implements the backend protocol and the public `plot` dispatches pandas frames, with grouped/stacked bars, areas, density histograms, boxes, scatter and pies.
- [x] Verify `df.plot()` / `Series.plot()` against pandas + Matplotlib for index handling (datetime, categorical, MultiIndex), axis labels, legend and kwarg pass-through — `tests/test_pandas_backend.py` covers all kinds, Series/DataFrame defaults, datetime date locators, categorical labels, flattened MultiIndex axes, style/layout keywords and existing axes.
- [x] Document the supported pandas version matrix and the behaviour for unimplemented `kind=` values (raise clearly rather than drawing something wrong) — `docs/pandas.rst` lists the supported pandas 2.x/3.x matrix, kinds and pandas-matching defaults; unknown kinds raise `ValueError` and `subplots=True` raises `NotImplementedError`.

---

## ✅ 0.8 — Plot families the Seaborn gallery asks for (done, unreleased)

> Goal: turn the needs-API ranking into actual plot families, so seaborn-style figures can be expressed
> through our Matplotlib surface. The order below follows how many of Seaborn's 48 needs-API gallery
> examples want each capability (`python tools/harvest_seaborn.py` re-ranks them).

### Joint & marginal axes (6 examples)
- [x] `jointplot` / `JointGrid` layout — a main axes plus top/right marginal axes sharing the limits, with axes-level `kind=` presets (scatter, hist, kde, reg, hex). `kde` draws bivariate Gaussian KDE contours (`fill=True` fills them), `reg` a scatter with an OLS line and confidence band, and `hex` hexagonal bins
- [x] Marginal histograms and KDE curves, including the shared tick grid and the space reserved for a figure-level legend — histogram bars, `_kde`-based curves, the shared tick grid and the empty `ax_legend` cell above the right marginal; `hue=` colours the joint points by group and fills that cell with one entry per group

### Multi-axes grids (6 examples)
- [x] `FacetGrid` / `PairGrid` over `subplots` — row/col variables, shared or independent axes, per-facet titles and figure-level legend. `FacetGrid` wraps columns with `col_wrap`, `set_titles` names each facet and `set_axis_labels` labels the outer axes; `PairGrid` takes `vars`/`x_vars`/`y_vars` and a single deduplicated legend serves both
- [x] Per-facet plot calls (strip, box, line) without rebuilding the figure for each cell — `FacetGrid.map`/`map_dataframe` and `PairGrid.map`/`map_diag`/`map_offdiag`/`map_lower`/`map_upper` call the plotting function once per facet (and per hue group) on that cell's axes

### Grouping and uncertainty (~18 examples)
- [x] `hue` grouping that maps groups to the colour cycle — `plot`, `scatter` and `bar` draw one group each in the next cycle colour, with one legend entry per group and a legend title for a named column; `jointplot` does the same and also takes a named colormap via `palette=`
- [x] `style` grouping that maps groups to markers and linestyles, so hue and style can share one legend — `plot` cycles the dash patterns, `scatter` the marker shapes and `bar` the alpha levels; with `hue=` each entry is one pair of values labelled `"hue, style"`, in one legend
- [x] Confidence bands around a line (bootstrap mean ± CI) drawn as a filled band with the same alpha/legend semantics as Seaborn — `lineplot` reduces repeated x values with `estimator=` (mean by default), draws a bootstrap CI band (`errorbar=`, `ci=`, `n_boot=`, `seed=`) or `sd`/`se` band, and supports `hue=`, `style=`, `palette=`, `sort=` and legend entries
- [x] Violin bodies (KDE silhouette plus inner quartiles) and jittered/swarmed categorical positions — long/wide-form `plt.violinplot` draws KDE bodies with `inner=` box/quartile/point/stick marks, `split=True`, hue dodging and legends while keeping classic dataset calls; `stripplot` adds jittered points and `swarmplot` a deterministic beeswarm layout, both with orientation, grouping, dodging and legends
- [x] Point estimates with error bars (`pointplot`, `barplot`) — `barplot` draws estimator bars with bootstrap CI/`sd`/`se` error bars, hue dodging, palette/color saturation, horizontal orientation and `err_kws`; `pointplot` joins category estimates with markers and capped error bars, with hue lines, dodging and orientation

### Distribution and composition (~16 examples)
- [x] Histogram and ECDF statistics (`stat=count/density/probability`) with stacked and `multiple=dodge/fill` bars — `histplot` supports count/density/probability/percent/frequency stats, weighted and wide-form samples, `multiple=layer/stack/dodge/fill`, cumulative bins, horizontal orientation and hue legends; `ecdfplot` draws cumulative step curves with proportion/count/percent stats, complementary curves, weights, hue groups and wide-form data
- [x] Annotated matrices for `heatmap` — `pcolormesh` with per-cell text and diverging colour maps. `heatmap` draws the grid over `imshow`, writes per-cell `annot` text with adaptive contrast, masks cells, draws cell borders and a colour bar, centres a diverging scale with `center=`, and reads tick labels from DataFrames
- [x] KDE curves on arbitrary axes (`kdeplot`) including bivariate contours — univariate density or cumulative curves with `fill=`, and bivariate density contours with `levels=`/`thresh=`; `hue=` draws one coloured, labelled group per level with a palette from a colormap name or colour list

### Regression (4 examples)
- [x] Ordinary-least-squares fit with a confidence band and scatter (`regplot`), dependency-free; a statsmodels path stays optional for the model-based variants — `regplot(x, y, data=, ax=, ci=95, scatter=, fit_reg=, truncate=, scatter_kws=, line_kws=)` draws the points, OLS line and shaded mean band in one colour, sharing the fit helpers with the `jointplot` regression kind. Statsmodels-based variants (logistic, residual plots, `lmplot`) remain out of scope

### Figure-level wrappers (~18 examples)
- [x] `relplot`, `displot` and `catplot` build a `FacetGrid` and map the matching family plot onto each facet — scatter/line, histogram/KDE/ECDF, and strip/swarm/bar/point/violin panels with row/col splits, hue grouping, palettes and a figure-level legend; `pairplot` maps scatter or regression cells and histogram/KDE diagonals over a `PairGrid`, including hue groups and a `corner` layout

### Not planned
- [ ] `clustermap` — hierarchical clustering and dendrogram layout need SciPy, which the dependency-free renderer does not take on

---

## 🔧 Static parity gaps (working list)

> The corpus ships no failure list any more: 495 of 526 cases render, and the
> remaining difference is pixels. This is the gap list the metric points at.
> Each line names the cause we already found, so the next change starts from a
> diagnosis instead of a screenshot.

Worst cases in the current run (423 scored):

| Case | Mismatch |
|------|----------|
| `test_colorbar/test_colorbar_contourf_extend_patches` | 67.3 % |
| `test_colorbar/test_colorbar_extend_drawedges` | 66.5 % |
| `test_figure/test_subfigure_ss` | 64.5 % |
| `test_image/test_rgba_antialias` | 63.3 % |
| `test_axes/test_contour_hatching` | 59.5 % |
| `test_offsetbox/test_offsetbox_clipping` | 58.9 % |
| `test_figure/test_subfigure` | 57.6 % |
| `test_contour/test_hatch_colors` | 57.1 % |
| `test_figure/test_subfigure_double` | 56.4 % |
| `test_axes/test_pcolormesh` | 55.6 % |

Known causes, not yet fixed:

- [ ] A filled contour does not draw the `extend=` under and over bands, so an
      extended `contourf` loses its lowest and highest colours at the edges of
      the data (`test_colorbar_contourf_extend_patches`, `contourf_extend`)
- [ ] A colorbar does not draw the `drawedges` dividers between its bands
      (`test_colorbar_extend_drawedges`)
- [ ] A colorbar ignores `boundaries=` and `alpha=`
- [ ] A subfigure grid gives its cells about half the width Matplotlib gives
      them, so its panels are narrow and the bar beside them moves
      (`test_subfigure_ss`, `test_subfigure_double`)
- [ ] A subfigure case with a `fig.legend` has no legend box, and the subfigure
      face colours are not drawn (`test_subfigure`, `test_subfigure_ss`)
- [ ] A contour hatch keeps its own density and phase, so it is sparser and
      shifted against Matplotlib's dpi/6 spacing (`test_contour_hatching`,
      `test_hatch_colors`)
- [ ] `imshow(interpolation_stage=)` is accepted but does not change the
      sampling point
- [ ] `location=` on a colorbar gives a band only under a subfigure group; a
      plain figure grid keeps the vertical strip beside the axes

---

## 🔮 Later — Interactive & GUI (GPUI)

> Planned after 0.6: an optional interactive window built on GPUI. The static
> renderer and the default wheel stay headless and dependency-free.

- [ ] Separate, feature-gated crate (for example `matplotvite-gpui`) so the base wheel never links a GUI toolkit
- [ ] GPUI window with panning, zooming, hover readouts and legend toggles
- [ ] Incremental redraws from the Rust drawing model without rebuilding Python state
- [ ] Reuse the panel layout, colour and marker code; only the presentation backend changes
- [ ] GPU-backed preview for large series, with `savefig` remaining the source of truth for output
- [ ] `plt.show()` opens the GPUI window when it is installed and stays a no-op otherwise

---

## ✅ Rust-native crate foundation (done)

> The renderer is a standalone Rust library, not only a Python extension.

- [x] Split the Cargo workspace into `matplotvite-core` (model, layout, draw, raster and export, with no Python dependency by default), `matplotvite` (the builder API) and `matplotvite-py` (the thin PyO3 module).
- [x] Provide the core surface (`Figure`, `subplots`, `plot`, labels, legend, limits, `savefig`) through `matplotvite::Figure`/`Axes`, and document how the Python facade and the Rust API share one drawing model in `architecture.md`.
- [x] Keep both front ends aligned with shared golden images and `cargo test -p matplotvite`; CI tests `matplotvite-core` without Python features.

## Out of scope (forever)

Animation (`FuncAnimation`), widgets, `%matplotlib inline`, and non-GPUI GUI backends (TkAgg, Qt, etc.). Interactive windows are a future GPUI target, not part of the static library.

---

## Cross-cutting / always-on

- Benchmarks page vs matplotlib — built from the checked-in results; refresh with `tools/benchmark.py`
- Backend comparison page — every gallery snippet run through Matplotlib Agg with per-snippet timings
- Comparison galleries harvested from Matplotlib's `@image_comparison` tests, Matplotlib's examples and Seaborn's examples — regenerated with `pytest -m gallery` (skipped when the checkouts are absent) and published as the `galleries-<sha>` CI artifact, with reference images copied alongside the HTML
- prek pre-commit hooks: fast checks only — `cargo fmt`, `cargo clippy --deny warnings`, whitespace/EOF checks, Bandit, and a commit-msg check that rejects `Co-Authored-By` trailers
- prek pre-push hooks: `cargo test`, `pytest` (after `maturin develop --release`), and the mandatory security audit
- Mandatory security scan on pre-push and CI: `cargo audit`, Bandit on runtime Python, `pip-audit`, and secret-key detection
- Python test matrix: 3.10 → 3.14 on every PR (`maturin develop --release`, then `pytest`)

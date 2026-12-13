# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
Before 1.0, a minor release may contain a breaking change; see
[CONTRIBUTING.md](CONTRIBUTING.md) for the compatibility policy.

## [Unreleased]

### Added

- `matplotvite::Figure::show()` displays the figure in a window through an
  optional Iced backend: it renders the same PNG that `savefig` writes and
  blocks until the window closes. The backend sits behind the `iced` feature so
  the default build still links no GUI toolkit; without the feature `show()`
  returns an error that names the missing backend. Python `plt.show()` and
  `Figure.show()` call the same backend; a build without it warns and draws
  nothing, as matplotlib's non-interactive Agg backend does, and
  `Figure.show(warn=False)` stays silent.
- `show()` keeps the figure interactive: drag to pan, `Home` resets both axes
  to autoscale, and the wheel zooms about the pointer (Shift
  or Ctrl limits the wheel to the x or y axis). The arrow keys pan and the plus
  and minus keys zoom, so the figure can be explored without a wheel, and the
  keys act on the panel under the pointer. Ctrl+S, or Cmd+S on macOS, writes
  `matplotvite-figure.png` in the working directory, and a taken name gets a
  number instead; the figure is written at its own size and at the current
  limits, and the window shows the saved path. A bar above the figure has Home
  and Save buttons and shows the data values under the pointer. The window draws
  its own title bar, with a close button at its right, so it can be moved,
  maximized and resized without a window manager that draws decorations.
  Each gesture
  redraws the same figure that `savefig` writes, and a two-axis zoom moves both
  axes or neither.
- `jointplot` and `JointGrid` draw a main axes with a top and a right
  marginal axes that share its limits, with the `scatter` and `hist` kinds and
  marginal histogram bars or KDE curves (`marginal_kind="kde"`, built from the
  existing `_kde` helper). The marginals take their tick positions from the
  joint, so their grid lines up with it. The empty cell above the right
  marginal is the room reserved for a figure-level legend, `ax_legend`.
  `hue=` splits the points by one more column: each group takes the next
  colour of the axes cycle and gets one legend entry in that room, or the
  colours of a `palette=` colormap spread evenly over the groups. The `kde`,
  `reg` and `hex` joint kinds are not supported yet and raise `ValueError`.
- `tests/test_matplotlib_conformance.py` checks every function and method
  matplotvite shares with Matplotlib against a committed snapshot of
  Matplotlib 3.11.2's signatures (`tests/matplotlib_signatures.json`, written
  by `tools/mpl_signatures.py`). A new difference fails the suite, and so does
  a known one, listed in `tests/matplotlib_conformance_baseline.json`, that
  has been fixed.
- `WeekdayLocator` and `MicrosecondLocator`; `subplots` and `subfigures` take
  `width_ratios` and `height_ratios`; `Figure` takes `layout`,
  `tight_layout`, `constrained_layout` and `linewidth`.

### Removed

- The GPUI window backend. `show()` keeps the Iced window, which draws on the
  CPU and needs no system packages.

### Changed

- `show()` used to draw one PNG and wait for the window to close. It now keeps
  the figure and redraws it after each pan, reset or zoom, so the window stays
  interactive; the axes boxes are measured when a gesture needs them and
  measured again after the limits change, so wider tick labels at deep zoom do
  not move the anchor under the pointer, and a build without the backend no
  longer copies the panels.
- The PNG renderer samples each panel three times per axis instead of two, so a
  curve or a thin stroke has about ten coverage levels and no visible steps. A
  figure too large for that keeps two samples per axis, and one beyond the
  canvas budget keeps one.
- The window draws the figure at the screen's pixel density, so a high-density
  screen shows the figure sharp instead of stretching a smaller image. The
  factor is read when the window opens, because a window that opens on such a
  screen reports no change.
- A window bigger than its screen is cut down to the screen's size, so a large
  figure opens inside the display instead of asking for a window that no
  display holds.
- The window draws a frame with a bitmap renderer that covers each pixel once
  and blends the shapes that cross it, so a frame costs one pass over the
  window's pixels instead of three samples per axis reduced to one. On a
  1920x1036 window with two 1M-point series a frame takes about 24 ms instead
  of 56 ms, and a 4K frame 56-62 ms instead of 138 ms; the window therefore draws
  the whole window at its own pixels and never stretches a smaller frame, and
  a thin curve has a soft edge instead of a stepped one. The window draws text
  three times its size and averages it down, as a saved frame does, so a
  legend label keeps its letter spacing and a rotated tick label keeps its
  first letters and its place; the axes measure text the same way, so the box
  a pointer maps through is the box on screen. The window also keeps
  a summary of every dense series between its frames, so a 2M-point series is
  read once per gesture. A pointer move lays the axes out once instead of
  twice, which took the move's own work from 28 ms to 14 ms on a 2M-point
  figure, and a frame drawn at fixed limits no longer scans every point to find
  a data range it will not use: on the same figure a frame drawn while the view
  moves took 9 ms instead of 20 ms. A sampled frame fills its buffer a row at a
  time and reduces it to one pixel a row of samples at a time: on a 1920x1036
  window with two 1M-point series a sampled frame takes 42 ms instead of 63 ms.
  The window draws the pixels the renderer writes instead of encoding and
  decoding a PNG for every frame. Every frame is now drawn in a background
  task, so the window keeps answering the pointer while a large figure is
  drawn; one frame is drawn at a time, and a frame older than the one on screen
  is dropped.
- **Breaking:** date numbers count days from Matplotlib's epoch,
  1970-01-01, rather than from year 1, so `date2num` and `num2date` give the
  same values as Matplotlib, and `set_epoch` moves the origin. `num2date` keeps
  microseconds.
- Parameter names, order and defaults follow Matplotlib's, so keyword and
  positional calls written for Matplotlib bind the same way. For example
  `set_visible(b)`, `set_linewidth(w)`, `set_size_inches(w, h)`,
  `set_title(label, fontdict, loc, pad)`, `annotate(text, xy, xytext,
  xycoords, textcoords, ...)`, `fill_between(x, y1, y2, where, interpolate,
  step)` and `imshow(X, cmap, norm, *, ...)`. `color`, `alpha` and `fontsize`
  moved to keyword arguments where Matplotlib has them there.
- `None` means the default wherever Matplotlib reads it that way: the spectral
  methods' `NFFT`, `Fs`, `Fc` and `sides`, `hist(bins=None)` and
  `imshow(origin=None)`.
- `xcorr` and `acorr` normalise by default (`normed=True`), `eventplot` places
  a single row at `lineoffsets` (default 1), `grouped_bar` lays out its bars as
  Matplotlib does, and the date locators take Matplotlib's arguments
  (`YearLocator(base, month, day)`, `MonthLocator(bymonth, bymonthday,
  interval)`, ...) and place the same ticks.
- `plt.xlabel`, `plt.ylabel` and `plt.errorbar` forward their keyword
  arguments, `ax.get_title(loc)` returns the title at that location, and
  `Normalize.autoscale` accepts integer data.
- `plot`, `scatter` and `bar` take `hue=`, a column name with `data=` or one
  value per point. Each group becomes its own line, marker set or bar group in
  the next colour of the axes cycle, with one legend entry per group; a column
  name also titles the legend. Bars keep their positions rather than moving
  side by side.
- `plot`, `scatter` and `bar` also take `style=`, the same way. Each style
  group gets the next dash pattern in `plot`, the next marker shape in
  `scatter` and the next alpha level in `bar`, which has no dash or marker to
  vary. With both keywords each entry is one pair of values, named
  `"hue value, style value"`, in one legend. Legend swatches keep the dash
  pattern and the marker shape, so the groups stay apart there too.

- The marginal axes of a `jointplot` read the joint's tick positions on every
  draw, so `set_xlim`, `set_ylim` or `set_xticks` on the joint keeps their
  ticks and grid lines lined up. `set_tick_grid()` is no longer needed after a
  limit change; it stays as a safe call that re-links the marginals.

- The project site no longer has a separate KARIOS page. The KARIOS report
  figures are now gallery examples in a "Complex app" category, showing the
  full `examples/karios_figures.py` source.

- Python 3.9 is no longer supported: `requires-python` is now 3.10, the
  stable-ABI wheels are `cp310-abi3`, and the test dependencies require
  `pytest>=9`. Python 3.9 left upstream support on 31 October 2025.

### Security

- Updated `serde_json` to 1.0.157, which fixes RUSTSEC-2026-0649 and
  RUSTSEC-2026-0650 (skipped validation of `RawValue` maps, and a stack
  overflow when parsing untrusted input).
- Updated `pin-project-lite` to 0.2.19, the first release that fixes the
  unsound drop guarantee and is not yanked.

### Fixed

- Axes placed with `add_axes` or `set_position` keep room for their axis
  descriptions, so an x or y label no longer overlaps the tick labels.
- Axes placed with `add_axes` keep their exact rectangle with a fixed aspect:
  the aspect shrinks the box around the rectangle's centre instead of
  falling back to the roomier panel margins.
- A legend box now stays inside its axes rectangle. A label wider than the
  panel wraps onto more lines, the line spacing tightens, and the text steps
  down a point at a time until the whole legend fits. Before, the box kept its
  full width, so a wide label ran past the figure edge and its text was cut.
- Legend swatches keep the dash pattern and the marker shape on plain legends
  too. There the legend is drawn by the Plotters backend, which drew every line
  swatch solid and every marker swatch as a circle, so style groups looked the
  same in the legend.
- `bar(style=)` draws the faint groups first, so an opaque group is never
  covered. The bars keep their positions, so a translucent group drawn later
  hid the opaque one and tinted the overlap.

## [0.7.0] - 2026-11-27

### Added

- `Axes.label_outer`, `Axes.quiverkey` and `Axes.pie_label` (with
  `pyplot.pie_label`) now draw their artists: inner tick labels are hidden from
  the subplot position, the quiver key is a scaled arrow with a label, and pie
  labels accept a sequence or an `{absval}`/`{frac}` format string.
- `Axes.locator_params`, `Axes.ticklabel_format`, `Axes.relim`,
  `Axes.get_legend` and `Axes.get_cursor_data` now configure ticks, format
  labels, refresh autoscaled limits, return the legend handle and read image
  pixels respectively; `set_xlim`/`set_ylim` accept Matplotlib's `auto` flag.
- Shared golden-image scenes for violin plots and autoscaled margins, rendered
  by both the Python facade and the native builder through new `Axes::violin`
  and `Axes::margins` methods.
- `pyplot.imsave` writes arrays as PNG natively, JPEG/TIFF through Pillow and
  vector formats through the renderer. The remaining pyplot entry points exist:
  `switch_backend`/`get_backend`, `sca`, `get_figlabels`, `box`, `autoscale`,
  `specgram`, `barbs`, `ecdf`, `figimage`, `draw_all` and
  `draw_if_interactive`, plus `Normalize` and `FuncFormatter` exports.
- `Figure.show`, `waitforbuttonpress` and `ginput` are documented no-op shims
  for the static backend, and `Figure.pick` dispatches pick events to its axes.
- `Axes.violin` draws from pre-computed `cbook.violin_stats` dictionaries, and
  the remaining `Axes` compatibility APIs exist: stored autoscale margins and
  their getters, gridline handles backed by the grid state, clip-path access,
  pick dispatch and the `start_pan`/`drag_pan`/`end_pan` view shifting.
- `Figure` and `Axes` state accessors for the remaining artist properties
  (figure size, DPI and linewidth setters, suptitle/label getters, autoscale
  flags, gid, url, anchor, picker, clip box, transforms, callbacks), plus
  `contains`/`contains_point` hit testing and Matplotlib's cursor formatting.
  The package facade also exposes its lazily delegated names through `dir()`.
- A pandas plotting backend: set `pd.options.plotting.backend = "matplotvite"`
  to draw line, bar, barh, hist, box, area, scatter and pie charts through
  `DataFrame.plot()`/`Series.plot()`, with datetime, categorical and MultiIndex
  index handling.
- Pixel-diff coverage for the Seaborn wrappers that reduce to current API:
  lineplot bands, grouped scatter, bar errors, density histograms, box plots
  and annotated heatmaps, with committed Matplotlib references.
- A checked-in Matplotlib corpus metadata file containing every harvested
  snippet and SHA-256 baseline hash. The harvester can regenerate it with
  `--write-metadata`, fail CI when it drifts with `--check-metadata`, and render
  only changed or new snippets with `--changed-from`.
- A Cargo workspace split into `matplotvite-core` (renderer with no Python
  dependency by default), `matplotvite` (the native `Figure`/`Axes` builder) and
  `matplotvite-py` (the thin PyO3 extension). CI now tests the core crate without
  Python features, and the fuzz target builds against the builder crate.
- A Sphinx API reference built in CI and on the Pages site, a public-API
  docstring coverage gate, `docs`/`test` extras, and a runnable
  `examples/quickstart.py`.
- Coverage gates for Python branch coverage and non-Python Rust lines, property
  tests for scales, ticks and polyline decimation, and a cargo-fuzz target for
  the native panel/render path.
- A Python-enabled fuzz harness that mutates a captured figure payload through
  the real PyO3 panel extraction path, runnable under atheris or deterministically
  without extra dependencies.
- `tools/gallery_render.py` renders the site assets and writes `samples.json`,
  so `tools/build_pages.py --html-only` can build the HTML without re-rendering.
- Colour norms and colormaps are native PyO3 classes: `Normalize`, `LogNorm`,
  `PowerNorm`, `SymLogNorm`, `AsinhNorm`, `TwoSlopeNorm` and `BoundaryNorm` map
  values in Rust, and `Colormap` sampling, reversal, LUT resampling and custom
  registration no longer duplicate their logic in Python.
- A documented pre-1.0 compatibility and deprecation policy, plus a helper that
  emits user-visible `FutureWarning` messages for deprecated APIs.
- Release provenance attestations and an SPDX SBOM for every tagged release, plus
  musllinux wheels for x86_64 and aarch64.
- A release gate that reuses the full CI matrix, plus `twine check` and an
  installed-wheel rendering smoke test.
- Governance files, issue and pull-request templates, citation metadata, and
  project changelog/issue/documentation URLs.
- An explicit Python support policy covering the tested 3.9 through 3.14
  interpreters.
- `matplotvite/__init__.py` is now a re-export facade; the implementation lives
  in `_plotting.py`, with the existing satellite modules imported afterwards
  to preserve their package-level compatibility imports.
- Ticks and tick labels always render through the manual path; the plotters
  mesh now contributes only the axis frame and descriptions, so customised and
  default axes can no longer diverge.
- The Matplotlib harvester is split into harvesting (`mpl_harvest`), isolated
  rendering (`mpl_render`) and metrics (`mpl_metrics`) modules; the
  `harvest_matplotlib` CLI keeps the gallery orchestration and re-exports.
- A shared golden-image suite renders the same scenes through the Python
  facade and the native Rust builder, so the two front ends cannot drift
  without one of the two tests failing.
- A native Rust `Figure`/`Axes` builder covering `plot`, `scatter`, `bar`,
  `barh`, `hist`, `imshow`, `imshow_cmap`, `fill_between`, `contour`/`contourf`,
  `errorbar`, `quiver`, text, annotations, patches, line collections and
  colorbars, with explicit ticks, scales, grid/legend styling, aspect, `add_axes`
  and PNG/SVG/PDF/WebP/EPS output through the same renderer as the Python API.

### Changed

- `Axes` is assembled from plotting, statistics, field and decoration concern
  mixins, and its panel/custom-scale serializers are split into focused helpers,
  so the core class owns layout, ticks and lifecycle rather than every plot family.
- Supply-chain checks now include OpenSSF Scorecard, cargo-deny advisories
  with yanked-crate enforcement, reproducible-wheel verification, and PyPI,
  Python-version, licence, and scorecard badges. The Scorecard workflow also
  renders its SARIF results into a readable HTML page and a per-check run
  summary instead of leaving only the machine-readable file.
- Wheel builds from the sdist are byte-for-byte reproducible. The generated
  wheel-level Rust SBOM is disabled because it embedded pip's temporary build
  path; release artifacts still carry an SPDX SBOM.
- Type stubs now cover every public export, and CI runs `mypy.stubtest`
  against the installed wheel to catch signature drift.
- Public plotting and figure calls now reject unknown keyword arguments with
  `TypeError`; recognized Matplotlib properties that are not rendered are still
  accepted and recorded as ignored. The coverage trace no longer treats
  `**kwargs` as accepting every keyword.
- Legend ordering now derives from each artist's creation sequence number instead
  of a separate label-order list, preserving the bar-container-last rule.
- The Python scale shims now delegate symlog, logit, and asinh transforms to
  Rust. Symlog uses Matplotlib's linear-inside/logarithmic-outside formula,
  asinh includes its linear width, and logit uses base-10 odds.
- Python's automatic tick positions and tick-label budget now come from the
  Rust locator, so the Python and native Rust front ends share one step
  selection; zero positions are normalized to avoid rendering `-0`.
- The coverage trace now separates implemented, accepted-and-ignored, and missing
  call sites, and its baseline fails if an implemented API becomes a no-op shim.
- A contract test keeps the Python panel payload and the Rust `Panel`, `Legend`,
  `Grid`, and `Ticks` field sets in sync.
- Release source distributions now contain only build inputs; development
  trees, galleries, and editor state are excluded.
- Python linting covers Pyflakes, import sorting, bugbear, pyupgrade, and Ruff
  correctness rules, with mypy checking the package.
- CI shards the comparison galleries into parallel corpus, examples, and Seaborn
  jobs, caches the pinned source checkouts, and renders sampled subsets on pull
  requests instead of the full galleries.

### Fixed

- `Axes.autoscale`/`autoscale_view` recompute the view from the data and the
  stored margins instead of being no-ops: `autoscale(False)` freezes the current
  view, `autoscale(True)` restores data-driven limits, and `tight=True` zeroes
  the margins. Shared axes and `axis=` validation follow Matplotlib.
- `Normalize` now applies Matplotlib's linear `(value - vmin) / (vmax - vmin)`
  mapping and its inverse, instead of returning the input unchanged.
- `Axes.specgram` treats `Fs=None` as the default 2 Hz sampling rate, as
  Matplotlib's pyplot wrapper does.
- `savefig`, `plot`, `hist`, `legend`, and `subplots` now match Matplotlib's
  signatures and validation, including `fname`, transparent defaults,
  metadata/pil_kwargs acceptance, length and location checks, error types, and
  keyword-only subplot arguments.
- Rust builds are checked against the declared 1.88 MSRV and a dependency
  policy for licences, duplicate versions, banned crates, and registries.

## [0.6.0] - 2026-11-13

### Added

- Matplotlib-style static plotting through a Rust extension, with PNG, SVG,
  PDF, WebP, and EPS output.
- Line, scatter, bar, histogram, box/violin, pie, stem, step, contour,
  quiver, image, mesh, hexbin, and fill helpers, including legends, labels,
  ticks, grids, colorbars, insets, and subplot layouts.
- Linear, logarithmic, symlog, logit, and asinh scales, colormaps, date and
  categorical axes, and polar and geographic projections.
- Stable-ABI wheels for CPython 3.9 and newer on Linux, macOS, and Windows,
  with NumPy as the only Python runtime dependency.
- A bundled example gallery, harvested Matplotlib and Seaborn comparisons,
  KARIOS report figures, and benchmark and visual-difference tooling.

[Unreleased]: https://github.com/kassoulet/matplotvite/compare/v0.7.0...HEAD
[0.7.0]: https://github.com/kassoulet/matplotvite/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/kassoulet/matplotvite/releases/tag/v0.6.0

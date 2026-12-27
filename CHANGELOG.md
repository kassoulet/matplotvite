# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
Before 1.0, a minor release may contain a breaking change; see
[CONTRIBUTING.md](CONTRIBUTING.md) for the compatibility policy.

## [Unreleased]

### Added

- Figure-level Seaborn wrappers: `relplot` draws scatter or line panels on a `FacetGrid`, `displot` draws histogram, KDE or ECDF panels, and `catplot` draws strip, swarm, bar, point or violin panels. All three accept `row`/`col`/`col_wrap` facets, `hue` grouping with dodging where the panel plot supports it, `palette`, and a figure-level legend. `pairplot` draws scatter or regression panels with histogram or KDE diagonals, hue groups and an optional `corner` layout. `lineplot` now also accepts `hue_order`.
- Histogram and ECDF statistics: `histplot` draws seaborn-style histograms with `stat="count"`/`"density"`/`"probability"`/`"percent"`/`"frequency"`, `bins`/`binwidth`/`binrange`/`cumulative` binning, `common_norm=`, and hue groups placed with `multiple="layer"`/`"stack"`/`"dodge"`/`"fill"`. Wide-form `data`, weighted samples, horizontal orientation, `shrink`, `alpha`, `palette`/`color`, `edgecolor` and legends are supported. `ecdfplot` draws empirical cumulative step curves with `stat="proportion"`/`"count"`/`"percent"`, `complementary=True`, `weights=`, hue groups and wide-form data.
- Point estimates with error bars: `barplot` draws bars of a category estimator (mean by default, or a name/callable) with `errorbar=`/`ci=` intervals (bootstrap CI, `sd` or `se`). `hue=` colours groups and dodges them side by side, `palette=`/`color=`/`saturation=` style the bars, `orient="h"` draws horizontal bars, and `width=`, `gap=`, `capsize=`, `errcolor=`, `err_kws=` and `alpha=` control the layout and error marks. `pointplot` draws the same estimates as connected markers with capped error bars, supporting `hue=` lines, `dodge=True`, `marker=`/`linestyle=`, `markersize=`/`linewidth=` and horizontal orientation.
- Seaborn-style categorical plots: `plt.violinplot(data=, x=, y=, hue=, ...)` now accepts long- and wide-form data and draws KDE violin bodies with `inner=` marks (`box`, `quart`, `point`, `stick` or `None`), `split=True` half-violins, hue dodging and legends, while classic Matplotlib dataset calls still return the body dictionary. New `stripplot` draws jittered categorical points (`jitter=`, `dodge=`, `hue=`, `palette=`, `seed=`), and `swarmplot` places points with a deterministic beeswarm layout; both handle vertical, horizontal and wide-form data.
- `lineplot(x, y, data=, hue=, style=, estimator=, errorbar=, ci=, n_boot=, seed=, sort=, ...)` draws a line through repeated-x estimates with a bootstrap confidence band. The default estimator is the mean and the default band is a 95% CI; `errorbar=("sd", 1)`/`("se", 1)`/`None` and `ci=` select other intervals, and `n_boot`/`seed` control resampling. `hue` splits the data into coloured, labelled groups, `style` cycles dash patterns and markers, `palette` names a colormap, and `sort=False` keeps first-appearance order.
- Default subplot layout now matches Matplotlib. `GridSpec` and `subplots` use Matplotlib's default margins (`left=0.125`, `right=0.9`, `bottom=0.11`, `top=0.88`) and spacing (`wspace=0.2`, `hspace=0.2`), and `ax.get_position()` returns the real subplot cell instead of the whole figure. Both backends place the plotting area on that exact figure-fraction box, so axes keep the same relative size and position when the figure size, dpi or aspect ratio changes. The Seaborn parity references use the same default layout, and the plotters backend keeps its measured pixel tolerances. `subplots_adjust` now starts from the current subplot parameters, and `GridSpec` spacing follows Matplotlib's formula for equal and unequal ratios. Scatter markers include the default one-point edge in their size, and long legend labels shrink to stay inside their box.
- The ruviz backend has release wheels in a separate `matplotvite-ruviz`
  distribution. They cover the same stable-ABI and free-threaded platforms as
  the default wheels, install the same `matplotvite` import name with
  `backend_name() == "ruviz"`, and need no Rust toolchain. CI tests installed
  ruviz wheels, and the release attaches the wheels to the GitHub release and
  publishes them to PyPI through a trusted publisher for `matplotvite-ruviz`.
- Free-threaded `cp314-cp314t` wheels are published next to the stable-ABI
  wheels, for Linux x86_64, macOS (arm64, x86_64) and Windows (x64). A
  free-threaded CPython 3.14 cannot load the `cp310-abi3` wheel, because the
  stable ABI does not cover free-threaded builds before 3.15, so those users had
  to build from source. Each wheel is installed and tested on a 3.14t
  interpreter, and the full test suite also runs on the free-threaded build.
- `Figure.legend()` draws a real figure-level legend. It lists every labelled
  artist of every axes in axes order, or the handles it is given, and places
  the box by `loc` or `bbox_to_anchor` in figure fractions. Each row's swatch
  comes from the artist that registered it, so a line, bar or scatter row
  looks the same as in an axes legend. `remove()` hides the legend, `labels=`
  renames its rows, and a figure with no labelled artists warns as Matplotlib
  does. The Matplotlib gallery snippets that call `fig.legend(...)` now draw
  their legend.
- `jointplot` and `JointGrid` draw a main axes with a top and a right
  marginal axes that share its limits, with the `scatter` and `hist` kinds and
  marginal histogram bars or KDE curves (`marginal_kind="kde"`, built from the
  existing `_kde` helper). The marginals take their tick positions from the
  joint, so their grid lines up with it. The empty cell above the right
  marginal is the room reserved for a figure-level legend, `ax_legend`.
  `hue=` splits the points by one more column: each group takes the next
  colour of the axes cycle and gets one legend entry in that room, or the
  colours of a `palette=` colormap spread evenly over the groups. `kind=` also
  takes `kde`, `reg` and `hex`: bivariate KDE contours, a scatter with an OLS
  line and confidence band, and hexagonal bins.
- `FacetGrid` and `PairGrid` draw small multiples in one figure. `FacetGrid`
  splits the rows of `data` into a grid of axes by a `row` and/or `col` column
  (with optional `col_wrap`), and `map`/`map_dataframe` call a plotting
  function once per facet with the facet's rows and its `ax=`. `PairGrid`
  builds a grid of pairwise axes over `vars`, `x_vars` and `y_vars`, and
  `map`, `map_diag`, `map_offdiag`, `map_lower` and `map_upper` draw the cells
  they name. Both take `hue=` to draw one labelled, coloured group per hue
  level, `set_titles`/`set`/`set_axis_labels` to label the grid, and
  `add_legend` for one deduplicated legend.
- `regplot(x, y, data=, ax=, ...)` draws a scatter with an ordinary
  least-squares fit line and a shaded mean confidence band (`ci=`, default 95,
  `ci=None` hides it). The line spans the current x limits unless
  `truncate=True`, `fit_reg=False` leaves out the fit, and `scatter=False`
  leaves out the points. Non-finite pairs are dropped first. The shared `ci`
  and fit helpers now live in `_plot_helpers` for both `regplot` and the
  `jointplot` regression kind.
- `kdeplot(x, y=None, data=, ax=, hue=, fill=, cumulative=, levels=, ...)`
  draws Gaussian kernel density curves on any axes: one density line per
  `x` (or filled curve with `fill=True`, cumulative distribution with
  `cumulative=True`), or bivariate density contours when `y` is given
  (`fill=True` fills them, `levels=` and `thresh=` set the contours). `hue=`
  splits the curves into coloured, labelled groups with one legend entry each,
  and `palette=` takes a named colormap or a list of colours. The bivariate
  KDE and palette helpers moved to `_plot_helpers` so `jointplot` and
  `kdeplot` share them.
- `heatmap(data, annot=, fmt=, mask=, center=, robust=, cmap=, cbar=, linewidths=, square=, ...)` draws a 2-D matrix as a cell grid. `annot=True` writes formatted values in each cell (or pass an array of texts), `mask` blanks cells, `linewidths`/`linecolor` draw cell borders, `center` expands the colour scale evenly around a diverging midpoint, `robust` clips the limits to the 2nd and 98th percentiles, `square` keeps cells square, and a colour bar is added unless `cbar=False`. DataFrames supply their column and index names as tick labels; `xticklabels`/`yticklabels` override or hide them.
- `Figure.subplots_adjust` and `plt.subplots_adjust` set the subplot grid
  margins and spacing and update `subplotpars`. Explicit `add_axes` boxes stay
  where they were placed, and twins move with their parent axes.
- `tests/test_matplotlib_conformance.py` checks every function and method
  matplotvite shares with Matplotlib against a committed snapshot of
  Matplotlib 3.11.2's signatures (`tests/matplotlib_signatures.json`, written
  by `tools/mpl_signatures.py`). A new difference fails the suite, and so does
  a known one, listed in `tests/matplotlib_conformance_baseline.json`, that
  has been fixed.
- `WeekdayLocator` and `MicrosecondLocator`; `subplots` and `subfigures` take
  `width_ratios` and `height_ratios`; `Figure` takes `layout`,
  `tight_layout`, `constrained_layout` and `linewidth`.

### Changed

- A clipped SVG group no longer paints through a rasterisation layer when
  its content already sits at least a pixel inside the clip. resvg renders
  every group with a `clip-path` into its own layer and applies the clip as a
  full-frame mask, which cost about 3 ms of every 640x480 save even when the
  clip removed nothing. The clip is dropped only for a plain rectangular
  clip path whose stroked content fits inside it; a group that reaches or
  crosses the clip keeps it. A 1,000-point line save drops from about 5.5 ms
  to about 2.7 ms, and a 2x2 subplot grid from about 8.0 ms to 6.6 ms. Plots
  whose content fills the plot area (images, filled contours, dense scatter
  markers) keep their clip and their time. Antialiased edges can round
  slightly differently without the layer: 9 of the 12 profiled PNG cases are
  byte-identical, the noisy line differs by at most 1 level on 1,488 pixels
  (RMS 0.05), hexbin by 3 levels on 9,111 pixels (RMS 0.16) and a subplot
  grid by 16 levels on 2 pixels.
- Dense scatter layers (65,536 points or more) paint their markers on
  several threads. Each thread fills its own transparent layer and the layers
  composite in chunk order, so the drawing order is the same as one pass. A
  one-million-point scatter save drops from about 200 ms to about 115 ms on
  eight cores, and 400,000 markers from about 134 ms to about 34 ms. Pixels
  that dozens of translucent markers cover can move by a few levels, because a
  layer stores premultiplied 8-bit colour (image RMS 0.36, maximum channel
  delta 6); sparser scatters render as before.
- **Breaking:** the default build now uses the `ruviz` backend. The wheels
  published as `matplotvite` use ruviz; `plotters` stays available as an
  optional Cargo feature (`--no-default-features --features plotters` for the
  native builder, `--no-default-features --features python,abi3,plotters` for
  the Python extension). When both features are enabled, ruviz takes
  precedence. The separate `matplotvite-ruviz` distribution keeps working.
- The minimum supported Rust version is 1.92, because the default ruviz
  backend requires it and `usvg` 0.51 requires 1.89. `usvg` 0.51 takes the
  font database as a resolver next to the options now, instead of a field
  inside them.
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
- The first save in a new process registers only the embedded font faces the
  figure names (DejaVu Sans by default, Geist Serif or Geist Mono when
  requested). Each ruviz registration rebuilds its font database with a system
  font scan, so a default figure was scanning four times; the first save drops
  from about 120 ms to 64 ms and the draw stage from 97 ms to 54 ms. Rendered
  output does not change.
- Dense scatter plots with a numeric `c=` array resolve their colormap table and
  alpha once per series instead of looking up the colormap registry and mixing
  alpha for every point. A fresh 1M-point scatter with `c=` values drops its
  draw stage from about 353 ms to about 240 ms, matching the constant-colour
  scatter path; rendered output does not change.

### Security

- Updated `serde_json` to 1.0.157, which fixes RUSTSEC-2026-0649 and
  RUSTSEC-2026-0650 (skipped validation of `RawValue` maps, and a stack
  overflow when parsing untrusted input).
- Updated `pin-project-lite` to 0.2.19, the first release that fixes the
  unsound drop guarantee and is not yanked.
- The docs extra now pins `sphinx==9.2.0` on Python 3.13 and later, so
  `uv.lock` resolves `docutils` 0.23.2 and no longer carries
  CVE-2026-144963.

### Fixed

- A colorbar for a contour set now takes its open ends from the set. `contourf(..., extend="both")` followed by a colorbar drew a bar with plain ends, because the contour set did not keep `extend` and the colorbar did not read it. The set now stores `extend`, and the colorbar uses it when the caller gives none, so the bar gets the `extend=` triangles with the set's `extendfrac`. Corpus: 6 cases get closer and none gets worse; the total mismatch sum drops 1.6 points. `test_colorbar/test_colorbar_contourf_extend_patches` 68.2% → 67.3%, `test_colorbar/test_proportional_colorbars` 39.6% → 39.4%, `test_axes/test_contour_colorbar` 52.1% → 51.9%. No status changed: **495 rendered, 5 blank, 0 failed, 26 unsupported**.
- A panel narrower than about an inch now draws its image on its own axes box. ruviz drops the margins and uses its own when the plot area would be 50 pixels or less, so a very narrow panel drew its image, contours and colorbar far outside its box. The panel now renders bigger than that floor and scales back, and every overlay that reads the panel size (the colorbar, the legend box, the image sampling) works in the render size, the same space as the panel body. Corpus: the mismatch sum drops 10.5 points. `test_figure/test_subfigure` 68.9% → 57.6%, `test_colorbar/test_colorbar_extension_shape` 9.4% → 9.2%, `test_axes/test_set_get_ticklabels` 8.2% → 8.1%. Four cases get slightly worse (worst +0.56 pp, `test_figure/test_subfigure_ss`). No status changed: **495 rendered, 5 blank, 0 failed, 26 unsupported**. `test_a_narrow_panel_keeps_its_image_inside_its_box` checks the image box.
- `contourf(..., hatches=[...])` now draws hatch lines. The `hatches` keyword was accepted and dropped, so a hatched contour drew its bands in flat colour. Each band now takes the hatch pattern the list gives it, the renderer clips a family of parallel lines to the band, and it strokes them in black over the fill; the same code covers the raster and the vector path. `hatches` also reaches the panel payload, and `contour` accepts the keyword. An explicit colour list also colours the hatch, as Matplotlib draws it in the band's edge colour. Corpus: `test_axes/test_contour_hatching` 59.53% → 59.52%, `test_colorbar/test_colorbar_contourf_extend_patches` 68.17% → 68.25% and `test_contour/test_hatch_colors` unchanged; the sum drops about 0.07 points, inside the run-to-run noise. The diagonal density and the pattern phase still differ from Matplotlib. No status changed: **495 rendered, 5 blank, 0 failed, 26 unsupported**. `test_contourf_hatches_draw_inside_the_bands` checks that the hatch lines appear.
- `Figure.colorbar(..., location=...)` now sets the side of the axes the bar goes on, and a bar under a subfigure group spans that group. `location=` was ignored, so `location="bottom"` still drew a vertical strip beside one axes. The side now picks the orientation. A subfigure figure gives the bar a band under the axes it spans, as Matplotlib does; a plain figure grid keeps the vertical strip beside the axes, because that pass has no band to give. Corpus: `test_figure/test_subfigure` 68.9% → 66.8%, and no case gets worse. No status changed: **495 rendered, 5 blank, 0 failed, 26 unsupported**. `test_subfigure_colorbar_location_takes_a_band_below_its_group` checks the band.
- Colorbar extension triangles now sit inside the colorbar box. The bar took the whole strip and the `extend=` triangles or rectangles drew beyond it, so they were clipped or covered the next panel. The bar now shrinks inside its strip by `extendfrac` of the interior per open end, and the triangles fill the freed band, as Matplotlib's `_ColorbarAxesLocator` does. A colorbar built on a caller-supplied axes also shrinks that axes to the bar, so the box draws the bar and not the empty 0-1 data ticks, which Matplotlib hides for a colorbar axes. Corpus: 7 cases get closer and one gets slightly worse (+0.1 pp, rounding); the total mismatch sum drops 14.2 points. `test_colors/test_boundarynorm_and_colorbarbase` 41.1% → 33.9%, `test_colorbar/test_colorbar_closed_patch` 41.4% → 38.1% and `test_colorbar/test_colorbar_extension_shape` 12.0% → 9.4%. No status changed: **495 rendered, 5 blank, 0 failed, 26 unsupported**.
- A colorbar built on a caller-supplied axes now fills that axes. `Colorbar(ax, cmap=..., norm=...)` left the strip to the renderer, which cut a band beside the plot area of the `ax` box, so the bar was clipped or missing. The colorbar entry now carries the `ax` box as its strip, so the bar covers the whole box, as Matplotlib draws a colorbar axes. Corpus: 4 cases get closer and none gets worse; the total mismatch sum drops 51.9 points. `test_colorbar/test_colorbar_extension_shape` 29.2% → 12.0%, `test_colorbar/test_colorbar_extension_length` 38.2% → 23.8%, `test_colors/test_boundarynorm_and_colorbarbase` 54.4% → 41.1% and `test_colorbar/test_colorbar_extend_drawedges` 73.6% → 66.6%. No status changed: **495 rendered, 5 blank, 0 failed, 26 unsupported**. A new test (`test_standalone_colorbar_fills_the_axes_it_is_built_on`) checks the strip rectangle against the axes box.
- A shrunk image now draws as an average of the pixels it covers, and a constrained grid fits each aspect-locked cell. `interpolation="auto"`/`"antialiased"` chose nearest sampling for a shrinking image, so a fine pattern came out as aliased stripes instead of the filtered blur Matplotlib draws. The renderer now averages the source pixels that fall in each display pixel before it draws the image. Also, the constrained pass gave up when two cells had different aspect ratios, so the whole grid kept the plain subplot box; each cell now keeps its solved box and the axes shrinks inside its own cell, as Matplotlib's `adjustable="box"` does. Corpus: 3 cases get closer and none gets worse; the total mismatch sum drops 19.5 points. `test_image/test_rgba_antialias` 76.8% → 63.3%, `test_constrainedlayout/test_constrained_layout9` 50.8% → 46.6% and `test_image/test_downsampling` 51.7% → 49.9%. No status changed: **495 rendered, 5 blank, 0 failed, 26 unsupported**. New tests: `test_antialiased_image_averages_shrunk_pixels` checks a one-pixel stripe pattern against nearest, and `test_constrained_layout_fits_each_aspect_locked_cell` checks two cells with different ratios.
- Constrained layout now solves each subfigure's own grid inside its subfigure. A figure with subfigures kept the plain grid for the axes inside them, so every subfigure grid filled the whole figure: the tick labels ran off the figure edge and the panels of one subfigure covered the next one. The layout now groups the axes by the grid they share and packs each group inside that grid's rectangle, with room for the subfigure title. A colorbar that belongs to one axes of a group takes a band beside the whole group, from the first row to the last. Corpus: `test_figure/test_subfigure` 78.5% → 68.9%; the total mismatch sum drops 9.3 points. One case gets slightly worse (+0.5 pp, `test_figure/test_subfigure_double`). No status changed: **495 rendered, 5 blank, 0 failed, 26 unsupported**. A new test (`test_constrained_layout_packs_each_subfigure_grid`) checks that every axes and its colorbar stay inside their subfigure. What remains in those cases is that a narrow panel (under about 1.2 in) draws its image wider than the panel.
- Colormaps built in Python now reach the renderer, and a short colour table paints flat bands. Images, contours and colorbars resolved the colormap by name against the built-in registry only, so a `ListedColormap`, a `cmap.resampled(n)` table or any `colormaps.register` entry drew as viridis. A registered table now joins the same registry the renderer reads, so every backend samples it by name. A colormap whose table differs from the built-in one gets its own registry entry, and a table with fewer than 64 steps is sampled as discrete steps instead of a blend, as Matplotlib draws a listed colormap. Corpus: 6 cases get closer and 1 gets slightly worse (+0.09 pp); the total mismatch sum drops 26.8 points. `test_colorbar/test_colorbar_closed_patch` 57.4% → 41.4%, `test_colors/test_cmap_and_norm_from_levels_and_colors` 51.6% → 43.9% and `test_colorbar/test_colorbar_single_scatter` 4.8% → 3.5%. No status changed: **495 rendered, 5 blank, 0 failed, 26 unsupported**. A new test (`test_short_colormap_tables_paint_flat_bands`) renders a two-colour table and a five-step table and checks the pixel colours at both ends.
- A colorbar on a caller-supplied axes fills that axes. `fig.colorbar(mappable, cax=ax)` left the strip to the renderer, which cut a band beside the plot area of the `cax` box, so the bar was smaller than the box and sat away from it. The bar now covers the whole `cax` box, as Matplotlib draws the colorbar axes. Corpus: `test_colorbar/test_colorbar_closed_patch` 64.4% → 57.4%, the only case that moved; the total mismatch sum drops 7.0 points. No status changed: **495 rendered, 5 blank, 0 failed, 26 unsupported**. A new test (`test_colorbar_on_a_given_axes_fills_it`) checks the strip rectangle against the `cax` box.
- `pcolormesh` keeps the axes aspect. `imshow` locks the box to `equal`, and the mesh went through the same path, so a mesh in a rectangular cell came out square and Matplotlib's rectangular one did not. A mesh now leaves the aspect as it found it (`auto` unless the caller set one), and the `pcolormesh` argument `aspect=` still wins. Corpus: 16 cases get closer and 14 get worse; the total mismatch sum drops 38.2 points. `test_axes/test_pcolormesh_datetime_axis` 39.4% → 11.2%, `test_axes/test_pcolor_datetime_axis` 39.5% → 12.8%, `test_colorbar/test_colorbar_change_lim_scale` 87.9% → 72.1% and `test_colorbar/test_boundaries` 46.7% → 31.3%. The worst move is `test_axes/test_pcolormesh_small` (24.1% → 50.6%): that case draws masked cells, which still fill where Matplotlib leaves them empty. No status changed: **495 rendered, 5 blank, 0 failed, 26 unsupported**.
- A constrained layout now packs the cells of a figure that has a colorbar. The pass returned as soon as any cell carried one, so the whole grid fell back to the plain subplot box: in `test_colorbar/test_colorbar_change_lim_scale` the two panels kept their default boxes and the space between them went to the margins. A cell with one vertical colorbar now keeps its strip inside the cell — the plot area takes 80% of the cell width and the strip takes the rest at the far edge, as Matplotlib's `make_axes` does — and the strip rectangle is recomputed from the final cell. A figure with a subfigure grid, a horizontal colorbar, a twin or a spanning cell keeps the plain grid. Corpus (on top of the aspect fix above): 10 cases get closer and 1 gets worse; the total mismatch sum drops 138.8 points, and 176.9 points against the previous release. `test_colorbar/test_colorbar_change_lim_scale` 72.1% → 27.3%, `test_constrainedlayout/test_colorbar_location` 78.9% → 49.0%, `test_constrainedlayout/test_constrained_layout5` 66.0% → 49.4% and `test_constrainedlayout/test_constrained_layout14` 56.3% → 41.1%. No status changed: **495 rendered, 5 blank, 0 failed, 26 unsupported**. A new test (`test_constrained_layout_places_a_colorbar_in_its_cell`) checks the packed cells and the strip box.
- A save below 72 dpi now keeps the figure layout. The ruviz backend floors its own dpi at 72, so `savefig(dpi=40)` drew a canvas about 1.8 times wider than the panel it was asked for, and the panel overflowed its slot: on a 320x240 canvas the axes frame started at x=72 and ran past the right edge, where Matplotlib puts it at 40..288. The panel is now requested at the same size in inches at the 72 dpi floor, so the canvas is exactly the panel pixel box. Corpus: 30 cases get closer and 4 get slightly worse (worst +0.01 pp); the total mismatch sum drops 128.0 points. `test_axes/test_fill_units` 49.3% → 30.1%, `test_colorbar/test_gridspec_make_colorbar` 54.6% → 37.6%, `test_axes/test_bxp_patchartist` 26.7% → 13.2% and `test_colorbar/test_colorbar_extend_alpha` 18.6% → 10.6%. No status changed: **495 rendered, 5 blank, 0 failed, 26 unsupported**.
- A layout no longer keeps the tick-label band when no tick text is drawn. The constrained pass always reserved room for tick labels, so a figure that hid them (`NullFormatter`, `set_xticks([])` or empty label strings) still gave that band away and shrank every cell. `Axes._tick_labels_hidden` now reports when neither axis draws tick text, and the pass drops the tick term. Corpus: 8 cases get closer and 2 get worse (worst +0.06 pp); the total mismatch sum drops 7.7 points. `test_image/test_downsampling` 57.4% → 51.7% and `test_contour/test_contourf_log_extension` 22.4% → 20.6%. No status changed: **495 rendered, 5 blank, 0 failed, 26 unsupported**.
- A colorbar now takes its own rectangle, as Matplotlib's `make_axes` does. `Figure.colorbar` used to leave the axes box alone and let the renderer cut a fixed 125-pixel band beside it, so the plot area and the strip had the wrong size and position at any figure size. The colorbar now takes 15% of the parent's width (a 5% gap is left between them), the parent shrinks by the same 20%, the strip's width is capped by the box aspect (20), and the renderer draws the strip in that rectangle instead of its own band. `shrink=`, `fraction=`, `pad=` and `aspect=` follow the same rule. Corpus: 28 cases get closer and 18 get worse; the total mismatch sum drops 131.7 points. `test_contour/test_contourf_log_extension` 45.7% → 20.6%, `test_image/test_mask_image_over_under` 37.8% → 13.4%, `test_contour/test_given_colors_levels_and_extends` 41.6% → 19.1% and `test_axes/test_hexbin_log` 53.5% → 45.0%. The worst moves are constrained-layout cases whose whole grid still comes from the plain subplot box (`test_constrainedlayout/test_constrained_layout14` 47.0% → 54.8%). No status changed: **495 rendered, 5 blank, 0 failed, 26 unsupported**.
- Images now use the colormap's `under`, `over` and `bad` colours. The renderer samples a colormap table by name, so a value below `vmin`, a value above `vmax` and a masked or NaN cell all drew with the table's end colours. `imshow` now builds the pixels itself when those colours matter: `with_extremes(under=/over=/bad=)` and `set_under`/`set_over`/`set_bad` take effect, an out-of-range value gets the `under` or `over` colour, and a masked or NaN cell gets the `bad` colour, which is transparent by default. A masked array now also keeps its mask instead of drawing its hidden data, and a norm no longer replaces a missing cell with a bin. Corpus: 5 cases get closer and 1 gets slightly worse (+0.08 pp); the total mismatch sum drops 33.1 points. `test_image/test_mask_image` 33.2% → 1.5%, `test_image/test_mask_image_over_under` 38.9% → 37.8% and `test_image/test_rgba_antialias` 77.0% → 76.8%. No status changed: **495 rendered, 5 blank, 0 failed, 26 unsupported**.
- `BoundaryNorm` now spreads its bins over 0-1 like Matplotlib. The norm answered with plain bin indices, so the renderer's linear mapping put every bin on the top colour and a `BoundaryNorm` image drew as one flat tone. The first bin now maps to 0 and the last to 1, and a value outside the boundaries stays below 0 or above 1 so it reaches the `under`/`over` colour.
- `contour` and `contourf` now choose Matplotlib's default levels. A call without `levels` used seven evenly spaced values, so the bands had the wrong edges and the wrong count. The default levels now follow Matplotlib's `MaxNLocator(8)` nice steps and keep at most one step below and one above the data range. Corpus: 12 cases get closer and 3 get slightly worse (worst +0.42 pp); the total mismatch sum drops 118.1 points. `test_axes/test_sticky_tolerance_contourf` 37.2% → 4.3%, `test_contour/test_all_algorithms` 49.5% → 24.9%, `test_contour/test_corner_mask` 52.4% → 34.1% and `test_contour/test_contour_datetime_axis` 27.4% → 17.0%. No status changed: **495 rendered, 5 blank, 0 failed, 26 unsupported**.
- `contour` and `contourf` now keep a masked array's mask. `np.asarray` dropped it, so the masked cells were filled with their hidden data and drew as if they were valid. The masked cells now stay blank, as Matplotlib leaves them. Corpus: `test_contour/test_contour_line_start_on_corner_edge` 60.1% → 33.2%, `test_contour/test_corner_mask` 61.8% → 52.4% and `test_contour/test_all_algorithms` 52.1% → 49.5%; no case got worse and no status changed: **495 rendered, 5 blank, 0 failed, 26 unsupported**.
- `ax.patch.set_color(...)` now colours the axes. `ax.patch` was a detached rectangle, so a figure that painted its background through it (`ax.patch.set_color('0.5')`, as several Matplotlib examples do) stayed white. The patch is now the axes background itself: `set_color` and `set_facecolor` set the axes facecolor, and `get_facecolor()` reads it back.
- `PatchCollection` now draws its patches at their offsets. The collection returned no offsets and built no outline for a circle or a polygon, so `add_collection` drew nothing, and `match_original=True` lost the patches' own colours. Each patch outline is now repeated at every offset, a circle becomes its closed outline, `get_offsets()` returns the offsets that `set_offsets()` stored, and `match_original=True` takes the edge or face colour of the patches.
- `BboxImage` now draws. `ax.add_artist(BboxImage(...))` used to draw nothing, so a figure that placed an image on a transformed box came out with only its frame. The artist now maps its box to data coordinates, keeps the row order that its `origin` and the box direction give, and draws through the image path like `imshow`. It leaves the axes aspect alone, as Matplotlib's `BboxImage` does. Corpus: `test_image/test_bbox_image_inverted` drops from 60.6% to 43.4% mismatched pixels; the rest is the axes box, which sits a few pixels in from Matplotlib's.
- Constrained layout now places the subplot cells. `plt.figure(layout=...)`, `constrained_layout=True` and `rcParams["figure.constrained_layout.use"]` used to be accepted and ignored, so a constrained figure kept the default grid. The figure now keeps the layout engine, `get_constrained_layout()` reports it, `set_constrained_layout()` turns it on or off, and a save shrinks every cell by the space its tick labels, axis labels and title need. Columns and rows pack the remaining figure space, aspect-locked grids keep their box ratio and centre the grid, and `add_axes`/`inset_axes` keep their own box. Colorbars, twins, spanning gridspec cells and legends anchored outside the axes still use the old grid. The boxes match Matplotlib 3.11 within 0.02 figure fractions on the checked cases; for example the 2x2 case with 24-point labels goes from `(0.125, 0.53, 0.3523, 0.35)` to `(0.1146, 0.6354, 0.3698, 0.2861)` against Matplotlib's `(0.1168, 0.6389, 0.3765, 0.2823)`. Corpus: 7 cases move by at least 0.05 pp with mean −1.08 pp; `test_image/test_downsampling` drops 64.6% → 57.4%, `test_figure/test_align_titles` 8.56% → 8.29%, `test_constrainedlayout/test_constrained_layout2` 18.87% → 18.16% and `test_constrainedlayout/test_constrained_layout1` 6.89% → 6.64%, while three cases get slightly worse (+0.16, +0.35 and +0.39 pp). No case changed status: **495 rendered, 5 blank, 0 failed, 26 unsupported**.
- `Axes.specgram` now computes the spectrum as Matplotlib's `mlab.specgram` does. The Hann window is normalised, a one-sided spectrum doubles every row except the DC and Nyquist terms, `scale_by_freq` divides by `Fs` and the window power, `pad_to` sets the FFT length, `sides="twosided"` keeps the whole spectrum around zero frequency, and the `psd`, `magnitude`, `angle` and `phase` modes follow the same rules with their `linear`/`dB` scales and the `detrend` options. The time bins start at half a window (`NFFT / 2 / Fs`), `xextent` defaults to the bin edges, and the returned spectrum, frequency and time arrays equal Matplotlib's to floating-point precision. A lone `Fs=None` still means 2 Hz, `noverlap` must be smaller than `NFFT`, and `origin=` is rejected, as in Matplotlib. Corpus: `test_axes/test_specgram` 54.4% → 52.3% and `test_axes/test_specgram_magnitude` 54.5% → 53.0%; the harvester saves the case's last figure against its first baseline, so those two numbers compare different figures. No other case moved and no status changed: **495 rendered, 5 blank, 0 failed, 26 unsupported**.
- The subplot grid now reads `rcParams["figure.subplot.*"]`. A new figure takes its margins and spacing from `figure.subplot.left`/`right`/`bottom`/`top`/`wspace`/`hspace` instead of hardcoded values, so `plt.style.use("classic")` moves the plot area to Matplotlib's pre-2.0 box (`top=0.9`, `bottom=0.1`) and `fivethirtyeight` narrows the left margin (`left=0.08`, `right=0.95`, `bottom=0.07`). A `GridSpec` made without a figure reads the same keys. Corpus: 90 of the 495 rendered cases get closer and 7 get worse (worst +1.5 pp), mean −1.74 pp over the cases that moved by at least 0.05 pp; `test_axes/test_hexbin_empty` drops 3.7% → 1.5%, `test_image/test_image_composite_alpha` 24.6% → 1.2% and `test_backend_svg/test_noscale` 8.1% → 1.2%. No case changed status: **495 rendered, 5 blank, 0 failed, 26 unsupported**.
- `hexbin` with empty data now draws what Matplotlib draws. It used to return
  an empty collection and leave the axes at their previous view. Matplotlib
  bins empty data over the unit square, so every lattice cell has count 0 and
  the whole plot area fills with the lowest colour of the colormap, and the
  axes limits become that square. `hexbin` now does the same. When `C` is
  given, `mincnt` defaults to 1 as in Matplotlib, so no cell draws and the
  view still covers the square. The Matplotlib corpus case
  `test_hexbin_empty` drops from 62.7% to 3.7% mismatched pixels.
- `plt.style.use("classic")` now carries Matplotlib's pre-2.0 defaults for the
  settings the renderer reads. The preset only listed colours and the property
  cycle, so a classic figure still drew with the modern values: a viridis
  colormap, 10 pt text, 1.5 pt lines, a light grey dotted grid and a 5% data
  margin. It now sets `image.cmap="jet"`, `font.size=12`, the named size
  entries (`axes.titlesize="large"`, `legend.fontsize="large"`, and the rest),
  `lines.linewidth=1.0`, `figure.figsize=(8, 6)`, `figure.dpi=80`,
  `axes.xmargin`/`axes.ymargin=0` and the classic black dotted grid. The grid
  style defaults now come from `rcParams["grid.color"]`,
  `rcParams["grid.linewidth"]` and `rcParams["grid.linestyle"]` instead of
  hardcoded values, and `plot` reads the real `lines.markeredgewidth` key.
  The Matplotlib corpus case `test_hexbin_extent` drops from 62.7% to 4.8%
  mismatched pixels.
- Small images no longer show a pale seam between cells. The ruviz backend
  draws a small `imshow`, `pcolormesh` or `heatmap` as one SVG rectangle per
  pixel. Those rectangles were anti-aliased, so two cells that share an edge
  each covered half of the boundary pixel and the background blended through,
  which left a thin light line across the image in every output format. The
  image cells now turn off anti-aliasing (`shape-rendering="crispEdges"`), so
  the shared edge falls on whole pixels. Matplotlib corpus case
  `test_axes/test_imshow` drops from 17.7% to 1.3% mismatched pixels.
- A norm can be subclassed in Python. `mcolors.Norm` and `mcolors.Normalize`
  pointed at the Rust `Normalize` class, which could not be a base type, so
  `class MyNorm(mcolors.Norm)` raised `TypeError: type
  'matplotvite._core.Normalize' is not an acceptable base type`. The class now
  accepts subclasses, and a subclass that replaces `vmin`, `vmax`, `clip`,
  `__call__` and `inverse` is used as written. `pcolor`/`pcolormesh` and
  `contour`/`contourf` now take `colorizer=` and `norm=`: a band takes the
  colour of the middle of its two levels in norm space and a line the colour of
  its own level, as Matplotlib does, while the levels keep their data values.
  Matplotlib corpus case `test_colors/test_norm_abc` renders instead of
  failing, and `test_axes/test_use_colorizer_keyword` drops from 40.6% to 27.2%
  mismatched pixels.
- A large title in a small panel no longer stops the save. The ruviz renderer
  refused a title taller than the space above the frame with `RuntimeError:
  Cannot fit plot title`. The panel is now drawn again without the native title
  and the title goes into the SVG above the frame, so it can extend over the
  panel above, as in Matplotlib.
- `stairs` draws a real `StepPatch`. Patch properties such as `hatch=` are
  accepted instead of raising `TypeError: plot() got an unexpected keyword
  argument 'hatch'`. A NaN value or baseline now breaks the staircase into
  several closed runs instead of filling across the gap, the outline starts and
  ends on the baseline, and the baseline is pinned to the axis edge so
  autoscaling adds no margin below it. An array baseline keeps its own shape.
  A filled `stairs` without `color=` takes the next patch colour, so it always
  has a face to draw.
- Log axes handle nonpositive data. `set_xscale("log", nonpositive=...)`, `set_yscale(...)`, `semilogx`, `semilogy` and `loglog` accept `nonpositive="clip"` (the default) and `"mask"`. With `"clip"` the line keeps the point and dives to the frame; with `"mask"` the line breaks at the nonpositive sample and the other points still draw. The axis lower limit now climbs to the smallest positive sample, as Matplotlib does, instead of stretching to the full data range when the data crosses zero.
- Line-style tuples keep their dash offset. `linestyle=(20, (10, 10))` used to
  raise `NotImplementedError: nonzero dash offsets are not supported`; the
  offset now reaches the renderer and the plotters backend starts the pattern
  that far into the line. Dash lengths are now converted from points to pixels
  with the save dpi, and `rcParams["lines.scale_dashes"]` (added to the
  defaults and `False` for the `classic` style) decides whether the line width
  multiplies the pattern. The ruviz backend keeps the lengths but has no dash
  offset, so its dashes all start at the beginning of the path.
- `Axes.quiverkey` accepts `coordinates='figure'`. The key used to raise
  `ValueError: unsupported quiverkey coordinates: 'figure'`. The anchor is now
  read as a figure fraction and converted through the axes box. Matplotlib
  corpus case `test_quiver/test_quiver_with_key` renders.
- Contours skip any grid cell with a NaN or non-finite corner instead of
  drawing it. A masked triangular grid, `tricontour`, `tricontourf` and a NaN
  value in a `contour` grid used to reach the renderer as a NaN segment
  endpoint, and the save failed with `NaN value found in data`. The Matplotlib
  corpus cases `test_axes/test_use_colorizer_keyword`,
  `test_triangulation/test_tri_smooth_contouring` and
  `test_triangulation/test_tri_smooth_gradient` now render.
- `eventplot(..., data=...)` reads a string argument as a column of `data` only
  when the key exists. The default `linestyles='solid'` and any other plain
  style name are kept as values, so the Matplotlib corpus case
  `test_axes/test_eventplot` no longer raises `KeyError: 'solid'`.
- A colormap now accepts an integer array as look-up-table indices, as
  Matplotlib does. `viridis(np.arange(16))` and the `from_levels_and_colors`
  colour tables in the Matplotlib corpus used to raise `TypeError: type
  mismatch: from=int64, to=float64`; out-of-range indices clip to the first or
  last table entry, booleans use entries 0 and 1, and `bytes=True` keeps
  working. Float input still maps 0-1 as before. The corpus cases
  `test_axes/test_pcolormesh_alpha` and
  `test_colorbar/test_colorbar_extend_drawedges` now render instead of failing.
- Custom dash patterns now render. `linestyle=(offset, (on, off, ...))` is accepted by `plot`, `hlines`/`vlines`, reference lines, `Line2D.set_linestyle`/`set_dashes` and `grid(...)`; the pattern is scaled by line width like Matplotlib and drawn by both backends, including legend swatches. Nonzero offsets raise `NotImplementedError`.
- Scalar `scatter(s=...)` keeps one marker size instead of expanding it to one value per point, so `get_sizes()` returns a one-element array like Matplotlib and a 1M-point scatter no longer creates, hashes or copies an 8 MB size array (panel payload build about 35.6 → 20.6 ms, plot setup 4.8 → 0.4 ms).
- `imshow` interpolation now follows Matplotlib: `rcParams["image.interpolation"]` defaults to `auto`, the `classic` style uses `bilinear`, and `matshow`, `pcolormesh`, `hist2d` and `heatmap` stay `nearest`. The ruviz backend resolves `auto`/`antialiased` to nearest for images upsampled more than 3x and filters other images through the raster path, so small interpolated images are no longer flat cells.
- Corpus renders match their baselines more closely. Small `imshow`/`pcolormesh` panels now use the full Matplotlib colormap table, including `_r` reversals, instead of ruviz's small built-in list (`test_twoslope_colorbar` drops from 51.8% to 12.6% mismatched pixels, `test_log_scale_image` from 62.2% to 36.6%). `NullFormatter` now hides tick labels even when ticks are placed automatically, and major formatters run after automatic tick placement. The Matplotlib corpus harvester applies `@image_comparison(remove_text=True)` by hiding titles and tick labels (including colour-bar tick labels) before saving.
- The stateful `plt` facade keeps its current figure per thread. Before, the
  current figure was one value for the process, and `plt.plot()` read it after
  the registry lock was released, so two threads that each created a figure
  could draw on the same one: a 4-thread run put 5 of 200 plots on the wrong
  figure. `figure()`, `subplots()` and `sca()` now set only the calling thread's
  current figure, while figure numbers and the registry stay process-wide. A
  thread keeps the figure itself, not its number, so a number reused after
  `close("all")` cannot pull a thread onto another thread's figure, and an
  already closed figure is not closed twice. `close()` leaves the thread with
  no current figure, so its next `plt` call starts a new one instead of
  adopting a figure another thread owns.
- `fill_between` and `fill_betweenx` return a handle where Matplotlib returns
  a `PolyCollection`: `get_paths` gives one outline per run, and `get_label`,
  `get_facecolor`, `get_alpha`, `set_facecolor`, `set_color` and `set_alpha`
  read and change the drawn bands. Before, both returned `None`.
- A scatter handle reports its marker colours through `get_facecolor` (RGBA
  rows, as `PathCollection` does) and takes `set_color`, so
  `stem(...).markerline.set_color(...)` works.
- A polar bar reports its `Rectangle` box: `get_x` and `get_width` give the
  angle, `get_y` and `get_height` the radius, with the sign Matplotlib keeps.
  The wedge still draws as its curved polygon.
- `Axes.get_legend_handles_labels()` lists every labelled artist, not only
  lines: fills, scatter collections, patches, collections added to the axes
  and, last, the bar containers, in creation order as Matplotlib lists them.
  Empty labels and labels starting with an underscore are left out, so the
  returned pair is a valid `legend(handles=, labels=)` input.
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
- `legend(handles=...)` lists the handles it is given, in that order, and takes
  the labels to show from `labels=` or from the handles themselves. Before, the
  handles were read and ignored, so the legend kept every artist in creation
  order. `legend(False)` raises `TypeError` as Matplotlib does, because a bool
  is not a list of handles; a failed call keeps the legend that was there. To
  hide a legend, call `ax.get_legend().remove()`, as in Matplotlib.
- `legend(handles=..., labels=...)` lists one row per pair, as Matplotlib does:
  labels past the handles are ignored and handles past the labels get no row.
  Before, a missing label fell back to the artist's own label. Mismatched
  counts also warn, with Matplotlib's message.
- A gridline handle from `ax.get_xgridlines()`/`get_ygridlines()` stops
  reaching the axes after `ax.clear()`, as in Matplotlib, which rebuilds those
  artists. Before, the old handle still wrote to the axes, so a colour set on
  it carried over to the next plot instead of the default grid.
- `bar_label()` marks the wedges of a polar `bar()` call. Before, a polar
  container holds `Polygon` artists, which have no bar internals, so the call
  raised `AttributeError`. A container of other artists now raises a
  `TypeError` that names what the call needs.
- `legend(handles=...)` gives one row per handle, so a handle named twice
  lists that artist twice. Before, the rows were matched to the artists by
  their label text, so the second row found no artist and the legend kept a
  single row.
- `bar(style=)` draws the faint groups first, so an opaque group is never
  covered. The bars keep their positions, so a translucent group drawn later
  hid the opaque one and tinted the overlap.
- The handles a `bar(style=)` call returns follow their group when that draw
  order changes. Before, they pointed at the old positions, so `bar_label`, the
  setters and `legend(handles=...)` acted on another group's bar.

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

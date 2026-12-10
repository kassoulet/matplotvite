# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
Before 1.0, a minor release may contain a breaking change; see
[CONTRIBUTING.md](CONTRIBUTING.md) for the compatibility policy.

## [Unreleased]

### Added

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

### Changed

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

"""Matplotvite must accept the calls Matplotlib accepts, and answer them alike.

The signature checks compare every function and method matplotvite shares with
Matplotlib against a committed snapshot of the pinned Matplotlib release
(`tests/matplotlib_signatures.json`), so they run without Matplotlib. Known,
unfixed differences live in `tests/matplotlib_conformance_baseline.json`: a new
difference fails, and so does a listed one that no longer occurs, so the list
only shrinks. Refresh both with `tools/mpl_signatures.py`.

The behaviour checks pin results to the values Matplotlib returns for the same
call. Each one guards a difference that was found and fixed; when Matplotlib is
installed, the same calls are also compared live.
"""
import datetime as dt
import io
import os
import re
import sys

import matplotvite as plt
import numpy as np
import pytest

from tools import mpl_signatures

# -- signatures -----------------------------------------------------------------


def test_snapshot_covers_the_shared_api():
    snapshot = mpl_signatures.load(mpl_signatures.SNAPSHOT)
    assert snapshot["matplotlib"].count(".") == 2
    for key in ("plt.plot", "plt.subplots", "Axes.plot", "Axes.set_title",
                "Figure.savefig", "Line2D.set_linewidth", "Rectangle.__init__"):
        assert key in snapshot["signatures"], key


def test_signatures_match_matplotlib_or_are_known_differences():
    snapshot = mpl_signatures.load(mpl_signatures.SNAPSHOT)
    found = set(mpl_signatures.differences(snapshot))
    known = set(mpl_signatures.load(mpl_signatures.BASELINE))
    new = sorted(found - known)
    fixed = sorted(known - found)
    assert not new, (
        "these calls no longer match Matplotlib's signatures; fix them (or, if the "
        "difference is deliberate, run `python tools/mpl_signatures.py --baseline`):\n  "
        + "\n  ".join(new))
    assert not fixed, (
        "these known differences are fixed; drop them from the baseline with "
        "`python tools/mpl_signatures.py --baseline`:\n  " + "\n  ".join(fixed))


def test_snapshot_is_current_for_the_installed_matplotlib():
    matplotlib = pytest.importorskip("matplotlib")
    committed = mpl_signatures.load(mpl_signatures.SNAPSHOT)
    here = f"Matplotlib {matplotlib.__version__} on Python {sys.version_info.major}.{sys.version_info.minor}"
    pinned = f"Matplotlib {committed['matplotlib']} on Python {committed.get('python')}"
    if here != pinned:
        message = f"the snapshot is for {pinned}, this run has {here}"
        # CI installs the pinned pair, so a mismatch there must fail, not skip:
        # a skip would let a wrong pin stay green.
        if os.environ.get("MPLVITE_CONFORMANCE_STRICT"):
            pytest.fail(f"{message}; refresh it with `python tools/mpl_signatures.py --write`")
        pytest.skip(message)
    fresh = mpl_signatures.build_snapshot()
    assert fresh == committed, (
        "the signature snapshot is stale (a name was added or removed); "
        "run `python tools/mpl_signatures.py --write`")


def _params(*specs):
    """`("x", "positional")`, `("y", "positional", 1)`, ... as snapshot records."""
    out = []
    for spec in specs:
        record = {"name": spec[0], "kind": spec[1]}
        if len(spec) > 2:
            record["default"] = spec[2]
        out.append(record)
    return out


@pytest.mark.parametrize(("theirs", "ours", "expected"), [
    # Identical signatures conform.
    (_params(("x", "positional"), ("y", "positional", 1)),
     _params(("x", "positional"), ("y", "positional", 1)), []),
    # A pure pass-through accepts every call.
    (_params(("x", "positional")), _params(("args", "*args"), ("kwargs", "**kwargs")), []),
    # A renamed parameter breaks keyword calls.
    (_params(("b", "positional")), _params(("visible", "positional")),
     ["k: positional parameter 1 is 'visible', Matplotlib's is 'b'",
      "k: does not accept 'b'", "k: accepts 'visible', which Matplotlib does not"]),
    # An inserted positional parameter shifts the ones after it.
    (_params(("x", "positional"), ("step", "positional", None), ("kwargs", "**kwargs")),
     _params(("x", "positional"), ("color", "positional", None), ("step", "positional", None),
             ("kwargs", "**kwargs")),
     ["k: positional parameter 2 is 'color', Matplotlib's is 'step'",
      "k: extra positional parameters ['step']"]),
    # A keyword-only parameter cannot be passed by position.
    (_params(("x", "positional"), ("y", "positional", None)),
     _params(("x", "positional"), ("y", "keyword-only", None)),
     ["k: positional parameter 2 'y' is not positional"]),
    # Defaults must agree, numerically (1 == 1.0) but not across types.
    (_params(("n", "positional", 1)), _params(("n", "positional", 1.0)), []),
    (_params(("n", "positional", None)), _params(("n", "positional", 0)),
     ["k: 'n' defaults to 0, Matplotlib's is None"]),
    (_params(("n", "positional", True)), _params(("n", "positional", 1)),
     ["k: 'n' defaults to 1, Matplotlib's is True"]),
    # Defaults that are objects (functions, enums) are not compared.
    (_params(("f", "positional", mpl_signatures.OPAQUE)), _params(("f", "positional", None)), []),
    # Optional in Matplotlib, required here.
    (_params(("n", "positional", 1)), _params(("n", "positional")),
     ["k: 'n' is required, Matplotlib defaults it"]),
    # **kwargs here absorbs Matplotlib's named keywords.
    (_params(("x", "positional"), ("alpha", "keyword-only", None)),
     _params(("x", "positional"), ("kwargs", "**kwargs")), []),
])
def test_signature_comparison_rules(theirs, ours, expected):
    assert sorted(mpl_signatures.compare("k", theirs, ours)) == sorted(expected)


# -- behaviour pinned to Matplotlib's results ----------------------------------


def test_figaspect_matches_matplotlib():
    # Matplotlib keeps rcParams' figure height and derives the width from it.
    assert plt.figaspect(0.5).tolist() == [9.6, 4.8]
    assert plt.figaspect(2).tolist() == [4.0, 8.0]
    assert plt.figaspect(1).tolist() == [4.8, 4.8]
    assert plt.figaspect(np.zeros((10, 20))).tolist() == [9.6, 4.8]


def test_xcorr_and_acorr_normalise_by_default():
    x = np.array([1.0, 2.0, 0.0, -1.0, 3.0, 1.0])
    fig, ax = plt.subplots()
    _, corr, *_ = ax.xcorr(x, 2 * x[::-1], maxlags=2)
    assert corr == pytest.approx([-0.125, 0.125, 0.875, 0.3125, -0.375])
    _, corr, *_ = ax.acorr(x, maxlags=1)
    assert corr == pytest.approx([0.125, 1.0, 0.125])
    plt.close(fig)


def test_date_numbers_count_days_from_the_1970_epoch():
    assert plt.dates.get_epoch() == "1970-01-01T00:00:00"
    assert plt.dates.date2num(dt.datetime(1970, 1, 1)) == 0.0
    assert plt.dates.date2num(dt.datetime(2021, 1, 1, 6)) == pytest.approx(18628.25)
    assert plt.dates.date2num(np.datetime64("1970-01-02")) == pytest.approx(1.0)
    moment = dt.datetime(2020, 1, 1, 12, 30, 15, 250000)
    assert plt.dates.num2date(plt.dates.date2num(moment)).replace(tzinfo=None) == moment


def test_set_epoch_moves_the_date_origin():
    try:
        plt.dates.set_epoch("2000-01-01T00:00:00")
        assert plt.dates.date2num(dt.datetime(2000, 1, 2)) == pytest.approx(1.0)
        assert plt.dates.num2date(1.0).replace(tzinfo=None) == dt.datetime(2000, 1, 2)
    finally:
        plt.dates.set_epoch("1970-01-01T00:00:00")
    assert plt.dates.date2num(dt.datetime(1970, 1, 2)) == pytest.approx(1.0)


# Ticks inside the view, as Matplotlib 3.11 places them (one extra tick on each
# side, which Matplotlib returns and the axis clips, is left out).
LOCATOR_CASES = [
    ("YearLocator", (5,), {}, (2001, 3, 1), (2031, 1, 1),
     ["2005-01-01", "2010-01-01", "2015-01-01", "2020-01-01", "2025-01-01", "2030-01-01"]),
    ("YearLocator", (), {"month": 7}, (2001, 3, 1), (2005, 1, 1),
     ["2001-07-01", "2002-07-01", "2003-07-01", "2004-07-01"]),
    ("MonthLocator", ([1, 7],), {}, (2020, 1, 1), (2022, 1, 1),
     ["2020-01-01", "2020-07-01", "2021-01-01", "2021-07-01", "2022-01-01"]),
    ("MonthLocator", (), {"interval": 3}, (2020, 2, 10), (2021, 1, 1),
     ["2020-03-01", "2020-06-01", "2020-09-01", "2020-12-01"]),
    ("MonthLocator", (), {"bymonthday": 15}, (2020, 1, 1), (2020, 5, 1),
     ["2020-01-15", "2020-02-15", "2020-03-15", "2020-04-15"]),
    ("DayLocator", ([1, 15],), {}, (2020, 1, 1), (2020, 3, 1),
     ["2020-01-01", "2020-01-15", "2020-02-01", "2020-02-15", "2020-03-01"]),
    ("DayLocator", (), {"interval": 7}, (2020, 1, 1), (2020, 2, 1),
     ["2020-01-05", "2020-01-12", "2020-01-19", "2020-01-26"]),
    ("WeekdayLocator", (0,), {}, (2020, 1, 1), (2020, 2, 1),
     ["2020-01-06", "2020-01-13", "2020-01-20", "2020-01-27"]),
    ("WeekdayLocator", (), {}, (2020, 1, 1), (2020, 2, 1),
     ["2020-01-07", "2020-01-14", "2020-01-21", "2020-01-28"]),
    ("WeekdayLocator", ([0, 3],), {"interval": 2}, (2020, 1, 1), (2020, 2, 1),
     ["2020-01-02", "2020-01-06", "2020-01-16", "2020-01-20", "2020-01-30"]),
    ("HourLocator", (range(0, 24, 6),), {}, (2020, 1, 1), (2020, 1, 2),
     ["2020-01-01 00:00", "2020-01-01 06:00", "2020-01-01 12:00", "2020-01-01 18:00",
      "2020-01-02 00:00"]),
    ("HourLocator", (), {"interval": 3}, (2020, 1, 1, 1), (2020, 1, 1, 12),
     ["2020-01-01 02:00", "2020-01-01 05:00", "2020-01-01 08:00", "2020-01-01 11:00"]),
    ("MinuteLocator", ([0, 30],), {}, (2020, 1, 1), (2020, 1, 1, 1),
     ["2020-01-01 00:00", "2020-01-01 00:30", "2020-01-01 01:00"]),
    ("SecondLocator", (), {"interval": 15}, (2020, 1, 1), (2020, 1, 1, 0, 1),
     ["2020-01-01 00:00:00", "2020-01-01 00:00:15", "2020-01-01 00:00:30",
      "2020-01-01 00:00:45", "2020-01-01 00:01:00"]),
    ("MicrosecondLocator", (), {"interval": 250000}, (2020, 1, 1), (2020, 1, 1, 0, 0, 1),
     ["2020-01-01 00:00:00", "2020-01-01 00:00:00.250000", "2020-01-01 00:00:00.500000",
      "2020-01-01 00:00:00.750000", "2020-01-01 00:00:01"]),
]


def _in_view_ticks(locator, start, stop, to_num, to_date):
    a, b = dt.datetime(*start), dt.datetime(*stop)
    ticks = [to_date(value).replace(tzinfo=None) for value in locator.tick_values(to_num(a), to_num(b))]
    return [tick for tick in ticks if a <= tick <= b]


@pytest.mark.parametrize(("name", "args", "kwargs", "start", "stop", "expected"), LOCATOR_CASES)
def test_date_locators_take_matplotlibs_arguments(name, args, kwargs, start, stop, expected):
    locator = getattr(plt, name)(*args, **kwargs)
    ticks = _in_view_ticks(locator, start, stop, plt.dates.date2num, plt.dates.num2date)
    assert ticks == [dt.datetime.fromisoformat(text) for text in expected]


@pytest.mark.parametrize(("name", "args", "kwargs", "start", "stop", "expected"), LOCATOR_CASES)
def test_date_locators_match_live_matplotlib(name, args, kwargs, start, stop, expected):
    mdates = pytest.importorskip("matplotlib.dates")
    theirs = getattr(mdates, name)(*args, **kwargs)
    a, b = dt.datetime(*start), dt.datetime(*stop)
    reference = [mdates.num2date(v).replace(tzinfo=None) for v in theirs.tick_values(a, b)]
    reference = [tick for tick in reference if a <= tick <= b]
    ours = _in_view_ticks(getattr(plt, name)(*args, **kwargs), start, stop,
                          plt.dates.date2num, plt.dates.num2date)
    assert ours == reference


def _row_offsets(rows):
    return [float(np.mean(handles[0].get_ydata())) for handles in rows]


@pytest.mark.parametrize(("positions", "kwargs", "expected"), [
    ([[1, 2]], {}, [1.0]),  # a single row sits at the offset
    ([[1, 2], [3], [4]], {}, [0.0, 1.0, 2.0]),  # rows stack from 0
    ([[1, 2], [3]], {"lineoffsets": 2}, [0.0, 2.0]),
    ([[1], [2]], {"lineoffsets": [5, 7]}, [5.0, 7.0]),
])
def test_eventplot_places_rows_like_matplotlib(positions, kwargs, expected):
    fig, ax = plt.subplots()
    assert _row_offsets(ax.eventplot(positions, **kwargs)) == pytest.approx(expected)
    plt.close(fig)


@pytest.mark.parametrize(("heights", "kwargs", "lefts"), [
    # A list holds one dataset per entry.
    ([[1, 2, 3], [4, 5, 6]], {}, [[-2 / 7, 5 / 7, 12 / 7], [0.0, 1.0, 2.0]]),
    ({"a": [1, 2], "b": [3, 4], "c": [5, 6]},
     {"group_spacing": 0.5, "bar_spacing": 0.1},
     [[-0.432432, 0.567568], [-0.135135, 0.864865], [0.162162, 1.162162]]),
    # A 2-D array holds one dataset per column.
    (np.array([[1, 2], [3, 4], [5, 6]]), {}, [[-2 / 7, 5 / 7, 12 / 7], [0.0, 1.0, 2.0]]),
])
def test_grouped_bar_lays_out_datasets_like_matplotlib(heights, kwargs, lefts):
    fig, ax = plt.subplots()
    result = ax.grouped_bar(heights, **kwargs)
    got = [[patch.get_x() for patch in container] for container in result.bar_containers]
    assert got == [pytest.approx(row, abs=1e-6) for row in lefts]
    plt.close(fig)


def test_normalize_autoscale_reads_the_data():
    norm = plt.Normalize()
    norm.autoscale(np.array([[3.0, 1.0], [7.0, 2.0]]))
    assert (norm.vmin, norm.vmax) == (1.0, 7.0)
    norm = plt.Normalize(vmin=0)
    norm.autoscale_None(A=[3, 9])  # integers, and Matplotlib's parameter name
    assert (norm.vmin, norm.vmax) == (0.0, 9.0)
    assert np.asarray(plt.Normalize(0, 4)([1, 2])).tolist() == [0.25, 0.5]


# -- calls Matplotlib accepts that used to fail or misbehave --------------------


@pytest.mark.parametrize("call", [
    lambda ax, x: ax.psd(x, NFFT=None, Fs=None, Fc=None, sides=None, return_line=None),
    lambda ax, x: ax.csd(x, x, NFFT=None, Fs=None, Fc=None, sides=None),
    lambda ax, x: ax.specgram(x, NFFT=None, Fs=None, Fc=None),
    lambda ax, x: ax.magnitude_spectrum(x, Fs=None, Fc=None, sides=None, scale=None),
    lambda ax, x: ax.angle_spectrum(x, Fs=None, Fc=None, sides=None),
    lambda ax, x: ax.phase_spectrum(x, Fs=None, Fc=None, sides=None),
    lambda ax, x: ax.hist(x, bins=None),
    lambda ax, x: ax.imshow(np.eye(3), origin=None),
], ids=["psd", "csd", "specgram", "magnitude_spectrum", "angle_spectrum",
        "phase_spectrum", "hist", "imshow"])
def test_none_means_the_default(call):
    """Matplotlib reads `None` as "use the default"; so must matplotvite."""
    fig, ax = plt.subplots()
    call(ax, np.random.default_rng(0).normal(size=512))
    plt.close(fig)


def test_bar_with_none_bottom_still_draws_its_bars(tmp_path):
    fig, ax = plt.subplots()
    ax.bar([1, 2, 3], [3, 1, 2], bottom=None)
    ax.barh([1, 2], [2, 1], left=None)
    path = tmp_path / "bars.svg"
    fig.savefig(path)
    assert path.read_text(encoding="utf-8").count("<rect") >= 6  # background + 5 bars
    plt.close(fig)


def test_positional_calls_bind_like_matplotlib():
    fig, ax = plt.subplots()
    # annotate(text, xy, xytext, xycoords, textcoords): no colour argument here.
    ax.annotate("a", (0.5, 0.5), (0.2, 0.2), "data", "axes fraction")
    # fill_between(x, y1, y2, where, interpolate, step)
    ax.fill_between([0, 1, 2], [1, 2, 1], 0, None, False, "pre")
    ax.fill_betweenx([0, 1, 2], [1, 2, 1], 0, None, "post")
    # imshow(X, cmap, norm)
    ax.imshow(np.eye(3), "gray", plt.Normalize(0, 1))
    # broken_barh(xranges, yrange, align)
    ax.broken_barh([(1, 2)], (0, 1), "center")
    # set_title(label, fontdict) and set_xlabel(xlabel, fontdict)
    ax.set_title("t", {"fontsize": 20})
    assert ax.title_size == 20
    ax.set_xlabel("x", {"fontsize": 9})
    assert ax.xlabel_size == 9
    plt.close(fig)


def test_colorbar_takes_cax_second():
    fig, ax = plt.subplots()
    image = ax.imshow(np.eye(3))
    cax = fig.add_axes([0.9, 0.1, 0.03, 0.8])
    assert fig.colorbar(image, cax) is not None
    plt.close(fig)


def test_matplotlib_keyword_names_are_accepted():
    fig, ax = plt.subplots()
    line, = ax.plot([0, 1], [0, 1])
    line.set_linewidth(w=2)
    line.set_visible(b=True)
    line.set_label(s="curve")
    line.set_zorder(level=3)
    assert line.get_xdata(orig=True).tolist() == [0, 1]
    fig.set_size_inches(w=4, h=3, forward=True)
    assert fig.get_size_inches() == (4.0, 3.0)
    fig.set_figwidth(val=5)
    fig.set_dpi(val=80)
    ax.set_visible(b=True)
    ax.set_xmargin(m=0.1)
    ax.set_box_aspect()
    assert ax.get_title(loc="center") == ""
    assert ax.get_xticklines(minor=True) == []
    ax.set_position([0.1, 0.1, 0.8, 0.8], which="both")
    ax.get_legend_handles_labels(legend_handler_map=None)
    assert isinstance(plt.get_backend(auto_select=False), str)
    plt.close(fig)


def test_title_location_is_reported_by_get_title():
    fig, ax = plt.subplots()
    ax.set_title("left title", loc="left")
    assert ax.get_title("left") == "left title"
    assert ax.get_title() == ""
    with pytest.raises(ValueError):
        ax.get_title("middle")
    plt.close(fig)


def test_pyplot_labels_forward_their_keywords():
    fig, ax = plt.subplots()
    plt.xlabel("x", color="#ff0000", fontsize=8)
    plt.ylabel("y", {"fontsize": 7})
    assert ax.xlabel_color == "#ff0000"
    assert ax.xlabel_size == 8
    assert ax.ylabel_size == 7
    plt.close(fig)


def test_subplots_take_width_and_height_ratios():
    fig, axs = plt.subplots(1, 2, width_ratios=[1, 3])
    widths = [ax.get_position().width for ax in axs]
    assert widths[1] > 2 * widths[0]
    plt.close(fig)
    with pytest.raises(ValueError):
        plt.subplots(1, 2, width_ratios=[1, 3], gridspec_kw={"width_ratios": [1, 1]})


def test_figure_constructor_takes_matplotlibs_keywords():
    fig = plt.Figure(figsize=(3, 2), linewidth=2, layout="constrained")
    assert fig.get_layout_engine().name == "constrained"
    assert plt.Figure(tight_layout=True).get_layout_engine().name == "tight"
    with pytest.raises(TypeError):
        plt.Figure(not_a_figure_keyword=1)


def test_gridspec_edges_take_matplotlibs_order():
    gs = plt.GridSpec(2, 2, None, 0.1, 0.2, 0.9, 0.8)  # left, bottom, right, top
    assert (gs.left, gs.bottom, gs.right, gs.top) == (0.1, 0.2, 0.9, 0.8)


def test_live_matplotlib_agrees_on_the_pinned_values():
    """The hard-coded values above are what the installed Matplotlib returns."""
    pytest.importorskip("matplotlib")
    import matplotlib

    matplotlib.use("Agg")
    import matplotlib.pyplot as mpl

    for arg in (0.5, 2, 1, np.zeros((10, 20))):
        assert plt.figaspect(arg).tolist() == mpl.figaspect(arg).tolist()
    x = np.array([1.0, 2.0, 0.0, -1.0, 3.0, 1.0])
    fig, ax = mpl.subplots()
    theirs = ax.xcorr(x, 2 * x[::-1], maxlags=2)[1]
    mpl.close(fig)
    fig, ax = plt.subplots()
    assert ax.xcorr(x, 2 * x[::-1], maxlags=2)[1] == pytest.approx(theirs)
    plt.close(fig)
    from matplotlib import dates as mdates
    for moment in (dt.datetime(1970, 1, 1), dt.datetime(2021, 1, 1, 6, 30)):
        assert plt.dates.date2num(moment) == pytest.approx(mdates.date2num(moment))


# -- legend behaviour ----------------------------------------------------------

LEGEND_WORDS = {"alpha", "beta", "slab", "bins"}


def _legend_svg_text(fig):
    """The legend words drawn in `fig`'s SVG, in drawing order."""
    if type(fig).__module__.startswith("matplotlib"):
        buf = io.BytesIO()
        fig.savefig(buf, format="svg")
        body = buf.getvalue()
    else:
        body = fig.savefig(format="svg")
    if isinstance(body, str):
        body = body.encode()
    found = (word.decode().strip() for word in
             re.findall(rb"<text[^>]*>(?:<tspan[^>]*>)?([^<]*)", body))
    return [word for word in found if word in LEGEND_WORDS]


def _both_legends(scene):
    """`scene(plt, ax)` on both libraries, as `(texts, legend shown)`."""
    matplotlib = pytest.importorskip("matplotlib")
    matplotlib.use("Agg")
    # Matplotlib draws text as paths by default, which hides it from the SVG.
    matplotlib.rcParams["svg.fonttype"] = "none"
    import matplotlib.pyplot as mpl
    fig, ax = mpl.subplots()
    scene(mpl, ax)
    theirs = (_legend_svg_text(fig), ax.get_legend() is not None)
    mpl.close(fig)
    fig, ax = plt.subplots()
    scene(plt, ax)
    ours = (_legend_svg_text(fig), ax.get_legend() is not None)
    plt.close(fig)
    return ours, theirs


def _repeated_label(scene_plt, ax):
    ax.plot([0, 1], [0, 1], label="alpha")
    ax.plot([0, 1], [1, 0], label="alpha")
    ax.legend()


def test_legend_lists_a_repeated_label_like_matplotlib():
    ours, theirs = _both_legends(_repeated_label)
    # Matplotlib lists both artists, not one row per distinct label.
    assert ours == theirs == (["alpha", "alpha"], True)


def _same_handle_twice(scene_plt, ax):
    line = ax.plot([0, 1], [0, 1], label="alpha")[0]
    ax.plot([0, 1], [1, 0], label="beta")
    ax.legend(handles=[line, line])


def _handles_in_given_order(scene_plt, ax):
    first = ax.plot([0, 1], [0, 1], label="alpha")[0]
    second = ax.plot([0, 1], [1, 0], label="beta")[0]
    ax.legend(handles=[second, first, second])


@pytest.mark.parametrize(("scene", "words"), [
    (_same_handle_twice, ["alpha", "alpha"]),
    (_handles_in_given_order, ["beta", "alpha", "beta"]),
])
def test_legend_lists_one_row_per_handle_like_matplotlib(scene, words):
    # A handle named twice gets two rows: Matplotlib lists the handles, not the
    # distinct labels behind them.
    ours, theirs = _both_legends(scene)
    assert ours == theirs == (words, True)


def _more_handles(scene_plt, ax):
    lines = [ax.plot([0, 1], [0, 1], label="alpha")[0],
             ax.plot([0, 1], [1, 0], label="beta")[0]]
    ax.legend(handles=lines, labels=["alpha"])


def _more_labels(scene_plt, ax):
    lines = [ax.plot([0, 1], [0, 1], label="alpha")[0]]
    ax.legend(handles=lines, labels=["alpha", "beta"])


@pytest.mark.parametrize("scene", [_more_handles, _more_labels])
def test_legend_lists_one_row_per_pair_like_matplotlib(scene):
    ours, theirs = _both_legends(scene)
    assert ours == theirs == (["alpha"], True)


def test_mismatched_handles_and_labels_warn_like_matplotlib():
    matplotlib = pytest.importorskip("matplotlib")
    matplotlib.use("Agg")
    import matplotlib.pyplot as mpl
    fig, ax = mpl.subplots()
    with pytest.warns(UserWarning, match="Mismatched number of handles and labels") as theirs:
        _more_handles(mpl, ax)
    mpl.close(fig)
    fig, ax = plt.subplots()
    with pytest.warns(UserWarning, match="Mismatched number of handles and labels") as ours:
        _more_handles(plt, ax)
    plt.close(fig)
    assert str(ours[0].message) == str(theirs[0].message)


def _handle_label_scene(scene_plt, ax):
    ax.plot([0, 1], [0, 1], label="line-a")
    ax.bar([0, 1], [1, 2], label="bars-a")
    ax.fill_between([0, 1], [0, 1], [1, 2], label="fill-a")
    ax.scatter([0, 1], [1, 0], label="dots-a")
    ax.add_patch(scene_plt.Rectangle((0, 0), 1, 1, label="patch-a"))
    ax.plot([0, 1], [1, 0], label="line-b")
    ax.plot([0, 1], [0.5, 0.5], label="_hidden")
    ax.plot([0, 1], [0.2, 0.8])


def test_get_legend_handles_labels_lists_every_artist_like_matplotlib():
    fig, ax = plt.subplots()
    _handle_label_scene(plt, ax)
    ours = ax.get_legend_handles_labels()[1]
    plt.close(fig)
    expected = ["line-a", "fill-a", "dots-a", "patch-a", "line-b", "bars-a"]
    assert ours == expected
    matplotlib = pytest.importorskip("matplotlib")
    matplotlib.use("Agg")
    import matplotlib.pyplot as mpl
    fig, ax = mpl.subplots()
    _handle_label_scene(mpl, ax)
    assert ax.get_legend_handles_labels()[1] == expected
    mpl.close(fig)


def _empty_handles_positional(scene_plt, ax):
    ax.plot([0, 1], [0, 1], label="alpha")
    ax.legend([])


def _empty_handles_keyword(scene_plt, ax):
    ax.plot([0, 1], [0, 1], label="alpha")
    ax.legend(handles=[])


@pytest.mark.parametrize("scene", [_empty_handles_positional, _empty_handles_keyword])
def test_legend_with_empty_handles_lists_nothing_like_matplotlib(scene):
    ours, theirs = _both_legends(scene)
    # Matplotlib still makes a (nearly empty) legend for the plot background.
    assert ours == theirs == ([], True)


def _bar_label(scene_plt, ax):
    ax.bar([0, 1], [1, 2], label="slab")
    ax.legend()


def _hist_label(scene_plt, ax):
    ax.hist([1, 2, 2, 3], label="bins")
    ax.legend()


@pytest.mark.parametrize(("scene", "word"), [(_bar_label, "slab"), (_hist_label, "bins")])
def test_legend_container_shows_its_own_label_like_matplotlib(scene, word):
    ours, theirs = _both_legends(scene)
    assert ours == theirs == ([word], True)


def test_polar_bar_handles_report_matplotlibs_box():
    fig, ax = plt.subplots(subplot_kw={"projection": "polar"})
    bar = ax.bar([0.5], [1.0], width=0.4, bottom=0.5)[0]
    ours = (bar.get_x(), bar.get_y(), bar.get_width(), bar.get_height())
    plt.close(fig)
    matplotlib = pytest.importorskip("matplotlib")
    matplotlib.use("Agg")
    import matplotlib.pyplot as mpl
    fig, ax = mpl.subplots(subplot_kw={"projection": "polar"})
    bar = ax.bar([0.5], [1.0], width=0.4, bottom=0.5)[0]
    theirs = (bar.get_x(), bar.get_y(), bar.get_width(), bar.get_height())
    mpl.close(fig)
    assert ours == pytest.approx(theirs)


def test_polar_bar_label_lands_at_the_bar_end_like_matplotlib():
    matplotlib = pytest.importorskip("matplotlib")
    matplotlib.use("Agg")
    import matplotlib.pyplot as mpl
    fig, ax = mpl.subplots(subplot_kw={"projection": "polar"})
    labels = ax.bar_label(ax.bar([0.0, 1.0], [1.0, 2.0], width=0.5))
    # Matplotlib keeps the label anchor in theta/r, so compare in those terms.
    theirs = [(float(item.xy[0]), float(item.xy[1]), item.get_text())
              for item in labels]
    mpl.close(fig)
    fig, ax = plt.subplots(subplot_kw={"projection": "polar"})
    ax.bar_label(ax.bar([0.0, 1.0], [1.0, 2.0], width=0.5))
    ours = [(float(np.arctan2(entry[1], entry[0])),
             float(np.hypot(entry[0], entry[1])), entry[2])
            for entry in ax.texts]
    plt.close(fig)
    assert [item[2] for item in ours] == [item[2] for item in theirs] == ["1", "2"]
    for mine, other in zip(ours, theirs):
        assert mine[0] == pytest.approx(other[0])
        assert mine[1] == pytest.approx(other[1])

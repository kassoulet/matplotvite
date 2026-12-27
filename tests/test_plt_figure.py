"""Figure lifecycle, subplot layout and output formats."""

import io
import re
import struct
import zlib

import matplotvite as plt
import numpy as np
import pytest
from plt_helpers import (
    _fig,
)
from png_utils import decode_png_rgba


def test_png(tmp_path):
    p = tmp_path / "a.png"
    _fig().savefig(p)
    b = p.read_bytes()
    assert b[:8] == b"\x89PNG\r\n\x1a\n"
    assert int.from_bytes(b[16:20], "big") == 400 and int.from_bytes(b[20:24], "big") == 300


@pytest.mark.parametrize("compression", ["fast", "default", "best"])
def test_png_compression(tmp_path, compression):
    p = tmp_path / f"{compression}.png"
    _fig()
    plt.savefig(p, compression=compression)
    assert p.read_bytes()[:8] == b"\x89PNG\r\n\x1a\n"


def test_png_compression_invalid(tmp_path):
    with pytest.raises(ValueError):
        _fig().savefig(tmp_path / "bad.png", compression="tiny")
    with pytest.raises(ValueError):
        _fig().savefig(tmp_path / "bad.svg", compression="fast")


def test_svg(tmp_path):
    p = tmp_path / "a.svg"
    plt.savefig(_fig() and p)
    s = p.read_text(encoding="utf-8")
    assert s.startswith("<svg") and "sq" in s and "</svg>" in s


def test_empty_figure_saves_blank(tmp_path):
    fig = plt.figure((4, 3))
    p = tmp_path / "e.png"
    fig.savefig(p)
    b = p.read_bytes()
    assert b[:8] == b"\x89PNG\r\n\x1a\n"
    assert int.from_bytes(b[16:20], "big") == 400
    assert int.from_bytes(b[20:24], "big") == 300
    assert fig.savefig(None, format="svg").decode().startswith("<svg")


def test_pdf(tmp_path):
    fig = plt.figure((4, 3)); plt.plot([1, 2, 3], [1, 4, 9]); plt.title("pdf")
    # Extension inference and an explicit format must both produce a real PDF
    # (not a PNG with a .pdf suffix), sized from the figure in inches.
    for name, kw in (("inferred.pdf", {}), ("explicit.pdf", {"format": "pdf"})):
        p = tmp_path / name
        fig.savefig(p, **kw)
        b = p.read_bytes()
        assert b[:5] == b"%PDF-" and b.rstrip().endswith(b"%%EOF")
        m = re.search(rb"MediaBox \[0 0 ([\d.]+) ([\d.]+)\]", b)
        assert m, "missing MediaBox"
        w, h = (float(v) for v in m.groups())
        assert abs(w - 288) < 0.5 and abs(h - 216) < 0.5


def test_dpi_and_format_override(tmp_path):
    plt.figure((4, 3)); plt.plot([1, 2, 3])
    hi = tmp_path / "hi.png"
    plt.savefig(hi, dpi=200)
    b = hi.read_bytes()
    assert (int.from_bytes(b[16:20], "big"), int.from_bytes(b[20:24], "big")) == (800, 600)

    svg = tmp_path / "out.dat"
    plt.savefig(svg, format="svg")
    assert svg.read_text(encoding="utf-8").startswith("<svg")


def test_pdf_background_alpha_is_blended_over_white(tmp_path):
    fig = plt.figure((2, 2), facecolor=(1.0, 0.0, 0.0, 0.5))
    fig.gca().plot([0, 1], [1, 0])
    p = tmp_path / "alpha.pdf"
    fig.savefig(p)
    assert re.search(rb"1 0\.498\d* 0\.498\d* rg", p.read_bytes())


def test_bad_savefig_kwargs(tmp_path):
    plt.figure(); plt.plot([1, 2])
    # format="pdf" is now supported; only bbox_inches="loose" should raise
    with pytest.raises(ValueError):
        plt.savefig(tmp_path / "x.png", bbox_inches="loose")


def test_axes_position_and_window_extent():
    fig, axs = plt.subplots(2, 2, figsize=(8, 6))
    b = axs[0, 1].get_position()
    # Matplotlib's default subplot margins and 0.2 grid spacing.
    assert b.x0 == pytest.approx(0.54772727) and b.width == pytest.approx(0.35227273)
    assert b.y0 == pytest.approx(0.53) and b.height == pytest.approx(0.35)
    assert axs[0, 0].get_position().x0 == pytest.approx(0.125)
    assert axs[1, 0].get_position().y0 == pytest.approx(0.11)
    assert b.bounds == (b.x0, b.y0, b.width, b.height)
    px = axs[1, 1].get_window_extent()
    assert px.width > 300 and px.height > 200
    assert axs[0, 0].get_tightbbox().bounds == axs[0, 0].get_window_extent().bounds
    assert axs[0, 0].get_figure() is fig


def test_axes_clear_empties_the_figure(tmp_path):
    plt.figure()
    ax = plt.gca()
    ax.plot([1, 2], [2, 1])
    ax.text(0, 0, "gone")
    ax.clear()
    assert ax.get_xlim() == pytest.approx((-0.05, 1.05))
    p = tmp_path / "empty.svg"
    plt.savefig(p)
    assert "gone" not in p.read_text(encoding="utf-8")


def test_figure_introspection_and_add_axes(tmp_path):
    fig = plt.figure((5, 4))
    assert fig.get_size_inches() == (5, 4)
    assert fig.get_dpi() == plt.DPI
    assert fig.draw_without_rendering() is None and fig.draw() is None
    ax = fig.add_axes([0.1, 0.1, 0.8, 0.8])
    assert isinstance(ax, plt.Axes) and fig.get_axes() == [ax]
    assert ax.get_position().bounds == (0.1, 0.1, 0.8, 0.8)
    ax.plot([0, 1], [1, 0])
    fig.set_size_inches(6, 3)
    p = tmp_path / "fa.png"
    fig.savefig(p)
    b = p.read_bytes()
    assert (int.from_bytes(b[16:20], "big"), int.from_bytes(b[20:24], "big")) == (600, 300)


def test_figure_state_accessors(tmp_path):
    fig = plt.figure((4, 3))
    ax = fig.add_axes([0.1, 0.1, 0.8, 0.8])
    assert fig.get_figwidth() == 4.0 and fig.get_figheight() == 3.0
    fig.set_figwidth(5)
    fig.set_figheight(2.5)
    assert fig.get_size_inches() == pytest.approx((5.0, 2.5))
    assert fig.get_linewidth() == 0.0
    fig.set_linewidth(2.0)
    assert fig.get_linewidth() == 2.0
    with pytest.raises(ValueError):
        fig.set_linewidth(-1)
    fig.set_edgecolor("red")
    assert fig.get_edgecolor()
    fig.suptitle("Top")
    fig.supxlabel("X")
    fig.supylabel("Y")
    assert fig.get_suptitle() == "Top"
    assert fig.get_supxlabel() == "X" and fig.get_supylabel() == "Y"
    assert fig.get_constrained_layout_pads() == (None, None, None, None)
    assert fig.sca(ax) is ax
    fig.set_dpi(120)
    assert fig.get_dpi() == 120
    p = tmp_path / "state.png"
    fig.savefig(p)
    b = p.read_bytes()
    assert (int.from_bytes(b[16:20], "big"), int.from_bytes(b[20:24], "big")) == (600, 300)

    other = fig.add_axes([0.0, 0.0, 0.5, 0.5])
    fig.delaxes(other)
    assert other not in fig.get_axes()
    fig.clf()
    assert fig.get_axes() == [] and fig.get_suptitle() == ""
    assert fig.get_supxlabel() == "" and fig.get_supylabel() == ""


def test_mpl_toolkits_inset_axes(tmp_path):
    from matplotvite.mpl_toolkits.axes_grid1.inset_locator import (
        inset_axes,
        zoomed_inset_axes,
    )

    fig, ax = plt.subplots(figsize=(4, 3))
    ax.plot([0, 1], [0, 1])
    inset = inset_axes(ax, width="30%", height="25%", loc="upper right", borderpad=0)
    parent = ax.get_position()
    assert inset.get_position().width == pytest.approx(0.3 * parent.width)
    assert inset.get_position().height == pytest.approx(0.25 * parent.height)
    inset.plot([0, 1], [1, 0], color="red")
    assert inset in fig.get_axes()
    zoomed = zoomed_inset_axes(ax, 2, loc="lower left", borderpad=0)
    assert zoomed.get_xlim() != ax.get_xlim()
    p = tmp_path / "toolkit-inset.svg"
    fig.savefig(p)
    assert "#FF0000" in p.read_text(encoding="utf-8").upper()


def test_pdfpages_writes_multiple_pages(tmp_path):
    from matplotvite.backends.backend_pdf import PdfPages

    path = tmp_path / "multipage.pdf"
    with PdfPages(path) as pdf:
        for index in range(2):
            fig, ax = plt.subplots(figsize=(3, 2))
            ax.plot([0, 1], [index, index + 1])
            pdf.savefig(fig)
            plt.close(fig)
        pdf.attach_note("a note")
        pdf.infodict()["Title"] = "Two pages"
    data = path.read_bytes()
    assert data.startswith(b"%PDF")
    assert b"/Count 2" in data


def test_savefig_eps_writes_postscript(tmp_path):
    fig, ax = plt.subplots(figsize=(4, 3))
    ax.plot([0, 1], [0, 1])
    path = tmp_path / "figure.eps"
    fig.savefig(path, dpi=150)
    data = path.read_bytes()
    assert data.startswith(b"%!PS-Adobe-3.0 EPSF-3.0\n")
    assert b"%%BoundingBox: 0 0 " in data
    assert b"showpage" in data
    assert data.rstrip().endswith(b"%%EOF")


def test_inset_axes_png_keeps_parent_and_child_content():
    fig, ax = plt.subplots(figsize=(4, 3))
    ax.plot([0, 1], [0, 1], color="blue", linewidth=3)
    inset = ax.inset_axes([0.5, 0.5, 0.4, 0.3])
    inset.plot([0, 1], [1, 0], color="red", linewidth=3)
    width, _, rows = decode_png_rgba(fig.savefig(format="png"))
    red = blue = 0
    for row in rows:
        for x in range(0, width * 4, 4):
            r, g, b = row[x], row[x + 1], row[x + 2]
            red += r > 150 and g < 100 and b < 100
            blue += b > 150 and r < 100 and g < 120
    # Overlay panels share one document, so the parent line must survive the
    # inset's opaque background outside the inset rectangle.
    assert red > 20 and blue > 20


def test_inset_axes_is_placed_in_axes_fraction(tmp_path):
    fig, ax = plt.subplots(figsize=(4, 3))
    ax.plot([0, 1], [0, 1])
    inset = ax.inset_axes([0.5, 0.5, 0.4, 0.3])
    inset.plot([0, 1], [1, 0], color="red")
    parent, child = ax.get_position(), inset.get_position()
    assert child.x0 == pytest.approx(parent.x0 + 0.5 * parent.width)
    assert child.y0 == pytest.approx(parent.y0 + 0.5 * parent.height)
    assert inset in fig.get_axes()
    p = tmp_path / "inset.svg"
    fig.savefig(p)
    assert "#FF0000" in p.read_text(encoding="utf-8").upper()


def test_rc_figure_figsize_sets_new_figures():
    plt.rcdefaults()
    try:
        plt.rcParams["figure.figsize"] = (8, 6)
        assert plt.figure().get_size_inches() == pytest.approx((8.0, 6.0))
        fig, _ = plt.subplots()
        assert fig.get_size_inches() == pytest.approx((8.0, 6.0))
        # An explicit figsize still wins over the rcParam, as in Matplotlib.
        assert plt.figure(figsize=(3, 2)).get_size_inches() == pytest.approx((3.0, 2.0))
    finally:
        plt.rcdefaults()


def test_fractional_dpi_truncates_figure_pixels():
    plt.figure(figsize=(6.4, 4.8))
    png = plt.savefig(format="png", dpi=72)
    assert int.from_bytes(png[16:20], "big") == 460
    assert int.from_bytes(png[20:24], "big") == 345
    plt.close("all")


def test_rendered_axes_box_follows_figure_fractions():
    """The plot area keeps Matplotlib's fractions across size and dpi."""
    cases = [
        ((6.4, 4.8), 100, (80.0, 57.6, 496.0, 369.6)),
        ((8.0, 4.0), 100, (100.0, 48.0, 620.0, 308.0)),
        ((4.0, 8.0), 100, (50.0, 96.0, 310.0, 616.0)),
        ((6.4, 4.8), 200, (160.0, 115.2, 992.0, 739.2)),
        # The backend's own floor is 72 dpi, so 40 used to draw a larger canvas.
        ((8.0, 6.0), 40, (40.0, 28.8, 248.0, 184.8)),
    ]
    for figsize, dpi, expected in cases:
        fig, ax = plt.subplots(figsize=figsize, dpi=dpi)
        ax.set_facecolor("red")
        ax.plot([0, 1], [0, 1])
        svg = fig.savefig(format="svg").decode()
        rect = re.search(
            r'<rect x="([-\d.]+)" y="([-\d.]+)" width="([-\d.]+)" '
            r'height="([-\d.]+)" opacity="1" fill="#FF0000"', svg)
        assert rect is not None
        x, y, w, h = (float(v) for v in rect.groups())
        # Ruviz writes panel-local coordinates inside a translated group.
        translate = re.search(r'<g transform="translate\(([-\d.]+) ([-\d.]+)\)"', svg)
        if translate is not None:
            x += float(translate.group(1))
            y += float(translate.group(2))
        actual = (x, y, w, h)
        for got, want in zip(actual, expected):
            assert got == pytest.approx(want, abs=1.5)
        plt.close("all")


def test_unchanged_figure_reuses_encoded_bytes(monkeypatch):
    calls = []
    original = plt._render

    def counting(*args):
        calls.append(1)
        return original(*args)

    monkeypatch.setattr(plt, "_render", counting)
    fig = plt.figure((3, 2))
    plt.plot([0, 1], [1, 0])
    first = fig.savefig(format="png")
    second = fig.savefig(format="png")
    assert first == second and len(calls) == 1
    plt.title("changed")
    fig.savefig(format="png")
    assert len(calls) == 2


def test_webp_output(tmp_path):
    plt.figure((3, 2))
    plt.plot([0, 1], [1, 0])
    data = plt.savefig(format="webp")
    assert data[:4] == b"RIFF" and data[8:12] == b"WEBP"
    p = tmp_path / "plot.webp"
    plt.savefig(p)
    assert p.read_bytes()[:4] == b"RIFF"
    with pytest.raises(ValueError):
        plt.savefig(format="gif")


def test_twinx_png_keeps_primary_and_twin_axes():
    fig, ax = plt.subplots(figsize=(5, 4))
    ax.plot([0, 1, 2], [1, 4, 9], color="red", linewidth=4)
    twin = ax.twinx()
    twin.plot([0, 1, 2], [9, 4, 1], color="blue", linewidth=4)
    width, height, rows = decode_png_rgba(fig.savefig(format="png"))
    assert (width, height) == (500, 400)
    red = blue = dark_left = 0
    for _y, row in enumerate(rows):
        for x in range(0, width * 4, 4):
            r, g, b = row[x], row[x + 1], row[x + 2]
            red += r > 160 and g < 100 and b < 100
            blue += b > 160 and r < 100 and g < 100
            if x < width // 5 * 4 and r < 100 and g < 100 and b < 100:
                dark_left += 1
    assert red > 20 and blue > 20
    assert dark_left > 20


def test_figure_and_savefig_colors_and_bytes(tmp_path):

    fig = plt.figure((4, 3), dpi=72, facecolor="red", edgecolor="blue")
    fig.gca().plot([0, 1], [0, 1])
    p = tmp_path / "bg.svg"
    fig.savefig(p)
    s = p.read_text(encoding="utf-8").upper()
    assert 'FILL="#FF0000"' in s
    assert 'STROKE="#0000FF"' in s
    data = fig.savefig(None, format="png")
    assert data[:8] == b"\x89PNG\r\n\x1a\n"
    buf = io.BytesIO()
    fig.savefig(buf, format="svg")
    assert buf.getvalue().startswith(b"<svg")


def test_savefig_hashes_panel_arrays_once(monkeypatch):
    array_ids = []
    original = plt._hash_value

    def counting_hash(hasher, value):
        if isinstance(value, np.ndarray):
            array_ids.append(id(value))
        return original(hasher, value)

    monkeypatch.setattr(plt, "_hash_value", counting_hash)
    plt.figure()
    plt.plot(np.arange(100.0), np.arange(100.0) ** 2)
    plt.savefig(None, format="svg")
    # The figure key reuses the per-panel digest; it must not walk the same
    # series array a second time.
    assert array_ids and len(array_ids) == len(set(array_ids))


def test_figure_accepts_number_and_positional_figsize():
    plt.close("all")
    first = plt.figure(1)
    assert first.number == 1
    assert first.get_size_inches() == pytest.approx((6.4, 4.8))
    second = plt.figure(2, (4, 3))
    assert second.number == 2 and second.get_size_inches() == pytest.approx((4, 3))
    third = plt.figure(3, figsize=(5, 4))
    assert third.number == 3 and third.get_size_inches() == pytest.approx((5, 4))
    assert plt.figure(1) is first
    plt.close("all")


def test_savefig_accepts_pad_inches(tmp_path):
    """Matplotlib callers pass pad_inches=0 with bbox_inches='tight'."""
    plt.figure()
    plt.plot([0, 1], [1, 0])
    target = tmp_path / "tight.png"
    plt.savefig(target, bbox_inches="tight", pad_inches=0)
    assert target.stat().st_size > 0


def test_figure_legend_lists_every_axes_label():
    """`fig.legend()` draws one legend for the whole figure."""
    fig, (left, right) = plt.subplots(1, 2)
    left.plot([0, 1], [0, 1], label="upper-series")
    right.plot([0, 1], [1, 0], label="lower-series")
    plain = fig.savefig(format="svg").decode()
    assert "upper-series" not in plain and "lower-series" not in plain
    plain_png = fig.savefig(format="png")
    fig.legend()
    drawn = fig.savefig(format="svg").decode()
    upper = re.search(r">\s*upper-series\s*<", drawn)
    lower = re.search(r">\s*lower-series\s*<", drawn)
    assert upper and lower
    # One box holds both rows, so each row gets a swatch line.
    assert drawn.count("<polyline") > plain.count("<polyline")
    # The raster output carries the legend too.
    assert fig.savefig(format="png") != plain_png


def test_figure_legend_remove_hides_it():
    fig, ax = plt.subplots()
    ax.plot([0, 1], [0, 1], label="figure-line")
    legend = fig.legend()
    assert re.search(r">\s*figure-line\s*<", fig.savefig(format="svg").decode())
    legend.remove()
    assert not re.search(r">\s*figure-line\s*<", fig.savefig(format="svg").decode())


def test_figure_legend_labels_rename_the_rows():
    fig, ax = plt.subplots()
    ax.plot([0, 1], [0, 1], label="artist-label")
    fig.legend(labels=["shown-label"])
    svg = fig.savefig(format="svg").decode()
    assert "shown-label" in svg
    assert "artist-label" not in svg


def test_figure_legend_without_labelled_artists_warns():
    fig, ax = plt.subplots()
    ax.plot([0, 1], [0, 1])
    with pytest.warns(UserWarning, match="No artists with labels found"):
        fig.legend()


def test_decode_png_rejects_decompression_bomb():

    from matplotvite import _plotting as p

    def chunk(kind, body):
        return (struct.pack(">I", len(body)) + kind + body
                + struct.pack(">I", zlib.crc32(kind + body)))

    header = chunk(b"IHDR", struct.pack(">IIBBBBB", 1, 1, 8, 0, 0, 0, 0))
    data = (p._PNG_SIGNATURE + header
            + chunk(b"IDAT", zlib.compress(b"\x00" * 10**7)) + chunk(b"IEND", b""))
    with pytest.raises(ValueError):
        p._decode_png(data)


def test_subplots_adjust_moves_the_grid_and_spacing():
    fig, axs = plt.subplots(1, 2)
    # The default grid uses Matplotlib's subplot parameters.
    assert axs[0].get_position().bounds == pytest.approx(
        (0.125, 0.11, 0.3522727272727273, 0.77))
    assert axs[1].get_position().x0 == pytest.approx(0.5477272727272727)
    assert fig.subplots_adjust(left=0.2, right=0.9, bottom=0.2, top=0.8,
                               wspace=0.3) is None
    left = axs[0].get_position().bounds
    right = axs[1].get_position().bounds
    assert left[0] == pytest.approx(0.2)
    assert left[1] == pytest.approx(0.2)
    assert left[3] == pytest.approx(0.6)
    assert right[0] + right[2] == pytest.approx(0.9)
    assert right[0] > left[0] + left[2]
    # Positional arguments follow Matplotlib's order.
    fig.subplots_adjust(0.1, 0.1, 0.95, 0.9)
    assert axs[0].get_position().bounds[0] == pytest.approx(0.1)
    assert fig.subplotpars.left == pytest.approx(0.1)
    assert fig.subplotpars.right == pytest.approx(0.95)


def test_subplot_layout_reads_the_figure_subplot_params():
    """A new figure takes its grid margins from `figure.subplot.*`."""
    old = {key: plt.rcParams[key] for key in plt.rcParams if key.startswith("figure.subplot.")}
    try:
        plt.rcdefaults()
        fig, ax = plt.subplots()
        assert ax.get_position().bounds == pytest.approx((0.125, 0.11, 0.775, 0.77))
        plt.style.use("classic")
        fig, ax = plt.subplots()
        assert ax.get_position().bounds == pytest.approx((0.125, 0.1, 0.775, 0.8))
        plt.rcdefaults()
        plt.rcParams["figure.subplot.left"] = 0.3
        plt.rcParams["figure.subplot.top"] = 0.7
        fig, ax = plt.subplots()
        assert ax.get_position().bounds == pytest.approx((0.3, 0.11, 0.6, 0.59))
        assert fig.subplotpars.left == pytest.approx(0.3)
        assert fig.subplotpars.top == pytest.approx(0.7)
    finally:
        plt.rcdefaults()
        plt.rcParams.update(old)


def test_constrained_layout_reserves_room_for_labels():
    """A constrained grid shrinks each cell by its label and title space."""
    plt.rcdefaults()
    fig, axs = plt.subplots(2, 2, layout="constrained")
    for ax in axs.flat:
        ax.plot([1, 2])
        ax.set_xlabel("x-label", fontsize=24)
        ax.set_ylabel("y-label", fontsize=24)
        ax.set_title("Title", fontsize=24)
    fig.savefig(io.BytesIO(), format="png")
    boxes = [ax.get_position().bounds for ax in axs.flat]
    # Matplotlib 3.11 draws this case at (0.1168, 0.6389, 0.3765, 0.2823).
    assert boxes[0] == pytest.approx((0.1168, 0.6389, 0.3765, 0.2823), abs=0.02)
    assert boxes[1][0] > boxes[0][0] + boxes[0][2]
    assert boxes[2][1] < boxes[0][1]
    assert len({round(box[2], 6) for box in boxes}) == 1
    assert len({round(box[3], 6) for box in boxes}) == 1
    assert boxes[0][0] + boxes[0][2] < 0.5
    assert boxes[0][1] + boxes[0][3] < 1.0
    plt.close("all")


def test_pyplot_figure_honours_the_layout_argument():
    """`plt.figure(layout=...)` keeps the engine instead of ignoring it."""
    assert plt.figure(layout="constrained").get_layout_engine().name == "constrained"
    fig = plt.figure(constrained_layout=True)
    assert fig.get_layout_engine().name == "constrained"
    assert fig.get_constrained_layout() is True
    assert plt.figure(layout="tight").get_layout_engine().name == "tight"
    fig = plt.figure()
    assert fig.get_constrained_layout() is False
    fig.set_constrained_layout(True)
    assert fig.get_layout_engine().name == "constrained"
    plt.close("all")


def test_constrained_layout_use_rcparam():
    """`figure.constrained_layout.use` turns the layout on for new figures."""
    plt.rcdefaults()
    try:
        plt.rcParams["figure.constrained_layout.use"] = True
        fig, _ = plt.subplots()
        assert fig.get_layout_engine().name == "constrained"
    finally:
        plt.rcParams["figure.constrained_layout.use"] = False
        plt.rcdefaults()
    plt.close("all")


def test_pyplot_subplots_adjust_changes_the_render():
    plt.figure(figsize=(3.2, 2.4))
    plt.plot([0.0, 1.0], [0.0, 1.0])
    before = plt.savefig(format="png")
    plt.subplots_adjust(left=0.4, bottom=0.4)
    after = plt.savefig(format="png")
    plt.close("all")
    assert before != after


def test_subplots_adjust_rejects_inverted_margins():
    fig, _ = plt.subplots()
    with pytest.raises(ValueError, match="left must be less than right"):
        fig.subplots_adjust(left=0.9, right=0.1)
    with pytest.raises(ValueError, match="bottom must be less than top"):
        fig.subplots_adjust(bottom=0.6, top=0.5)
    with pytest.raises(ValueError, match="finite"):
        fig.subplots_adjust(left=float("nan"))


def test_constrained_layout_places_a_colorbar_in_its_cell():
    """A constrained grid still packs the cells when a cell has a colorbar."""
    plt.rcdefaults()
    fig, axs = plt.subplots(1, 2, layout="constrained")
    meshes = [ax.pcolormesh(np.arange(100.0).reshape(10, 10) + 1) for ax in axs]
    for ax, mesh in zip(axs, meshes):
        fig.colorbar(mesh, ax=ax, extend="both")
    fig.savefig(io.BytesIO(), format="png")
    for ax in axs:
        box = ax.get_position()
        strip = ax._colorbar["bounds"]
        # The plot area fills its cell height, the strip sits at its right edge.
        assert box.height > 0.8
        assert strip[0] > box.x0 + box.width
        assert strip[1] == pytest.approx(box.y0)
        assert strip[3] == pytest.approx(box.height)
        assert strip[2] > 0.0
    # The two cells pack the figure instead of keeping the plain grid.
    assert axs[1].get_position().x0 - axs[0].get_position().x0 > 0.4
    plt.close("all")


def test_constrained_layout_skips_room_for_hidden_tick_labels():
    """No tick text means the layout gives that band back to the axes."""
    plt.rcdefaults()
    fig, ax = plt.subplots(layout="constrained")
    ax.plot([1, 2])
    assert ax._tick_labels_hidden() is False
    wide = ax._layout_margin_inches()

    ax.xaxis.set_major_formatter(plt.mticker.NullFormatter())
    ax.yaxis.set_major_formatter(plt.mticker.NullFormatter())
    assert ax._tick_labels_hidden() is True
    narrow = ax._layout_margin_inches()
    assert narrow[0] < wide[0]
    assert narrow[2] < wide[2]

    fig2, ax2 = plt.subplots(layout="constrained")
    ax2.plot([1, 2])
    ax2.set_xticks([])
    ax2.set_yticks([])
    assert ax2._tick_labels_hidden() is True
    plt.close("all")


def test_constrained_layout_packs_each_subfigure_grid():
    """Each subfigure keeps its own grid and colorbar inside its rectangle."""
    plt.rcdefaults()
    fig = plt.figure(layout="constrained", figsize=(8.0, 4.0))
    left, right = fig.subfigures(1, 2)
    left_axes = left.subplots(2, 2)
    for ax in left_axes.flat:
        pc = ax.pcolormesh(np.random.rand(4, 4))
    left.colorbar(pc, ax=left_axes)
    left.suptitle("Left Side")
    right.subplots(1, 1).pcolormesh(np.random.rand(4, 4))

    # The layout runs on every save; ask for the panels to place them now.
    fig._render_panels(100, False)

    left_box = left.get_position()
    right_box = right.get_position()
    for ax in fig.axes:
        box = ax.get_position()
        outer = left_box if ax in left_axes.flat else right_box
        assert box.x0 >= outer.x0 - 1e-6 and box.x0 + box.width <= outer.x0 + outer.width + 1e-6
        assert box.y0 >= outer.y0 - 1e-6 and box.y0 + box.height <= outer.y0 + outer.height + 1e-6
    # The strip of the left colorbar stays in the left subfigure too.
    strip = left_axes.flat[0]._colorbar["bounds"]
    assert strip[0] >= left_box.x0 and strip[0] + strip[2] <= left_box.x0 + left_box.width + 1e-6
    # The left grid packs its two columns instead of keeping the plain grid.
    assert left_axes[0, 1].get_position().x0 - left_axes[0, 0].get_position().x0 > 0.1
    plt.close("all")


def test_subfigure_colorbar_location_takes_a_band_below_its_group():
    """`location="bottom"` puts the bar under the axes it spans."""
    plt.rcdefaults()
    fig = plt.figure(layout="constrained", figsize=(8.0, 4.0))
    left, right = fig.subfigures(1, 2)
    left.subplots(1, 1).pcolormesh(np.random.rand(4, 4))
    axes = right.subplots(1, 3)
    for ax in axes.flat:
        pc = ax.pcolormesh(np.random.rand(4, 4))
    right.colorbar(pc, ax=axes, location="bottom")

    fig._render_panels(100, False)

    entry = axes.flat[0]._colorbar
    assert entry["orientation"] == "horizontal"
    strip = entry["bounds"]
    # The bar is wide and thin, and it sits below every axes of the group.
    assert strip[2] > strip[3]
    assert strip[2] > axes.flat[0].get_position().width
    for ax in axes.flat:
        assert ax.get_position().y0 > strip[1] + strip[3] - 1e-6
    plt.close("all")


def test_constrained_layout_fits_each_aspect_locked_cell():
    """Cells with different aspect ratios each shrink inside their own cell."""
    plt.rcdefaults()
    fig, axs = plt.subplots(1, 2, layout="constrained", figsize=(8.0, 4.0))
    # A square view box and a 2:1 view box: the grid used to fall back to the
    # plain subplot box because the two ratios did not agree.
    axs[0].imshow(np.zeros((10, 10)), cmap="gray")
    axs[1].imshow(np.zeros((5, 10)), cmap="gray")
    fig.savefig(io.BytesIO(), format="png")
    left, right = (ax.get_position() for ax in axs)
    fw, fh = fig.get_size_inches()
    for box, ratio in ((left, 1.0), (right, 0.5)):
        assert box.width * fw / (box.height * fh) == pytest.approx(1.0 / ratio, abs=0.02)
    # The cells stay apart: the first axes ends before the second one starts.
    assert left.x0 + left.width < right.x0
    # The square panel is centred in a taller cell, so it leaves a band above.
    assert left.y0 > 0.02 and left.y0 + left.height < 0.98
    plt.close("all")

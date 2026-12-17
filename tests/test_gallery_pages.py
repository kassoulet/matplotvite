"""Tests for the ruviz and plotters links and pages in the comparison galleries."""

import json

import pytest

from tools.gallery_backend import ENV_VAR, backend_label


def test_backend_label_defaults_to_ruviz_and_reads_plotters(monkeypatch):
    import matplotvite

    monkeypatch.setattr(matplotvite, "backend_name", lambda: "ruviz")
    monkeypatch.delenv(ENV_VAR, raising=False)
    assert backend_label() == "matplotvite (ruviz)"

    monkeypatch.setenv(ENV_VAR, "ruviz")
    assert backend_label() == "matplotvite (ruviz)"

    monkeypatch.setattr(matplotvite, "backend_name", lambda: "plotters")
    monkeypatch.setenv(ENV_VAR, "plotters")
    assert backend_label() == "matplotvite"

    monkeypatch.setenv(ENV_VAR, "unknown")
    with pytest.raises(ValueError):
        backend_label()


def test_backend_label_rejects_a_mismatched_build(monkeypatch):
    import matplotvite

    monkeypatch.setattr(matplotvite, "backend_name", lambda: "plotters")
    monkeypatch.setenv(ENV_VAR, "ruviz")
    with pytest.raises(RuntimeError, match=ENV_VAR):
        backend_label()

    monkeypatch.setattr(matplotvite, "backend_name", lambda: "ruviz")
    monkeypatch.setenv(ENV_VAR, "plotters")
    with pytest.raises(RuntimeError, match="plotters"):
        backend_label()

    monkeypatch.setattr(matplotvite, "backend_name", lambda: "plotters")
    monkeypatch.delenv(ENV_VAR, raising=False)
    with pytest.raises(RuntimeError, match="ruviz"):
        backend_label()


def test_harvest_gallery_checks_the_backend_before_rendering(tmp_path, monkeypatch):
    import matplotvite

    from tools.harvest_matplotlib import harvest_gallery

    monkeypatch.setattr(matplotvite, "backend_name", lambda: "plotters")
    monkeypatch.setenv(ENV_VAR, "ruviz")
    with pytest.raises(RuntimeError, match=ENV_VAR):
        harvest_gallery(tmp_path, tmp_path / "out", tmp_path / "manifest.json")
    assert not (tmp_path / "out").exists()


def test_ruviz_gallery_links_and_svg_page(tmp_path):
    from tools.pages_gallery import (
        generate_galleries_html,
        generate_svg_comparison_html,
    )

    for directory in ("visual-svg", "visual-svg-plotters"):
        gallery = tmp_path / directory
        gallery.mkdir()
        (gallery / "metrics.json").write_text(json.dumps({
            "lines": {"shape_match": True, "rms": 0.1, "mismatch_pct": 2.0},
        }), encoding="utf-8")
        (gallery / "lines.mpl.svg").write_text("<svg/>", encoding="utf-8")
        (gallery / "lines.rs.svg").write_text("<svg/>", encoding="utf-8")

    for directory in ("mpl-corpus", "mpl-corpus-plotters"):
        gallery = tmp_path / directory
        gallery.mkdir()
        (gallery / "manifest.json").write_text(
            json.dumps([{"status": "rendered"}]), encoding="utf-8")

    landing = generate_galleries_html(tmp_path)
    assert "svg-comparison.html" in landing
    assert "svg-comparison-plotters.html" in landing
    assert "Open ruviz" in landing
    assert "Open plotters" in landing
    assert "mpl-corpus-plotters/index.html" in landing

    plotters_page = generate_svg_comparison_html(
        tmp_path, "visual-svg-plotters", "matplotvite")
    assert plotters_page is not None
    assert "visual-svg-plotters/lines.rs.svg" in plotters_page
    assert "matplotvite SVG" in plotters_page


def test_galleries_page_with_only_a_plotters_manifest(tmp_path):
    from tools.pages_gallery import generate_galleries_html

    gallery = tmp_path / "mpl-corpus-plotters"
    gallery.mkdir()
    (gallery / "manifest.json").write_text(
        json.dumps([{"status": "rendered"}]), encoding="utf-8")

    landing = generate_galleries_html(tmp_path)
    assert "mpl-corpus-plotters/index.html" in landing
    assert "1 rendered" in landing
    assert "Open plotters gallery" in landing

"""The pinned Matplotlib sdist must stay identical everywhere it is fetched.

The checker compares the workflows with the gallery instructions offline, and
the refresh command is the only writer, so the drift cases below are the ones
the pair has to catch.
"""

from pathlib import Path

import pytest

from tools import check_matplotlib_sdist_pin as checker
from tools import refresh_matplotlib_sdist_pin as refresh

ROOT = Path(__file__).resolve().parents[1]
STORAGE = "ab" * 30
DIGEST = "b" * 64


def sdist_url(version: str = "3.11.2", storage: str = STORAGE) -> str:
    return (f"https://files.pythonhosted.org/packages/{storage[:2]}/{storage[2:4]}"
            f"/{storage}/matplotlib-{version}.tar.gz")


def site_text(version: str = "3.11.2", *, storage: str = STORAGE,
              digest: str = DIGEST, target: str | None = None,
              cache: str | None = None, tag: str | None = None) -> str:
    target = target or f"dist/sdist/matplotlib-{version}.tar.gz"
    lines = [
        f"          curl -fsSL -o {target} \\",
        f"            {sdist_url(version, storage)}",
        f'          echo "{digest}  {target}" | sha256sum -c -',
    ]
    if cache is not None:
        lines.insert(0, f"          key: mpl-sdist-{cache}")
    if tag is not None:
        lines += [
            f"          git clone --depth 1 --filter=blob:none --sparse -b v{tag} \\",
            "            https://github.com/matplotlib/matplotlib dist/mpl-src",
        ]
    return "\n".join(lines) + "\n"


def run(monkeypatch, tmp_path: Path, sites: dict[str, str]):
    """Point the checker at a temporary tree and run it."""
    paths = []
    for name, text in sites.items():
        path = tmp_path / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        paths.append(path)
    monkeypatch.setattr(checker, "ROOT", tmp_path)
    monkeypatch.setattr(checker, "PIN_SITES", paths)
    return checker.check()


def test_agreeing_sites_report_the_single_pin(monkeypatch, tmp_path):
    text = site_text(cache="3.11.2", tag="3.11.2")
    problems, pin = run(monkeypatch, tmp_path, {
        "ci.yml": text,
        "pages.yml": text,
        "tests/test_gallery_smoke.py": text,
    })
    assert problems == []
    assert pin == ("matplotlib-3.11.2.tar.gz", DIGEST)


def test_version_drift_between_sites_is_reported(monkeypatch, tmp_path):
    problems, pin = run(monkeypatch, tmp_path, {
        "ci.yml": site_text(),
        "pages.yml": site_text("3.12.0"),
    })
    assert pin is None
    assert any("versions differ" in problem for problem in problems)


def test_url_drift_at_the_same_version_is_reported(monkeypatch, tmp_path):
    problems, pin = run(monkeypatch, tmp_path, {
        "ci.yml": site_text(),
        # A second storage path, as a re-uploaded file would have.
        "pages.yml": site_text(storage="cd" * 30),
    })
    assert pin is None
    assert any("URLs differ" in problem for problem in problems)


def test_hash_drift_is_reported(monkeypatch, tmp_path):
    problems, pin = run(monkeypatch, tmp_path, {
        "ci.yml": site_text(),
        "pages.yml": site_text(digest="c" * 64),
    })
    assert pin is None
    assert any("SHA-256 values differ" in problem for problem in problems)


def test_a_missing_sha256sum_check_is_reported(monkeypatch, tmp_path):
    text = site_text().split("echo")[0]
    problems, _ = run(monkeypatch, tmp_path, {"ci.yml": text})
    assert any("has no sha256sum check" in problem for problem in problems)


def test_a_sha256sum_check_without_a_url_is_reported(monkeypatch, tmp_path):
    text = next(line for line in site_text().splitlines() if line.startswith("          echo"))
    problems, _ = run(monkeypatch, tmp_path, {"ci.yml": text + "\n"})
    assert any("sha256sum check has no pinned Matplotlib sdist" in problem
               for problem in problems)


def test_a_sha256sum_target_without_its_url_is_reported(monkeypatch, tmp_path):
    text = site_text() + (
        f'          echo "{DIGEST}  dist/sdist/matplotlib-3.9.0.tar.gz" '
        "| sha256sum -c -\n")
    problems, _ = run(monkeypatch, tmp_path, {"ci.yml": text})
    assert any("matplotlib-3.9.0.tar.gz has no pinned URL" in problem
               for problem in problems)


def test_two_sha256sum_lines_for_one_url_are_reported(monkeypatch, tmp_path):
    text = site_text() + (
        f'          echo "{DIGEST}  dist/sdist/matplotlib-3.11.2.tar.gz" '
        "| sha256sum -c -\n")
    problems, _ = run(monkeypatch, tmp_path, {"ci.yml": text})
    assert any("needs exactly one sha256sum line, found 2" in problem
               for problem in problems)


def test_a_missing_pin_site_is_reported(monkeypatch, tmp_path):
    (tmp_path / "ci.yml").write_text(site_text(), encoding="utf-8")
    monkeypatch.setattr(checker, "ROOT", tmp_path)
    monkeypatch.setattr(checker, "PIN_SITES", [tmp_path / "ci.yml", tmp_path / "gone.yml"])
    problems, _ = checker.check()
    assert any("pinned sdist site is missing" in problem for problem in problems)


def test_no_fetch_at_all_is_reported(monkeypatch, tmp_path):
    problems, pin = run(monkeypatch, tmp_path, {"ci.yml": "steps: []\n"})
    assert pin is None
    assert "no pinned Matplotlib sdist fetch found" in problems


def test_a_stale_cache_key_is_reported(monkeypatch, tmp_path):
    problems, _ = run(monkeypatch, tmp_path, {
        "ci.yml": site_text(cache="3.10.0"),
    })
    assert any("cache key names matplotlib 3.10.0" in problem for problem in problems)


def test_a_stale_checkout_tag_is_reported(monkeypatch, tmp_path):
    problems, _ = run(monkeypatch, tmp_path, {
        "pages.yml": site_text(tag="3.10.0"),
    })
    assert any("checkout tag names matplotlib 3.10.0" in problem for problem in problems)


def test_a_stale_local_sdist_path_is_reported(monkeypatch, tmp_path):
    text = site_text().replace(
        "-o dist/sdist/matplotlib-3.11.2.tar.gz",
        "-o dist/sdist/matplotlib-3.10.0.tar.gz")
    problems, _ = run(monkeypatch, tmp_path, {"ci.yml": text})
    assert any("sdist path names matplotlib 3.10.0" in problem for problem in problems)


def test_main_reports_success_and_usage(monkeypatch, tmp_path, capsys):
    run(monkeypatch, tmp_path, {"ci.yml": site_text()})
    assert checker.main([]) == 0
    assert "matplotlib sdist pin" in capsys.readouterr().out
    assert checker.main(["--extra"]) == 2


def test_main_fails_on_drift(monkeypatch, tmp_path, capsys):
    run(monkeypatch, tmp_path, {
        "ci.yml": site_text(),
        "pages.yml": site_text("3.12.0"),
    })
    assert checker.main([]) == 1
    assert "error:" in capsys.readouterr().err


def test_the_repository_pins_agree():
    problems, pin = checker.check()
    assert problems == []
    assert pin is not None
    assert pin[0].startswith("matplotlib-") and pin[0].endswith(".tar.gz")
    assert len(pin[1]) == 64


def test_rewrite_bumps_every_versioned_name():
    text = site_text(cache="3.11.2", tag="3.11.2")
    updated = refresh.rewrite(
        text, olds={"3.11.2"}, version="3.12.0",
        url=sdist_url("3.12.0", "cd" * 30), digest="c" * 64)
    assert sdist_url("3.12.0", "cd" * 30) in updated
    assert "3.11.2" not in updated
    assert f"{'c' * 64}  dist/sdist/matplotlib-3.12.0.tar.gz" in updated
    assert "key: mpl-sdist-3.12.0" in updated
    assert "-b v3.12.0" in updated


def test_rewrite_is_idempotent_for_the_current_pin():
    text = site_text(cache="3.11.2", tag="3.11.2")
    assert refresh.rewrite(text, olds={"3.11.2"}, version="3.11.2",
                           url=sdist_url(), digest=DIGEST) == text


def test_rewritten_sites_pass_the_checker(monkeypatch, tmp_path):
    sites = {"ci.yml": site_text(cache="3.11.2"),
             "pages.yml": site_text(cache="3.11.2")}
    paths = []
    for name, text in sites.items():
        path = tmp_path / name
        path.write_text(refresh.rewrite(
            text, olds={"3.11.2"}, version="3.12.0",
            url=sdist_url("3.12.0"), digest="d" * 64), encoding="utf-8")
        paths.append(path)
    monkeypatch.setattr(checker, "ROOT", tmp_path)
    monkeypatch.setattr(checker, "PIN_SITES", paths)
    problems, pin = checker.check()
    assert problems == []
    assert pin == ("matplotlib-3.12.0.tar.gz", "d" * 64)


def test_file_versions_reads_urls_and_versioned_names():
    assert refresh.file_versions(site_text(cache="3.11.2", tag="3.11.2")) == {"3.11.2"}


def test_pick_sdist_uses_the_source_distribution():
    data = {"urls": [
        {"packagetype": "bdist_wheel", "url": "https://example.invalid/w.whl",
         "digests": {"sha256": "e" * 64}},
        {"packagetype": "sdist", "url": sdist_url(), "digests": {"sha256": DIGEST}},
    ]}
    assert refresh.pick_sdist(data, "3.11.2") == (sdist_url(), DIGEST)


def test_pick_sdist_rejects_a_release_without_one():
    with pytest.raises(SystemExit, match="no sdist"):
        refresh.pick_sdist({"urls": []}, "3.11.2")


def test_refresh_main_rewrites_every_site(monkeypatch, tmp_path):
    paths = []
    for name in ("ci.yml", "pages.yml", "tests/test_gallery_smoke.py"):
        path = tmp_path / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(site_text(cache="3.11.2", tag="3.11.2"), encoding="utf-8")
        paths.append(path)
    monkeypatch.setattr(refresh, "ROOT", tmp_path)
    monkeypatch.setattr(refresh, "PIN_SITES", paths)
    monkeypatch.setattr(checker, "ROOT", tmp_path)
    monkeypatch.setattr(checker, "PIN_SITES", paths)
    monkeypatch.setattr(refresh, "sdist_from_pypi",
                        lambda version: (sdist_url(version), "d" * 64))

    assert refresh.main(["--version", "3.12.0"]) == 0
    for path in paths:
        text = path.read_text(encoding="utf-8")
        assert sdist_url("3.12.0") in text and "3.11.2" not in text
    assert checker.check() == ([], ("matplotlib-3.12.0.tar.gz", "d" * 64))


def test_refresh_main_refuses_to_guess_between_disagreeing_sites(
        monkeypatch, tmp_path, capsys):
    paths = []
    for name, version in (("ci.yml", "3.11.2"), ("pages.yml", "3.12.0")):
        path = tmp_path / name
        path.write_text(site_text(version), encoding="utf-8")
        paths.append(path)
    monkeypatch.setattr(refresh, "ROOT", tmp_path)
    monkeypatch.setattr(refresh, "PIN_SITES", paths)
    monkeypatch.setattr(refresh, "sdist_from_pypi",
                        lambda version: pytest.fail("unexpected PyPI lookup"))

    assert refresh.main([]) == 1
    assert "disagree" in capsys.readouterr().err
    assert refresh.main(["--version", "9.9"]) == 1
    assert "not an X.Y.Z release" in capsys.readouterr().err

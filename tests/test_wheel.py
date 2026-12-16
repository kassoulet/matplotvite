"""Smoke tests for an installed wheel, run after `uv pip install dist/*.whl`."""

import importlib
import io
from importlib import metadata
from pathlib import Path

import matplotvite as plt
import numpy as np
import pytest
from matplotvite import _core
from packaging.version import Version


def _extension_path() -> Path:
    return Path(_core.__file__)


def _distribution() -> str:
    # Both distributions install the same package, with different names.
    for name in ("matplotvite", "matplotvite-ruviz"):
        try:
            metadata.version(name)
        except metadata.PackageNotFoundError:
            continue
        return name
    raise AssertionError("missing matplotvite distribution metadata")


def test_package_exposes_its_version():
    # Cargo.toml is the only source. Wheel metadata normalises a Cargo
    # pre-release such as 0.6.1-dev to 0.6.1.dev0, so compare PEP 440 values.
    assert Version(plt.__version__) == Version(metadata.version(_distribution()))


def test_installed_backend_matches_distribution():
    # The ruviz wheel is a separate distribution name but exposes the same
    # matplotvite package, so its backend must report ruviz.
    if _distribution() == "matplotvite-ruviz":
        assert plt.backend_name() == "ruviz"


def test_compiled_extension_is_installed():
    path = _extension_path()
    assert path.is_file(), f"compiled extension missing: {path}"
    assert path.stat().st_size > 0
    assert path.suffix in {".so", ".pyd"}, f"unexpected extension: {path}"


def test_type_marker_and_stub_are_installed():
    package = _extension_path().parent
    assert (package / "py.typed").is_file()
    assert (package / "__init__.pyi").is_file()


def test_toolkit_shim_is_scoped_inside_matplotvite():
    package = Path(plt.__file__).parent
    assert (package / "mpl_toolkits/axes_grid1/inset_locator.py").is_file()
    # Editable installs only expose their dist-info here, not the wheel's file
    # list; the wheel-test job checks this half against a real install.
    files = [str(path) for path in metadata.files(_distribution())]
    if "matplotvite/__init__.py" in files:
        assert not any(path.startswith("mpl_toolkits/") for path in files)


def test_only_project_licences_are_installed():
    # The font licences ship in the sdist next to the fonts, but they are not
    # project licences, so the wheel installs only the MIT and Apache-2.0 texts.
    files = [str(path) for path in metadata.files(_distribution())]
    if "matplotvite/__init__.py" not in files:
        pytest.skip("editable installs do not expose the wheel's licence list")
    assert any(path.endswith("LICENSE-MIT") for path in files)
    assert any(path.endswith("LICENSE-APACHE") for path in files)
    assert not any(path.endswith("LICENSE_DEJAVU.txt") for path in files)
    assert not any(path.endswith("LICENSE_GEIST_OFL.txt") for path in files)


def test_matplotlib_toolkit_namespace_is_not_shadowed():
    # Matplotlib is not a wheel-test dependency, so only check coexistence
    # when it is already installed.
    pytest.importorskip("matplotlib")
    mplot3d = importlib.import_module("mpl_toolkits.mplot3d")
    assert mplot3d.__file__


def test_installed_wheel_renders_every_format():
    plt.figure((3, 2), dpi=100)
    try:
        plt.plot(np.arange(10), np.arange(10) ** 2, label="square")
        plt.title("wheel")
        plt.legend()

        png = plt.savefig(format="png")
        assert png[:8] == b"\x89PNG\r\n\x1a\n"
        assert int.from_bytes(png[16:20], "big") == 300
        assert int.from_bytes(png[20:24], "big") == 200

        svg = plt.savefig(format="svg")
        assert svg.startswith(b"<svg") and b"</svg>" in svg

        pdf = plt.savefig(format="pdf")
        assert pdf.startswith(b"%PDF-") and len(pdf) > 1000

        buffer = io.BytesIO()
        plt.savefig(buffer, format="png")
        assert buffer.getvalue() == png
    finally:
        plt.close()

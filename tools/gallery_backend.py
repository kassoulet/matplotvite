"""Backend label for the generated comparison galleries.

The Python extension contains one rendering backend per build. The default
build uses ruviz; set `MATPLOTVITE_GALLERY_BACKEND=plotters` when running the
gallery tools against a plotters build so the HTML names that backend.
The tools fail when the requested backend does not match the built extension.
"""

from __future__ import annotations

import os

import matplotvite

ENV_VAR = "MATPLOTVITE_GALLERY_BACKEND"


def expected_backend() -> str:
    """Return the backend requested by the environment, defaulting to ruviz."""
    value = os.environ.get(ENV_VAR, "").strip().lower()
    if value in {"", "ruviz"}:
        return "ruviz"
    if value == "plotters":
        return "plotters"
    raise ValueError(f"{ENV_VAR} must be 'plotters' or 'ruviz', not {value!r}")


def check_backend() -> str:
    """Fail when the built extension does not match MATPLOTVITE_GALLERY_BACKEND."""
    expected = expected_backend()
    actual = matplotvite.backend_name()
    if actual != expected:
        raise RuntimeError(
            f"{ENV_VAR} expects the {expected} backend, but "
            f"matplotvite.backend_name() returns {actual!r}. Use a {expected} "
            f"build or set {ENV_VAR} to match the build."
        )
    return actual


def backend_label() -> str:
    """Return the matplotvite column label for the active gallery backend."""
    if check_backend() == "ruviz":
        return "matplotvite (ruviz)"
    return "matplotvite"

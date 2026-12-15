"""Backend label for the generated comparison galleries.

The Python extension contains one rendering backend per build. Set
`MATPLOTVITE_GALLERY_BACKEND=ruviz` when running the gallery tools against a
ruviz build so the HTML names that backend; the default stays plotters.
"""

from __future__ import annotations

import os

ENV_VAR = "MATPLOTVITE_GALLERY_BACKEND"


def backend_label() -> str:
    """Return the matplotvite column label for the active gallery backend."""
    value = os.environ.get(ENV_VAR, "").strip().lower()
    if value in {"", "plotters"}:
        return "matplotvite"
    if value == "ruviz":
        return "matplotvite (ruviz)"
    raise ValueError(f"{ENV_VAR} must be 'plotters' or 'ruviz', not {value!r}")

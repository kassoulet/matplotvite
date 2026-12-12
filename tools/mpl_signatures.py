#!/usr/bin/env python3
"""Keep matplotvite's call signatures conformant with Matplotlib's.

Matplotvite is meant to be a drop-in replacement, so every function and method
it shares with Matplotlib must accept the same calls: the same positional
parameters in the same order, the same keyword names and the same defaults.

`tests/matplotlib_signatures.json` is a snapshot of the pinned Matplotlib
release's signatures for every name both libraries expose: pyplot functions,
`Axes` and `Figure` methods, and the classes matplotvite re-exports. The
conformance test compares matplotvite against that snapshot, so it runs without
Matplotlib installed. `tests/matplotlib_conformance_baseline.json` lists the
differences that are known and not fixed yet; the test fails on any difference
missing from it, and on any entry that no longer occurs, so the list only
shrinks.

    python tools/mpl_signatures.py --write      # refresh the snapshot (needs matplotlib)
    python tools/mpl_signatures.py --check      # report differences
    python tools/mpl_signatures.py --baseline   # rewrite the known-differences list
"""
from __future__ import annotations

import argparse
import importlib
import inspect
import json
import pathlib
import sys
from collections.abc import Iterator
from typing import Any, Callable

ROOT = pathlib.Path(__file__).resolve().parent.parent
SNAPSHOT = ROOT / "tests" / "matplotlib_signatures.json"
BASELINE = ROOT / "tests" / "matplotlib_conformance_baseline.json"

# Modules searched, in order, for a Matplotlib class matching an exported
# matplotvite class name.
CLASS_MODULES = (
    "matplotlib.lines", "matplotlib.patches", "matplotlib.text",
    "matplotlib.collections", "matplotlib.image", "matplotlib.legend",
    "matplotlib.colors", "matplotlib.ticker", "matplotlib.gridspec",
    "matplotlib.colorbar", "matplotlib.axis", "matplotlib.spines",
    "matplotlib.cm", "matplotlib.container", "matplotlib.offsetbox",
    "matplotlib.markers", "matplotlib.scale", "matplotlib.dates",
    "matplotlib.quiver", "matplotlib.contour", "matplotlib.table",
    "matplotlib.transforms", "matplotlib.widgets", "matplotlib.sankey",
    "matplotlib.tri", "matplotlib.font_manager", "matplotlib.path",
    "matplotlib.textpath", "matplotlib.artist", "matplotlib.patheffects",
)

# pyplot swaps these for the active backend's versions once one loads, so their
# signatures depend on what ran before.
BACKEND_DEPENDENT = frozenset({"plt.show", "plt.draw_if_interactive"})

_P = inspect.Parameter
_KINDS = {
    _P.POSITIONAL_ONLY: "positional-only",
    _P.POSITIONAL_OR_KEYWORD: "positional",
    _P.VAR_POSITIONAL: "*args",
    _P.KEYWORD_ONLY: "keyword-only",
    _P.VAR_KEYWORD: "**kwargs",
}
_LITERALS = (type(None), bool, int, float, str)
OPAQUE = "<object>"  # a default that is not a plain literal: not compared


def _default(value: Any) -> Any:
    if isinstance(value, _LITERALS):
        return value
    if isinstance(value, tuple) and all(isinstance(v, _LITERALS) for v in value):
        return list(value)
    return OPAQUE


Entry = tuple[Callable[..., Any], bool]  # a callable, and whether it is a method


def describe(entry: Entry) -> list[dict[str, Any]] | None:
    """The parameters a caller passes (a method's own first one left out)."""
    function, is_method = entry
    try:
        signature = inspect.signature(function)
    except (TypeError, ValueError):
        return None
    params = []
    for index, param in enumerate(signature.parameters.values()):
        # Methods drop their instance parameter, whatever it is called:
        # Matplotlib binds some module functions, whose first one is `axes`.
        if index == 0 and is_method:
            continue
        record: dict[str, Any] = {"name": param.name, "kind": _KINDS[param.kind]}
        if param.default is not _P.empty:
            record["default"] = _default(param.default)
        params.append(record)
    return params


# -- the shared surface --------------------------------------------------------


def _is_property(cls: type, name: str) -> bool:
    try:
        return isinstance(inspect.getattr_static(cls, name), property)
    except AttributeError:
        return True


def _methods(cls: type) -> Iterator[tuple[str, Entry]]:
    for name in sorted(dir(cls)):
        if (name == "__init__" or not name.startswith("_")) and not _is_property(cls, name):
            attr = getattr(cls, name, None)
            if callable(attr) and not inspect.isclass(attr):
                raw = inspect.getattr_static(cls, name)
                # Static methods take no instance and class methods come bound.
                yield name, (attr, not isinstance(raw, (staticmethod, classmethod)))


def matplotvite_surface() -> dict[str, Entry]:
    """Every public matplotvite callable, keyed as `plt.x`, `Axes.x`, `Class.x`."""
    import matplotvite as mv

    surface: dict[str, Entry] = {}
    for name in sorted(dir(mv)):
        obj = getattr(mv, name, None)
        if not name.startswith("_") and callable(obj) and not inspect.isclass(obj):
            surface[f"plt.{name}"] = (obj, False)
    fig, ax = mv.subplots()
    classes = {"Axes": type(ax), "Figure": type(fig)}
    for name in sorted(dir(mv)):
        obj = getattr(mv, name, None)
        if inspect.isclass(obj) and not name.startswith("_") and name not in classes:
            classes[name] = obj
    mv.close(fig)
    for label, cls in classes.items():
        for method, entry in _methods(cls):
            surface[f"{label}.{method}"] = entry
    return surface


def matplotlib_surface() -> tuple[dict[str, Entry], dict[str, str]]:
    """Matplotlib's callables for the same keys, and the class each label maps to."""
    import matplotlib

    matplotlib.use("Agg")
    import matplotlib.pyplot as mpl
    import matplotvite as mv
    from matplotlib.axes import Axes
    from matplotlib.figure import Figure

    classes: dict[str, type] = {"Axes": Axes, "Figure": Figure}
    for name in sorted(dir(mv)):
        if name in classes or name.startswith("_") or not inspect.isclass(getattr(mv, name)):
            continue
        for module in CLASS_MODULES:
            candidate = getattr(importlib.import_module(module), name, None)
            if inspect.isclass(candidate):
                classes[name] = candidate
                break
    surface: dict[str, Entry] = {}
    for name in dir(mpl):
        obj = getattr(mpl, name)
        if not name.startswith("_") and inspect.isfunction(obj):
            surface[f"plt.{name}"] = (obj, False)
    for label, cls in classes.items():
        for method, entry in _methods(cls):
            surface[f"{label}.{method}"] = entry
    origins = {label: f"{cls.__module__}.{cls.__qualname__}" for label, cls in classes.items()}
    return surface, origins


def build_snapshot() -> dict[str, Any]:
    import matplotlib

    ours = matplotvite_surface()
    theirs, origins = matplotlib_surface()
    signatures = {}
    for key in sorted((set(ours) & set(theirs)) - BACKEND_DEPENDENT):
        described = describe(theirs[key])
        if described is not None:
            signatures[key] = described
    used = {key.split(".", 1)[0] for key in signatures}
    return {
        "matplotlib": matplotlib.__version__,
        # The snapshot also records Python's own signatures for the classes
        # that subclass `str` (the style enums), so it is only valid on the
        # Python that wrote it.
        "python": f"{sys.version_info.major}.{sys.version_info.minor}",
        "classes": {k: v for k, v in sorted(origins.items()) if k in used},
        "signatures": signatures,
    }


# -- comparison ----------------------------------------------------------------


def _positional(params: list[dict[str, Any]]) -> list[str]:
    return [p["name"] for p in params if p["kind"] in ("positional-only", "positional")]


def _has(params: list[dict[str, Any]], kind: str) -> bool:
    return any(p["kind"] == kind for p in params)


def compare(key: str, theirs: list[dict[str, Any]], ours: list[dict[str, Any]]) -> list[str]:
    """The ways `ours` accepts different calls than `theirs`, one line each."""
    named = [p for p in ours if p["kind"] not in ("*args", "**kwargs")]
    if not named and _has(ours, "*args") and _has(ours, "**kwargs"):
        return []  # a pure pass-through accepts every call
    problems = []
    ours_by_name = {p["name"]: p for p in ours}
    theirs_names = {p["name"] for p in theirs}
    their_pos, our_pos = _positional(theirs), _positional(ours)
    # Positional parameters must line up one for one, or a positional call
    # binds its arguments to different parameters.
    for index, name in enumerate(their_pos):
        if index >= len(our_pos):
            if not _has(ours, "*args"):
                problems.append(f"positional parameter {index + 1} {name!r} is not positional")
            break
        if our_pos[index] != name:
            problems.append(
                f"positional parameter {index + 1} is {our_pos[index]!r}, Matplotlib's is {name!r}")
            break
    if len(our_pos) > len(their_pos) and not _has(theirs, "*args"):
        extra = our_pos[len(their_pos):]
        problems.append(f"extra positional parameters {extra}")
    # Every Matplotlib keyword must be accepted, by name or through **kwargs.
    for param in theirs:
        if param["kind"] in ("*args", "**kwargs", "positional-only"):
            continue
        name = param["name"]
        mine = ours_by_name.get(name)
        if mine is None:
            if not _has(ours, "**kwargs"):
                problems.append(f"does not accept {name!r}")
            continue
        if "default" in param and "default" not in mine and mine["kind"] not in ("*args", "**kwargs"):
            problems.append(f"{name!r} is required, Matplotlib defaults it")
        elif "default" in param and "default" in mine:
            a, b = param["default"], mine["default"]
            if OPAQUE not in (a, b) and (a != b or type(a) is not type(b)) and not (
                    isinstance(a, (int, float)) and not isinstance(a, bool)
                    and isinstance(b, (int, float)) and not isinstance(b, bool) and a == b):
                problems.append(f"{name!r} defaults to {b!r}, Matplotlib's is {a!r}")
    # Names Matplotlib does not know raise TypeError there.
    if not _has(theirs, "**kwargs"):
        problems.extend(f"accepts {param['name']!r}, which Matplotlib does not"
                        for param in named if param["name"] not in theirs_names)
    return [f"{key}: {problem}" for problem in problems]


def differences(snapshot: dict[str, Any]) -> list[str]:
    ours = matplotvite_surface()
    found = []
    for key, theirs in snapshot["signatures"].items():
        function = ours.get(key)
        # A name no longer exported is the API surface tests' concern.
        described = None if function is None else describe(function)
        if described is not None:
            found.extend(compare(key, theirs, described))
    return sorted(found)


def load(path: pathlib.Path) -> Any:
    return json.loads(path.read_text(encoding="utf-8"))


def dump(path: pathlib.Path, data: Any) -> None:
    """Write JSON with one list item or mapping entry per line, for readable diffs."""
    if isinstance(data, list):
        body = ",\n".join(f" {json.dumps(item)}" for item in data)
        text = f"[\n{body}\n]" if data else "[]"
    else:
        def block(value: Any) -> str:
            if not isinstance(value, dict):
                return json.dumps(value)
            rows = ",\n".join(f"  {json.dumps(k)}: {json.dumps(v, sort_keys=True)}"
                               for k, v in sorted(value.items()))
            return "{\n" + rows + "\n }"
        text = "{\n" + ",\n".join(f" {json.dumps(k)}: {block(v)}"
                                   for k, v in sorted(data.items())) + "\n}"
    path.write_text(text + "\n", encoding="utf-8")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--write", action="store_true", help="refresh the snapshot from Matplotlib")
    group.add_argument("--check", action="store_true", help="list the differences")
    group.add_argument("--baseline", action="store_true", help="record the current differences as known")
    args = parser.parse_args(argv)
    if args.write:
        snapshot = build_snapshot()
        dump(SNAPSHOT, snapshot)
        print(f"wrote {len(snapshot['signatures'])} signatures from Matplotlib "
              f"{snapshot['matplotlib']} to {SNAPSHOT.relative_to(ROOT)}")
        return 0
    found = differences(load(SNAPSHOT))
    if args.baseline:
        dump(BASELINE, found)
        print(f"recorded {len(found)} known differences in {BASELINE.relative_to(ROOT)}")
        return 0
    known = set(load(BASELINE)) if BASELINE.exists() else set()
    for line in found:
        print(("  known " if line in known else "  NEW   ") + line)
    new = [line for line in found if line not in known]
    print(f"{len(found)} differences, {len(new)} not in the baseline")
    return 1 if new else 0


if __name__ == "__main__":
    sys.exit(main())

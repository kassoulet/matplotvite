#!/usr/bin/env python3
"""Refresh the pinned Matplotlib sdist URL, SHA-256 and version references.

The workflows and the gallery instructions all fetch the same Matplotlib source
distribution, so a version bump has to touch every copy at once. This command
resolves the official URL and digest from PyPI, rewrites the pin sites and
leaves `python tools/check_matplotlib_sdist_pin.py` to confirm the result.

Run with no argument to re-resolve the version already pinned, or pass
`--version X.Y.Z` to bump it. This is the one Matplotlib tool that needs
network access; the checker stays offline.
"""
from __future__ import annotations

import argparse
import json
import re
import sys
import urllib.error
import urllib.request
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from tools.check_matplotlib_sdist_pin import (
    HASH_RE,
    NAME_VERSION_RE,
    PIN_SITES,
    ROOT,
    URL_RE,
    check,
    version_refs,
)

PYPI_JSON = "https://pypi.org/pypi/matplotlib/{version}/json"
VERSION_RE = re.compile(r"^\d+\.\d+\.\d+$")
VERSIONED_NAMES = ("matplotlib-{}", "-b v{}", "mpl-sdist-{}", "mpl-src-{}")


def sdist_version(name: str) -> str | None:
    """The version in a `matplotlib-X.Y.Z.tar.gz` file name, if it is one."""
    match = NAME_VERSION_RE.match(name)
    return match.group(1) if match is not None else None


def file_versions(text: str) -> set[str]:
    """Every Matplotlib version the pin sites of one file refer to."""
    versions = {
        version
        for version in (sdist_version(match.group(1)) for match in URL_RE.finditer(text))
        if version is not None
    }
    versions.update(version for _, version, _ in version_refs(text))
    return versions


def pick_sdist(data: dict, version: str) -> tuple[str, str]:
    """The (url, sha256) PyPI publishes for the Matplotlib sdist."""
    for entry in data.get("urls", []):
        if entry.get("packagetype") == "sdist":
            return entry["url"], entry["digests"]["sha256"]
    raise SystemExit(f"PyPI lists no sdist for matplotlib {version}")


def sdist_from_pypi(version: str) -> tuple[str, str]:
    """Ask PyPI for the immutable URL and digest of a Matplotlib release."""
    url = PYPI_JSON.format(version=version)
    try:
        # A fixed https endpoint built from a validated version.
        with urllib.request.urlopen(url, timeout=30) as response:  # noqa: S310  # nosec B310
            data = json.load(response)
    except (OSError, json.JSONDecodeError) as exc:
        raise SystemExit(f"could not read {url}: {exc}") from exc
    return pick_sdist(data, version)


def rewrite(text: str, *, olds: set[str], version: str, url: str,
            digest: str) -> str:
    """Point every sdist URL, digest and versioned name at one pin."""
    text = URL_RE.sub(url, text)
    text = HASH_RE.sub(
        lambda match: match.group(0).replace(match.group(1), digest, 1), text)
    for old in sorted(olds - {version}, reverse=True):
        for name in VERSIONED_NAMES:
            text = text.replace(name.format(old), name.format(version))
    return text


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--version",
        help="Matplotlib version to pin (default: the version already pinned)")
    args = parser.parse_args(argv)

    missing = [path for path in PIN_SITES if not path.exists()]
    if missing:
        for path in missing:
            print(f"error: {path} is missing", file=sys.stderr)
        return 1

    texts = {path: path.read_text(encoding="utf-8") for path in PIN_SITES}
    current = {version for text in texts.values() for version in file_versions(text)}
    version = args.version or (current.pop() if len(current) == 1 else None)
    if version is None:
        print("error: the pinned sites disagree on the Matplotlib version; "
              "run the checker or pass --version explicitly", file=sys.stderr)
        return 1
    if VERSION_RE.match(version) is None:
        print(f"error: {version!r} is not an X.Y.Z release", file=sys.stderr)
        return 1

    url, digest = sdist_from_pypi(version)
    for path, text in texts.items():
        updated = rewrite(text, olds=file_versions(text), version=version,
                          url=url, digest=digest)
        if updated != text:
            path.write_text(updated, encoding="utf-8")
            print(f"updated {path.relative_to(ROOT)}")

    problems, pin = check()
    for problem in problems:
        print(f"error: {problem}", file=sys.stderr)
    if problems:
        return 1
    if pin is None:
        print("error: no agreed Matplotlib sdist pin found", file=sys.stderr)
        return 1
    name, sha256 = pin
    print(f"matplotlib sdist pin: every fetch uses {name} with {sha256[:12]}...")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))

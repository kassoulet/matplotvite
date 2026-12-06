#!/usr/bin/env python3
"""Check that every Matplotlib sdist fetch agrees on its URL and SHA-256.

The galleries workflow, the Pages build and the gallery test instructions
download the pinned Matplotlib source distribution directly, then verify it
against a hard-coded digest. A bump that updates one copy but not the others
fails at download time in a job that is easy to miss, so this check compares
every occurrence offline. It also keeps the Matplotlib version in the workflow
cache keys, in the sparse-checkout tag of the example harvester and in the
local sdist file names in step with the sdist, since a stale key, tag or path
would silently reuse or extract a checkout of the wrong release.

Run with no arguments from the repository root. Refresh a bump with
`python tools/refresh_matplotlib_sdist_pin.py [--version X.Y.Z]`.
"""
from __future__ import annotations

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
PIN_SITES = [
    ROOT / "tests" / "test_gallery_smoke.py",
    *sorted((ROOT / ".github" / "workflows").glob("*.yml")),
]

URL_RE = re.compile(
    r"https://files\.pythonhosted\.org/packages/"
    r"[0-9a-f]{2}/[0-9a-f]{2}/[0-9a-f]+/"
    r"(matplotlib-\d+\.\d+\.\d+\.tar\.gz)"
)
HASH_RE = re.compile(
    r'echo "([0-9a-f]{64})  ([^"\s]+)"\s*\|\s*sha256sum -c -'
)
NAME_VERSION_RE = re.compile(r"^matplotlib-(\d+\.\d+\.\d+)\.tar\.gz$")
CACHE_KEY_RE = re.compile(r"\bkey:\s*mpl-(?:sdist|src)-(\d+\.\d+\.\d+)\b")
CLONE_TAG_RE = re.compile(
    r"-b\s+v(\d+\.\d+\.\d+)\s*\\*\s*\n\s*"
    r"https://github\.com/matplotlib/matplotlib"
)
SDIST_PATH_RE = re.compile(r"[\w/.-]*/sdist/matplotlib-(\d+\.\d+\.\d+)\.tar\.gz")


def _line(text: str, offset: int) -> int:
    return text.count("\n", 0, offset) + 1


def scan(text: str) -> tuple[list[tuple[str, str, int]], list[tuple[str, str, int]]]:
    """The (filename, url, line) and (digest, target name, line) entries."""
    urls = [
        (match.group(1), match.group(0), _line(text, match.start()))
        for match in URL_RE.finditer(text)
    ]
    hashes = [
        (match.group(1), pathlib.Path(match.group(2)).name,
         _line(text, match.start()))
        for match in HASH_RE.finditer(text)
    ]
    return urls, hashes


def version_refs(text: str) -> list[tuple[str, str, int]]:
    """The (kind, version, line) cache keys, tags and local sdist paths."""
    refs = [
        ("cache key", match.group(1), _line(text, match.start()))
        for match in CACHE_KEY_RE.finditer(text)
    ]
    refs += [
        ("checkout tag", match.group(1), _line(text, match.start()))
        for match in CLONE_TAG_RE.finditer(text)
    ]
    refs += [
        ("sdist path", match.group(1), _line(text, match.start()))
        for match in SDIST_PATH_RE.finditer(text)
    ]
    return refs


def check() -> tuple[list[str], tuple[str, str] | None]:
    """Problems found in the pin sites, and the single agreed pin if any."""
    problems: list[str] = []
    urls: dict[str, set[str]] = {}
    digests: dict[str, set[str]] = {}
    refs: list[tuple[str, str, str, int]] = []
    fetches = 0

    for path in PIN_SITES:
        if not path.exists():
            problems.append(f"{path}: pinned sdist site is missing")
            continue
        rel = path.relative_to(ROOT)
        text = path.read_text(encoding="utf-8")
        file_urls, file_hashes = scan(text)
        names = {name for name, _, _ in file_urls}

        if file_urls and not file_hashes:
            problems.append(f"{rel}: pinned Matplotlib sdist has no sha256sum check")
        if file_hashes and not file_urls:
            problems.append(f"{rel}: sha256sum check has no pinned Matplotlib sdist")

        for name, url, line in file_urls:
            fetches += 1
            urls.setdefault(name, set()).add(url)
            matches = [digest for digest, target, _ in file_hashes if target == name]
            if len(matches) != 1:
                problems.append(
                    f"{rel}:{line}: {name} needs exactly one sha256sum line, "
                    f"found {len(matches)}")
        for digest, target, line in file_hashes:
            if target not in names:
                problems.append(
                    f"{rel}:{line}: sha256sum target {target} has no pinned URL")
            else:
                digests.setdefault(target, set()).add(digest)
        refs += [(str(rel), kind, version, line)
                 for kind, version, line in version_refs(text)]

    if fetches == 0:
        problems.append("no pinned Matplotlib sdist fetch found")
    if len(urls) > 1:
        problems.append("Matplotlib sdist versions differ: " + ", ".join(sorted(urls)))
    for name, values in sorted(urls.items()):
        if len(values) > 1:
            problems.append(f"{name} URLs differ:\n  " + "\n  ".join(sorted(values)))
    for name, values in sorted(digests.items()):
        if len(values) > 1:
            problems.append(f"{name} SHA-256 values differ:\n  "
                            + "\n  ".join(sorted(values)))
    if len(urls) == 1:
        pinned = NAME_VERSION_RE.match(next(iter(urls)))
        if pinned is not None:
            for rel, kind, version, line in refs:
                if version != pinned.group(1):
                    problems.append(
                        f"{rel}:{line}: {kind} names matplotlib {version}, "
                        f"but the pinned sdist is {pinned.group(1)}")

    if problems:
        return problems, None
    name = next(iter(urls))
    digest = next(iter(digests[name]))
    return [], (name, digest)


def main(argv: list[str]) -> int:
    if argv:
        print("usage: check_matplotlib_sdist_pin.py", file=sys.stderr)
        return 2
    problems, pin = check()
    for problem in problems:
        print(f"error: {problem}", file=sys.stderr)
    if problems:
        return 1
    if pin is None:
        print("error: no agreed Matplotlib sdist pin found", file=sys.stderr)
        return 1
    name, digest = pin
    print(f"matplotlib sdist pin: every fetch uses {name} with {digest[:12]}...")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))

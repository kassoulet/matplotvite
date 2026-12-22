#!/usr/bin/env python3
"""Run the security checks required before pushing and in CI.

The checks are intentionally dependency-audit focused:
  * cargo audit   - RustSec advisories against Cargo.lock
  * bandit        - static analysis of the shipped Python package
  * pip-audit     - known vulnerabilities in the hash-pinned CI/dev requirements

Pre-push installs Bandit and pip-audit through prek. CI installs the same
tools explicitly. cargo-audit must be available on the developer's PATH:
`cargo install cargo-audit --locked`.
"""
import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# Advisories pip-audit reports that have no fixed release yet. Each entry
# records why the finding does not apply; remove it when the fix ships.
_IGNORED_VULNS = {
    # Pillow is a corpus-tooling dependency (baseline image comparison); the
    # package never decodes untrusted TIFFs or runs ImageMath. Fixed in 13.1.0,
    # which is not on PyPI yet, so the pin cannot move.
    "CVE-2026-137940",
}

# Git exports these to hooks. cargo audit clones and updates the RustSec
# advisory database with git, and an inherited GIT_INDEX_FILE makes that
# write the database's file list into this repository's index, which breaks
# the commit the hook runs in. Run every tool without them.
_GIT_REPO_VARS = (
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_PREFIX",
)


def clean_env() -> dict[str, str]:
    """Return the environment without the variables that pin git to this repo."""
    return {key: value for key, value in os.environ.items() if key not in _GIT_REPO_VARS}


def run(command: list[str]) -> None:
    print("+", " ".join(command), flush=True)
    subprocess.run(command, cwd=ROOT, check=True, env=clean_env())


def has_cargo_audit() -> bool:
    try:
        subprocess.run(
            ["cargo", "audit", "--version"],
            cwd=ROOT,
            check=True,
            env=clean_env(),
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
    except (OSError, subprocess.CalledProcessError):
        return False
    return True


def main() -> int:
    if not has_cargo_audit():
        print(
            "cargo-audit is required for the security scan; install it with "
            "`cargo install cargo-audit --locked`.",
            file=sys.stderr,
        )
        return 1

    run(["cargo", "audit"])
    # The shipped package and the development tools are both in scope; the
    # skips live in pyproject.toml so the prek hook runs the same list.
    run([
        sys.executable, "-m", "bandit", "-q", "-c", "pyproject.toml",
        "-r", "python/matplotvite", "tools",
    ])
    # Audit the pinned requirements, not the (tool-only) environment pip-audit
    # happens to run in. Every hash-pinned file is separate so each CI job can
    # install exactly what it needs.
    requirements = sorted((ROOT / ".github" / "requirements").glob("*.txt"))
    if not requirements:
        print("no pinned requirements found in .github/requirements", file=sys.stderr)
        return 1
    ignored = [arg for vuln in sorted(_IGNORED_VULNS) for arg in ("--ignore-vuln", vuln)]
    for requirement in requirements:
        run([
            sys.executable, "-m", "pip_audit", "-r",
            str(requirement.relative_to(ROOT)), "--no-deps", "--disable-pip",
            *ignored,
        ])
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

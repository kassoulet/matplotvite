# Contributing to Matplotvite

Contributions are welcome, especially reproducible rendering differences,
missing Matplotlib API surface, packaging fixes, and documentation.

By participating you agree to follow the [Code of Conduct](CODE_OF_CONDUCT.md).
For security issues, follow [SECURITY.md](SECURITY.md) instead of opening a
public issue.

## Development setup

You need Rust 1.88 or newer, Python 3.10 or newer, and a C compiler for the
bundled WebP sources. The extension is built with maturin:

```bash
uv venv
. .venv/bin/activate
uv pip install maturin numpy pytest ruff ty pandas
maturin develop --release
```

`maturin develop --release` must be rerun after Rust changes. Python-only
changes take effect from the source tree immediately.

To let `show()` open a window, build with the `gpui` feature:
`maturin develop --release --features gpui`. On Linux this build needs the
window, font and X11 development packages, and a Vulkan driver draws the
window:

```bash
sudo apt-get install -y libfontconfig1-dev libxkbcommon-dev libxkbcommon-x11-dev \
  libxcb1-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
  libx11-dev libxrandr-dev libxi-dev libxcursor-dev \
  libvulkan1 mesa-vulkan-drivers
```

`RUST_FONTCONFIG_DLOPEN=1` before the build drops the need for the fontconfig
headers, because the window then loads libfontconfig when it starts. The other
packages are linked during the build and have no such switch. The `window` job
in CI installs this same list and runs both window tests under Xvfb:
`cargo test -p matplotvite-core --features gpui --test window_smoke` and
`cargo test -p matplotvite-core --features iced --test window_smoke_iced`. The
Iced test needs no build-time packages, so it also runs with Xvfb alone.

## Checks

Run the checks that cover your change before opening a pull request:

```bash
python -m pytest
ruff check python tests tools examples
ty check python/matplotvite  # advisory until existing diagnostics are cleared
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
cargo test -p matplotvite-core --no-default-features
cargo deny check licenses bans sources
```

The full Python suite builds and renders examples and takes a few minutes.
`pytest -m gallery` regenerates the harvested Matplotlib and Seaborn galleries;
those tests need external checkouts and are skipped by default.

The `prek` hooks run the fast checks on commit and the test suite on push. The
commit-msg hook rejects `Co-Authored-By` trailers, so do not add attribution
trailers to commits.

### Bumping the Matplotlib sdist

The corpus and examples workflows, the Pages build, and the gallery smoke-test
instructions all fetch one pinned Matplotlib source distribution by its
immutable `files.pythonhosted.org` URL, then check it against a hard-coded
SHA-256. Do not edit those copies by hand; a single command resolves the
published URL and digest from PyPI and rewrites every site, including the
`mpl-sdist-*`/`mpl-src-*` cache keys, the `-b vX.Y.Z` checkout tags and the
local `matplotlib-X.Y.Z.tar.gz` file names:

```bash
# Bump to a new release; omit --version to re-resolve the current pin.
python tools/refresh_matplotlib_sdist_pin.py --version X.Y.Z
```

It needs network access, and it fails without changing anything when the sites
disagree on a version, in which case fix the odd one out or pass `--version`.
The matching `matplotlib-sdist-pin` prek hook runs offline and fails when a
URL, digest, cache key, tag or file name drifts from the others:

```bash
python tools/check_matplotlib_sdist_pin.py
```

The `matplotlib` pin in `.github/requirements/corpus.in` is a separate,
install-time dependency. To move the tests to a new release as well, bump it
there, refresh the compiled file with `python tools/check_requirements.py
--write`, and regenerate the corpus metadata with `python
tools/harvest_matplotlib.py --source dist/mpl-sdist --write-metadata
tests/mpl_corpus.json` from the new checkout.

## Pull requests

- Keep a change focused and include a test for changed behavior.
- Update `python/matplotvite/__init__.pyi` when public Python signatures change.
- Update `CHANGELOG.md` for user-visible changes.
- State which checks you ran and any that could not run.
- Do not commit generated `dist/`, gallery, or benchmark artifacts.

## Compatibility and deprecation policy

The public Python API is the set of names in `matplotvite.__all__` and the
documented methods and attributes of exported classes. Matplotvite follows
Semantic Versioning, with the usual pre-1.0 exception: a breaking API change is
released only in a minor version (`0.x.0`). Patch releases are limited to fixes
and backward-compatible additions. After 1.0, a breaking change requires a major
release.

Deprecate public APIs for at least one minor release before removing them. Use
`matplotvite._deprecated(...)` to emit a user-visible `FutureWarning`, naming the
replacement or removal release when known. Record deprecations and removals
under the corresponding `CHANGELOG.md` headings. Do not add private names to
`__all__`, and update `__init__.pyi` in the same change as a public signature.

## Releases

Releases are cut from a `v*` tag. `Cargo.toml` is the version source; update it
and `Cargo.lock`, move the changelog entries from Unreleased, then push the tag.
The release workflow reuses the full CI matrix, validates the metadata and
installed wheel, publishes through PyPI trusted publishing, and attaches build
provenance attestations and an SPDX SBOM.

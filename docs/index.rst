Matplotvite
===========

**Matplotlib's plotting API, Rust speed.**

Matplotvite aims to be a drop-in replacement for matplotlib when you only need
to save figures to files. Change one import:

.. code-block:: python

   import matplotvite as plt   # instead of: import matplotlib.pyplot as plt

Your existing ``plot`` / ``scatter`` / ``imshow`` / ``savefig`` code then
produces the same kind of figure, typically 10–35× faster, and the only Python
package it needs is NumPy. It is built for report generators, web services, CLI
tools and CI jobs: anywhere matplotlib is used only to write images to files.

- **Same API.** Covers 95% of the matplotlib calls in matplotlib's own test
  suite, and works as a pandas plotting backend.
- **Fast.** Layout, drawing, rasterisation and encoding all run in Rust.
- **Light.** One ``abi3`` wheel per platform, with fonts and colormaps built in.
  There is no matplotlib, Pillow, Cairo or fontconfig to install.
- **Outputs.** PNG, SVG, vector PDF, lossless WebP and EPS.

Matplotvite is experimental. It does not open interactive windows, it does
not draw true 3-D plots, and its API may change between releases.

Architecture
------------

The native implementation is split into three crates: ``matplotvite-core`` owns
the drawing model, layout, rasterisation and export pipeline and builds without
Python; ``matplotvite`` exposes the native ``Figure``/``Axes`` builder; and
``matplotvite-py`` is the thin PyO3 extension used by this package. See
`architecture.md <https://github.com/kassoulet/matplotvite/blob/main/architecture.md>`_
for the module map and data flow.

The compatibility surface includes a pandas plotting backend, a checked-in
526-case Matplotlib corpus with SHA-256 image hashes, pixel-diff coverage for
six thin Seaborn wrappers, and figure-level wrappers (`relplot`, `displot`,
`catplot` and `pairplot`). See :doc:`pandas` for dataframe plotting and
:doc:`parity` for the evidence and regeneration commands.

.. code-block:: python

   import numpy as np
   import matplotvite as plt

   fig, ax = plt.subplots()
   ax.plot(np.arange(5), np.arange(5) ** 2)
   fig.savefig("plot.png")

ruviz backend
-------------

The default build uses the ruviz backend. The optional plotters backend stays
available as a Cargo feature. The ``matplotvite-ruviz`` wheel distribution
remains available with the same backend, and installs the same ``matplotvite``
import name without compiling. Install either ``matplotvite`` or
``matplotvite-ruviz``, not both.

.. code-block:: bash

   # Released wheel for Python (ruviz is the default)
   uv pip install matplotvite

   # Native builder with the optional plotters backend
   cargo build -p matplotvite --no-default-features --features plotters

   # Python extension with the optional plotters backend
   maturin develop --release --no-default-features --features python,abi3,plotters

The default ruviz backend needs Rust 1.92 or newer, which is the project MSRV.
Call ``matplotvite.backend_name()`` to check which backend a build uses. The
gallery tools fail when ``MATPLOTVITE_GALLERY_BACKEND`` does not match
``matplotvite.backend_name()``.

Known limits:

- Figure layout and rendering details, such as plot margins and marker sizes,
  can differ from the optional plotters backend. The two backends do not
  produce identical files.
- When both the ``plotters`` and ``ruviz`` features are enabled, ruviz takes
  precedence.
- A ruviz-only build has no direct bitmap path. Raster formats (PNG, WebP
  and EPS) go through SVG rasterisation; the direct path for some opaque PNGs
  needs the ``plotters`` feature. The ruviz backend also uses the default
  margins for ``add_axes`` panels, does not emit SVG ids for artists, and uses
  box adjustment for equal aspect.

.. toctree::
   :maxdepth: 2
   :caption: Guide

   quickstart

.. toctree::
   :maxdepth: 2
   :caption: Reference

   pandas
   parity
   api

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

Matplotvite is experimental. Its API may change between releases, it does not
draw true 3-D plots, and ``show()`` opens a window only in a source build with
the ``iced`` feature (``maturin develop --release --features iced``).

Architecture
------------

The native implementation is split into three crates: ``matplotvite-core`` owns
the drawing model, layout, rasterisation and export pipeline and builds without
Python; ``matplotvite`` exposes the native ``Figure``/``Axes`` builder; and
``matplotvite-py`` is the thin PyO3 extension used by this package. See
`architecture.md <https://github.com/kassoulet/matplotvite/blob/main/architecture.md>`_
for the module map and data flow.

The compatibility surface includes a pandas plotting backend, a checked-in
526-case Matplotlib corpus with SHA-256 image hashes, and pixel-diff coverage for
six thin Seaborn wrappers. See :doc:`pandas` for dataframe plotting and
:doc:`parity` for the evidence and regeneration commands.

.. code-block:: python

   import numpy as np
   import matplotvite as plt

   fig, ax = plt.subplots()
   ax.plot(np.arange(5), np.arange(5) ** 2)
   fig.savefig("plot.png")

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

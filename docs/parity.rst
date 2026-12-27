Parity evidence
===============

Matplotvite tracks compatibility against pinned Matplotlib and Seaborn material
rather than only curated examples.

Matplotlib corpus
-----------------

``tests/mpl_corpus.json`` contains every harvested Matplotlib 3.11.2
``@image_comparison`` case: 526 rewritten snippets and SHA-256 hashes of all
expected baseline images. The metadata is generated, never hand-edited.

.. code-block:: bash

   # Refresh the checked-in metadata after a deliberate corpus change.
   python tools/harvest_matplotlib.py --source dist/mpl-sdist \
       --write-metadata tests/mpl_corpus.json

   # CI check: fail when the checked-in metadata is stale.
   python tools/harvest_matplotlib.py --source dist/mpl-sdist \
       --check-metadata tests/mpl_corpus.json

   # Render only cases added or changed since the metadata was written.
   python tools/harvest_matplotlib.py --source dist/mpl-sdist \
       --changed-from tests/mpl_corpus.json --out dist/mpl-corpus

The full corpus run currently renders 495 of 526 cases, with 0 failures, 26
unsupported cases and 5 intentionally blank cases. Pixel metrics remain in the
gallery manifest so a successful render is not mistaken for visual parity.

How to read the metrics
^^^^^^^^^^^^^^^^^^^^^^^

Each rendered case records two numbers against its Matplotlib baseline, read
through matplotlib itself:

- ``mismatch_pct`` is the share of figure pixels whose colour differs from the
  baseline by more than the comparison tolerance. It is the headline number.
- ``rms`` is the root mean square of the per-channel difference over the whole
  image. It also counts small colour shifts that stay under the tolerance.

A case is scored only when its baseline image can be read. A local run without
``pypdfium2``, ``cairosvg`` and Ghostscript scores the PNG baselines only, so it
scores about 420 of the 495 rendered cases; the rest compare PDF, SVG or EPS
baselines.

We track the **sum of ``mismatch_pct`` over the scored cases**, not the mean,
because it moves with the number of cases and shows a real change in a single
case. A change must not raise that sum. On this tree the 423 scored cases sum to
**5826.40** points, a mean of 13.8 % per case. A handful of cases sit far above
that mean; they are the working list in
`ROADMAP.md <https://github.com/kassoulet/matplotvite/blob/main/ROADMAP.md>`_.

Seaborn wrapper scenes
----------------------

``tests/seaborn_scenes.py`` defines six scenes that reduce to the current
Matplotlib API: ``lineplot``, ``scatterplot``, ``barplot``, ``histplot``,
``boxplot`` and ``heatmap``. ``tests/test_seaborn_parity.py`` renders each scene
through matplotvite, compares it with the committed Matplotlib reference under
``tests/seaborn/``, and enforces the per-scene RGBA RMS tolerance in
``tests/seaborn/scenes.txt``.

These references test the wrappers' underlying bands, markers, grouped bars,
density bars, box statistics and annotated matrices. They are not a claim that
the full Seaborn API is implemented; the harvested gallery keeps the remaining
capabilities ranked by demand.

Figure-level wrappers
---------------------

``tests/test_figure_level.py`` covers the four figure-level wrappers:
``relplot`` (scatter and line panels), ``displot`` (histogram, KDE and ECDF
panels), ``catplot`` (strip, swarm, bar, point and violin panels) and
``pairplot`` (scatter and regression cells, histogram and KDE diagonals, hue
groups and a ``corner`` layout). The tests check facet splits with
``row``/``col``/``col_wrap``, hue grouping and dodging, palettes, figure-level
legends, ``legend=`` control, and the ``ValueError`` raised for unsupported
kinds or legend values.

Pandas backend
--------------

The pandas backend is covered separately by ``tests/test_pandas_backend.py``:
all supported ``kind=`` values, DataFrame/Series defaults, datetime and
categorical indexes, MultiIndex flattening, style/layout keywords, existing axes
and the explicit errors for unsupported kinds. See :doc:`pandas` for usage and
the supported version matrix.

Installation and quickstart
===========================

Matplotvite installs from PyPI. NumPy is the only Python runtime dependency;
the renderer itself ships as a compiled wheel.

Install
-------

Install `uv <https://docs.astral.sh/uv/getting-started/installation/>`_ first,
then create a virtual environment and install the package:

.. code-block:: bash

   uv venv
   uv pip install matplotvite

Activate the environment before running code from the same shell
(``. .venv/bin/activate`` on Linux and macOS, ``.venv\Scripts\activate`` on
Windows). Inside an existing uv project, add the dependency instead:

.. code-block:: bash

   uv add matplotvite

Python 3.10 or newer is required. Wheels cover Linux (glibc and musl), macOS
and Windows; other platforms build from the sdist and need Rust 1.92 or newer.

The wheels use the ruviz backend by default. The ``matplotvite-ruviz`` wheel
distribution stays available with the same backend and exposes the same
``matplotvite`` import name, so install only one of the two.

.. code-block:: bash

   uv pip install matplotvite-ruviz

Quickstart
----------

.. code-block:: python

   import numpy as np
   import matplotvite as plt

   x = np.linspace(0, 10, 200)
   plt.figure(figsize=(6, 3))
   plt.plot(x, np.sin(x), label="sin")
   plt.xlabel("x")
   plt.ylabel("y")
   plt.title("Quickstart")
   plt.legend()
   plt.savefig("quickstart.png")

``savefig`` selects the encoder from the file extension: ``.png``, ``.svg``,
``.pdf``, ``.webp`` and ``.eps`` are supported. Called without a filename it
returns the encoded image as ``bytes`` instead of writing a file.

The object-oriented API works the same way:

.. code-block:: python

   fig, ax = plt.subplots(figsize=(4, 2.5))
   ax.plot(np.arange(5), np.arange(5) ** 2, marker="o")
   ax.set_title("Squares")
   fig.savefig("squares.png")

Group by a column
-----------------

``hue=`` and ``style=`` split one call into groups. Each takes a column name
when you pass ``data=``, or one value per point. The legend gets one entry per
group, and a column name also titles it.

``hue=`` gives each group the next colour of the axes cycle:

.. code-block:: python

   import numpy as np
   import matplotvite as plt

   data = {"x": np.arange(6), "y": [1, 4, 2, 5, 3, 6],
           "region": ["north"] * 3 + ["south"] * 3}
   fig, ax = plt.subplots()
   ax.plot(x="x", y="y", data=data, hue="region")
   fig.savefig("hue.png")

``style=`` keeps one colour and changes what tells the groups apart: the dash
pattern on lines, the marker shape on points and the alpha level on bars.

.. code-block:: python

   fig, ax = plt.subplots()
   ax.scatter(x="x", y="y", data=data, style="region")
   fig.savefig("style.png")

Give both keywords to get one entry per pair of values, named ``"hue value,
style value"``, in a single legend.

Facets and figure-level wrappers
--------------------------------

``relplot``, ``displot`` and ``catplot`` build a ``FacetGrid`` and draw one
family plot per facet. Pass ``row``, ``col`` or ``col_wrap`` to split the
data, and ``hue`` to colour groups inside each facet:

.. code-block:: python

   import numpy as np
   import matplotvite as plt

   data = {
       "x": np.arange(8),
       "y": [1, 4, 2, 5, 3, 6, 4, 7],
       "group": ["a", "a", "b", "b"] * 2,
   }
   grid = plt.relplot(data, x="x", y="y", hue="group", col="group")
   grid.fig.savefig("relplot.png")

- ``relplot`` draws scatter panels (``kind="scatter"``, default) or line
  panels with a confidence band (``kind="line"``).
- ``displot`` draws histogram (``kind="hist"``, default), KDE
  (``kind="kde"``) or ECDF (``kind="ecdf"``) panels.
- ``catplot`` draws categorical panels: ``strip`` (default), ``swarm``,
  ``bar``, ``point`` or ``violin``.

All three return the ``FacetGrid`` and accept ``palette``, ``hue_order``,
``sharex``/``sharey``, ``legend`` and ``facet_kws``. Other keyword arguments
go to the panel plot.

``pairplot`` builds a ``PairGrid`` over the columns of a dataframe. The
off-diagonal cells show scatter (``kind="scatter"``, default) or regression
(``kind="reg"``) panels, and the diagonal shows histograms or KDE curves
(``diag_kind="hist"`` / ``"kde"``; ``"auto"`` picks KDE when ``hue`` is set
and a histogram otherwise):

.. code-block:: python

   grid = plt.pairplot(data, vars=["x", "y"], hue="group", corner=True)
   grid.fig.savefig("pairplot.png")

``vars``, ``x_vars`` and ``y_vars`` pick the columns, ``corner=True`` hides
the upper triangle, and ``plot_kws``, ``diag_kws`` and ``grid_kws`` style
the panels, diagonal and grid.

See :doc:`pandas` for the pandas plotting backend and :doc:`api` for the full
API reference.

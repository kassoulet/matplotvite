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
and Windows; other platforms build from the sdist and need Rust 1.88 or newer.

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

Interactive window
------------------

``show()`` displays a figure in a window and blocks until the window closes. A
matplotlib program runs unchanged; only the import differs.

.. code-block:: python

   # matplotlib
   import matplotlib.pyplot as plt

   plt.plot([1, 4, 9, 16], marker="o")
   plt.show()

.. code-block:: python

   # matplotvite
   import matplotvite as plt

   plt.plot([1, 4, 9, 16], marker="o")
   plt.show()

``Figure.show()`` does the same for one figure, so the object-oriented
matplotlib program runs unchanged too:

.. code-block:: python

   import numpy as np
   import matplotvite as plt

   x = np.linspace(0, 2 * np.pi, 300)
   fig, ax = plt.subplots(figsize=(6, 4))
   ax.plot(x, np.sin(x), label="sin")
   ax.legend()
   fig.show()

The window follows its own size and draws the figure again on every change.
The gestures replace the matplotlib toolbar:

.. list-table::
   :header-rows: 1

   * - To do this
     - Use
   * - Zoom about the pointer
     - the wheel, or ``+`` and ``-``
   * - Zoom one axis
     - Shift and the wheel for x, Ctrl and the wheel for y
   * - Pan
     - drag, or an arrow key
   * - Reset every panel
     - a double-click, or ``Home``
   * - Save the figure
     - ``Ctrl+S``, or ``Cmd+S`` on macOS

``Ctrl+S`` writes ``matplotvite-figure.png`` in the working directory. A taken
name gets a number instead. The file has the figure's own size, so a small
window still saves the whole figure at the limits on screen. There is no file
dialog and no toolbar.

.. note::

   ``show()`` needs a build with the ``gpui`` feature
   (``maturin develop --release --features gpui``) and a display server. Other
   builds warn and draw nothing, as matplotlib's Agg backend does. Matplotlib
   shows every figure at once and draws hover readouts; matplotvite opens one
   window per figure, closes it before the next, and has no hover readout.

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

See :doc:`pandas` for the pandas plotting backend and :doc:`api` for the full
API reference.

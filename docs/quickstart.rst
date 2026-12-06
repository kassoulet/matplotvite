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

See :doc:`pandas` for the pandas plotting backend and :doc:`api` for the full
API reference.

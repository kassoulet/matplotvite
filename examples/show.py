"""Explore a figure in a window with ``show()``.

The program is the same with both libraries; only the import changes:

    # matplotlib
    import matplotlib.pyplot as plt

    # matplotvite
    import matplotvite as plt

The window needs a display server and a build with the ``gpui`` feature:

    maturin develop --release --features gpui
    python examples/show.py

Then use the bar at the top (Home, Save, Pan and Zoom) or these gestures:

- wheel: zoom about the pointer (Shift limits it to x, Ctrl to y)
- the bar shows the data under the pointer as it moves
- drag: pan the panel under the pointer
- double-click or Home: reset every panel to autoscale
- arrow keys: pan; plus and minus: zoom
- Ctrl+S (Cmd+S on macOS): choose a name and format, then save the figure
"""

from __future__ import annotations

import numpy as np

import matplotvite as plt


def main() -> None:
    """Draw two panels and let the user explore them."""
    x = np.linspace(0.0, 4.0 * np.pi, 400)
    fig, axes = plt.subplots(1, 2, figsize=(9.6, 4.0), dpi=100)
    axes[0].plot(x, np.sin(x) * np.exp(-0.1 * x), label="damped sine")
    axes[0].set_title("zoom the detail")
    axes[0].legend()
    axes[1].plot(x, np.cos(x), label="cosine")
    axes[1].set_title("drag to pan")
    axes[1].legend()
    fig.show()


if __name__ == "__main__":
    main()

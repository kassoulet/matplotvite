# Examples

`quickstart.py` is the smallest user-facing example: it renders a line chart
and writes `quickstart.png` beside the script.

```bash
python examples/quickstart.py
```

`show.py` opens an interactive window instead of writing a file. It needs a
display server and an extension built with the `gpui` feature; the script
lists the gestures.

```bash
maturin develop --release --features gpui
python examples/show.py
```

`gallery_render.py` in `tools/` renders the larger example gallery shown on the
project site. `samples.py` in this directory defines that gallery, and
`karios_figures.py` is the application module behind its "Complex app"
examples. Neither is a tutorial.

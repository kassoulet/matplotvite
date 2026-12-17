# matplotvite-ruviz

Matplotvite with the optional `ruviz` backend. This wheel exposes the same
`matplotvite` Python package as the default distribution, compiled with the
`ruviz` backend instead of `plotters`.

```bash
uv pip install matplotvite-ruviz
```

```python
import matplotvite as plt

assert plt.backend_name() == "ruviz"
```

Install either `matplotvite` or `matplotvite-ruviz` in an environment. Both
provide the `matplotvite` import name, so do not install them together.

See the [main project README](https://github.com/kassoulet/matplotvite#readme)
for full usage and [the documentation](https://kassoulet.github.io/matplotvite/)
for the API reference.

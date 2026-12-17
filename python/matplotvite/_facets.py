"""Facet and pair grids: small multiples over one shared figure."""
from typing import Any, Optional

import numpy as np

from ._helpers import _as_f64, _norm_color
from ._joint import _palette_colours


def _data_length(data: Any) -> Optional[int]:
    """Number of rows in a mapping, DataFrame or sequence, or None."""
    if data is None:
        return None
    if hasattr(data, "iloc"):
        return len(data)
    if isinstance(data, dict):
        if not data:
            return 0
        return len(next(iter(data.values())))
    return len(data)


def _resolve(data: Any, value: Any, numeric: bool = True) -> Optional[np.ndarray]:
    """Resolve a column name through `data`, or convert the values as given."""
    if value is None:
        return None
    if isinstance(value, str):
        if data is None:
            raise ValueError(f"cannot resolve the column {value!r} without data")
        value = data[value]
    return _as_f64(value) if numeric else np.asarray(value).ravel()


def _levels(values: np.ndarray, order: Any = None) -> list[Any]:
    """Facet levels in order of first appearance, or the explicit `order`."""
    if order is not None:
        return list(order)
    seen: list[Any] = []
    for value in values.tolist():
        if value not in seen:
            seen.append(value)
    return seen


def _level_label(value: Any) -> str:
    """Text for one facet level; whole-number floats lose their `.0`."""
    if isinstance(value, (float, np.floating)) and float(value).is_integer():
        return str(int(value))
    return str(value)


def _mapping_keys(data: Any) -> list[Any]:
    """Column names of a DataFrame or mapping, in their own order."""
    columns = getattr(data, "columns", None)
    if columns is not None:
        return list(columns)
    if isinstance(data, dict):
        return list(data.keys())
    raise ValueError("data must be a mapping of columns")


def _data_subset(data: Any, mask: Optional[np.ndarray]) -> Any:
    """Rows of `data` selected by a boolean `mask`."""
    if data is None or mask is None:
        return data
    if hasattr(data, "iloc"):
        return data.iloc[np.flatnonzero(mask)]
    if isinstance(data, dict):
        return {key: np.asarray(value)[mask] for key, value in data.items()}
    return data[mask]


def _subset(value: np.ndarray, mask: Optional[np.ndarray]) -> np.ndarray:
    return value if mask is None else value[mask]


def _group_colours(axes: Any, palette: Any, count: int) -> list[str]:
    """One colour per group: from `palette`, else the axes colour cycle."""
    if palette is None:
        return [axes._next_color(patch=True) for _ in range(count)]
    if isinstance(palette, str):
        return list(_palette_colours(palette, count))
    colours = []
    for item in palette:
        colour = _norm_color(item)
        if colour:
            colours.append(colour[:7])
    if not colours:
        colours = list(_palette_colours("tab10", count))
    return [colours[index % len(colours)] for index in range(count)]


def _collect_handles(axes_list: list[Any]) -> tuple[list[Any], list[str]]:
    """Labelled artists from every axes, with each label once."""
    handles: list[Any] = []
    labels: list[str] = []
    seen: set[str] = set()
    for ax in axes_list:
        ax_handles, ax_labels = ax.get_legend_handles_labels()
        for handle, label in zip(ax_handles, ax_labels):
            if label and label not in seen:
                seen.add(label)
                handles.append(handle)
                labels.append(label)
    return handles, labels


class _GridBase:
    """State and helpers shared by `FacetGrid` and `PairGrid`."""

    figure: Any
    axes: Any
    _cells: list[Any]

    @property
    def fig(self) -> Any:
        """The figure that holds the grid axes."""
        return self.figure

    def _all_axes(self) -> list[Any]:
        return [ax for ax in self._cells]

    def _apply_setters(self, **kwargs: Any) -> None:
        for ax in self._all_axes():
            for key, value in kwargs.items():
                setter = getattr(ax, f"set_{key}", None)
                if callable(setter):
                    setter(value)

    def set(self, **kwargs: Any) -> "_GridBase":
        """Apply `Axes` setters to every axes in the grid."""
        self._apply_setters(**kwargs)
        return self

    def add_legend(self, legend_out: bool = True, **kwargs: Any) -> "_GridBase":
        """Add one legend for the labelled artists of every axes."""
        handles, labels = _collect_handles(self._all_axes())
        if not handles:
            return self
        if legend_out:
            options = {"loc": "upper left", "bbox_to_anchor": (1.02, 1.0)}
            options.update(kwargs)
            self.figure.legend(handles, labels, **options)
        else:
            self._all_axes()[0].legend(handles, labels, **kwargs)
        return self

    def savefig(self, *args: Any, **kwargs: Any) -> Any:
        """Write the grid figure, as `Figure.savefig`."""
        return self.figure.savefig(*args, **kwargs)

    def tight_layout(self, *args: Any, **kwargs: Any) -> Any:
        """Apply `Figure.tight_layout` to the grid figure."""
        return self.figure.tight_layout(*args, **kwargs)


class FacetGrid(_GridBase):
    """A grid of axes split by one or two categorical columns.

    `row` and `col` name columns of `data` (or pass arrays); each level gets
    its own axes, and `hue` splits every facet into labelled colour groups.
    `col_wrap` wraps the columns into rows and hides unused cells. `sharex`
    and `sharey` link the axes limits across the grid.

    `map` calls a plotting function once per facet with the facet's rows.
    With `hue`, it calls the function once per hue group and passes the group
    colour and label, and `add_legend` then draws one figure-level legend
    (`legend_out=True`, on the right of the grid) or one legend in the first
    axes (`legend_out=False`).
    """

    def __init__(self, data: Any = None, *, row: Any = None, col: Any = None,
                 hue: Any = None, col_wrap: Any = None, sharex: Any = True,
                 sharey: Any = True, height: Any = 3.0, aspect: Any = 1.0,
                 palette: Any = None, row_order: Any = None,
                 col_order: Any = None, hue_order: Any = None,
                 margin_titles: Any = False, legend_out: Any = True,
                 despine: Any = True, **kwargs: Any) -> None:
        if col_wrap is not None and row is not None:
            raise ValueError("col_wrap cannot be used with row")
        self.data = data
        self.row = row if isinstance(row, str) else None
        self.col = col if isinstance(col, str) else None
        self.hue = hue if isinstance(hue, str) else None
        self._row_values = _resolve(data, row, numeric=False)
        self._col_values = _resolve(data, col, numeric=False)
        self._hue_values = _resolve(data, hue, numeric=False)
        length = _data_length(data)
        for name, values in (("row", self._row_values),
                             ("col", self._col_values),
                             ("hue", self._hue_values)):
            if values is None:
                continue
            if length is None:
                length = int(values.size)
            elif int(values.size) != length:
                raise ValueError(f"{name} must have one value per row")
        self._length = length
        self.row_levels = (_levels(self._row_values, row_order)
                           if self._row_values is not None else [None])
        self.col_levels = (_levels(self._col_values, col_order)
                           if self._col_values is not None else [None])
        self.hue_levels = (_levels(self._hue_values, hue_order)
                           if self._hue_values is not None else [])
        wrap = int(col_wrap) if col_wrap is not None else None
        if wrap is not None and wrap < 1:
            raise ValueError("col_wrap must be at least 1")
        if wrap is None:
            nrows, ncols = len(self.row_levels), len(self.col_levels)
        else:
            ncols = min(wrap, len(self.col_levels))
            nrows = (len(self.col_levels) + ncols - 1) // ncols
        from ._pyplot import figure
        self.figure = figure(figsize=(ncols * float(height) * float(aspect),
                                     nrows * float(height)))
        grid = self.figure.subplots(nrows, ncols, sharex=sharex, sharey=sharey,
                                    squeeze=False)
        self._grid = grid
        self._cells = []
        for row_index, row_level in enumerate(self.row_levels):
            for col_index, col_level in enumerate(self.col_levels):
                if wrap is None:
                    cell = (row_index, col_index)
                else:
                    cell = (col_index // ncols, col_index % ncols)
                ax = grid[cell]
                mask = self._facet_mask(row_level, col_level)
                self._cells.append(ax)
                ax._facet = {  # type: ignore[attr-defined]
                    "row": row_index, "col": col_index, "row_name": row_level,
                    "col_name": col_level, "mask": mask}
        if wrap is not None:
            used = {(index // ncols, index % ncols)
                    for index in range(len(self.col_levels))}
            for row_index in range(nrows):
                for col_index in range(ncols):
                    if (row_index, col_index) not in used:
                        grid[row_index][col_index].set_axis_off()
            self.axes = np.array(self._cells, dtype=object)
        elif nrows == 1 and ncols == 1:
            self.axes = grid[0][0]
        elif nrows == 1 or ncols == 1:
            self.axes = grid.ravel()
        else:
            self.axes = grid
        self.palette = palette
        self.legend_out = bool(legend_out)
        self._hue_colors = dict(zip(self.hue_levels,
                                    _group_colours(self._all_axes()[0], palette,
                                                   len(self.hue_levels))))
        self._legend_added = False

    def _facet_mask(self, row_level: Any, col_level: Any) -> Optional[np.ndarray]:
        if self._length is None:
            return None
        mask = np.ones(self._length, dtype=bool)
        if self._row_values is not None:
            mask &= self._row_values == row_level
        if self._col_values is not None:
            mask &= self._col_values == col_level
        return mask

    def _value(self, value: Any, mask: Optional[np.ndarray]) -> Any:
        """One `map` argument, resolved from `data` and subset to the facet."""
        if isinstance(value, str) and self.data is not None:
            return _subset(_as_f64(self.data[value]), mask)
        if isinstance(value, str):
            raise ValueError(f"cannot resolve the column {value!r} without data")
        if isinstance(value, (list, tuple, np.ndarray)) or hasattr(value, "iloc"):
            if hasattr(value, "iloc"):
                value = np.asarray(value)
            return _subset(np.asarray(value), mask)
        return value

    def map(self, func: Any, *args: Any, **kwargs: Any) -> "FacetGrid":
        """Draw `func(*args, ax=ax)` in every facet, per hue group.

        String arguments name columns of `data` and are subsetted to the
        facet; array arguments are subsetted by row index. The callable
        receives `ax=` and, with `hue`, a `color` and `label` per group unless
        the caller set them.
        """
        for ax in self._cells:
            facet = ax._facet  # type: ignore[attr-defined]
            mask = facet["mask"]
            if self._hue_values is not None:
                for level in self.hue_levels:
                    hue_mask = self._hue_values == level
                    part = (mask & hue_mask) if mask is not None else hue_mask
                    options = dict(kwargs)
                    options.setdefault("color", self._hue_colors[level])
                    options.setdefault("label", _level_label(level))
                    options["ax"] = ax
                    func(*(self._value(arg, part) for arg in args),
                         **options)
            else:
                options = dict(kwargs)
                options["ax"] = ax
                func(*(self._value(arg, mask) for arg in args), **options)
        if (self._hue_values is not None and self.legend_out
                and not self._legend_added):
            self.add_legend(legend_out=True)
            self._legend_added = True
        return self

    def map_dataframe(self, func: Any, *args: Any,
                      **kwargs: Any) -> "FacetGrid":
        """Like `map`, but pass each facet's `data=` subset to `func`."""
        for ax in self._cells:
            facet = ax._facet  # type: ignore[attr-defined]
            mask = facet["mask"]
            if self._hue_values is not None:
                for level in self.hue_levels:
                    hue_mask = self._hue_values == level
                    part = (mask & hue_mask) if mask is not None else hue_mask
                    options = dict(kwargs)
                    options.setdefault("color", self._hue_colors[level])
                    options.setdefault("label", _level_label(level))
                    options.setdefault("data", _data_subset(self.data, part))
                    options["ax"] = ax
                    func(*args, **options)
            else:
                options = dict(kwargs)
                options.setdefault("data", _data_subset(self.data, mask))
                options["ax"] = ax
                func(*args, **options)
        if (self._hue_values is not None and self.legend_out
                and not self._legend_added):
            self.add_legend(legend_out=True)
            self._legend_added = True
        return self

    def set_titles(self, template: Any = None, **kwargs: Any) -> "FacetGrid":
        """Set each facet title from the row and column level names.

        The template reads `col_var`, `col_name`, `row_var` and `row_name`.
        The default shows the column name, the row name, or both.
        """
        for ax in self._cells:
            facet = ax._facet  # type: ignore[attr-defined]
            row_name = ("" if facet["row_name"] is None
                        else _level_label(facet["row_name"]))
            col_name = ("" if facet["col_name"] is None
                        else _level_label(facet["col_name"]))
            values = {
                "row_var": self.row or "",
                "col_var": self.col or "",
                "row_name": row_name,
                "col_name": col_name,
            }
            if template is None:
                title = " | ".join(part for part in (col_name, row_name) if part)
            else:
                title = template.format(**values)
            if title:
                ax.set_title(title, **kwargs)
        return self

    def set_axis_labels(self, xlabel: Any = "", ylabel: Any = "") -> "FacetGrid":
        """Label the outer axes: the bottom row for x, the left column for y."""
        grid = self._grid
        for row_index in range(grid.shape[0]):
            for col_index in range(grid.shape[1]):
                ax = grid[row_index][col_index]
                if getattr(ax, "_facet", None) is None:
                    continue
                below = any(getattr(grid[row][col_index], "_facet", None) is not None
                            for row in range(row_index + 1, grid.shape[0]))
                if not below:
                    ax.set_xlabel(xlabel)
                if col_index == 0:
                    ax.set_ylabel(ylabel)
        return self


class PairGrid(_GridBase):
    """A grid of pairwise `(x, y)` axes over the columns of `data`.

    `vars` sets both axis lists; `x_vars` and `y_vars` set them separately.
    `map` draws a two-variable function in every cell, `map_diag` a
    one-variable function on the diagonal, and `map_offdiag` or `map_lower`/
    `map_upper` draw only the triangle they name. With `hue`, every call takes
    one hue group with its colour and label.
    """

    def __init__(self, data: Any = None, *, hue: Any = None, vars: Any = None,
                 x_vars: Any = None, y_vars: Any = None, height: Any = 2.5,
                 aspect: Any = 1.0, sharex: Any = True, sharey: Any = True,
                 palette: Any = None, hue_order: Any = None,
                 despine: Any = True, legend_out: Any = True,
                 **kwargs: Any) -> None:
        if data is None:
            raise ValueError("data is required")
        self.data = data
        names = list(vars) if vars is not None else _mapping_keys(data)
        self.x_vars = list(x_vars) if x_vars is not None else names
        self.y_vars = list(y_vars) if y_vars is not None else names
        self._x_values = {name: _as_f64(data[name]) for name in self.x_vars}
        self._y_values = {name: _as_f64(data[name]) for name in self.y_vars}
        self._hue_values = _resolve(data, hue, numeric=False)
        self.hue_levels = (_levels(self._hue_values, hue_order)
                           if self._hue_values is not None else [])
        length = _data_length(data)
        for values in list(self._x_values.values()) + list(self._y_values.values()):
            if int(values.size) != length:
                raise ValueError("every column must have the same length")
        if self._hue_values is not None and int(self._hue_values.size) != length:
            raise ValueError("hue must have one value per row")
        from ._pyplot import figure
        self.figure = figure(figsize=(len(self.x_vars) * float(height) * float(aspect),
                                     len(self.y_vars) * float(height)))
        self.axes = self.figure.subplots(len(self.y_vars), len(self.x_vars),
                                         sharex=sharex, sharey=sharey,
                                         squeeze=False)
        self._cells = [ax for row in self.axes for ax in row]
        self.palette = palette
        self.legend_out = bool(legend_out)
        self._hue_colors = dict(zip(self.hue_levels,
                                    _group_colours(self._cells[0], palette,
                                                   len(self.hue_levels))))
        self._legend_added = False

    def _draw(self, ax: Any, func: Any, x_name: Any, y_name: Any,
              kwargs: Any) -> None:
        x_values = self._x_values[x_name]
        y_values = self._y_values[y_name] if y_name is not None else None
        if self._hue_values is not None:
            for level in self.hue_levels:
                mask = self._hue_values == level
                options = dict(kwargs)
                options.setdefault("color", self._hue_colors[level])
                options.setdefault("label", _level_label(level))
                options["ax"] = ax
                if y_values is None:
                    func(_subset(x_values, mask), **options)
                else:
                    func(_subset(x_values, mask), _subset(y_values, mask),
                         **options)
        else:
            options = dict(kwargs)
            options["ax"] = ax
            if y_values is None:
                func(x_values, **options)
            else:
                func(x_values, y_values, **options)

    def _outer_labels(self) -> None:
        for row_index, y_name in enumerate(self.y_vars):
            for col_index, x_name in enumerate(self.x_vars):
                ax = self.axes[row_index][col_index]
                if row_index == len(self.y_vars) - 1:
                    ax.set_xlabel(str(x_name))
                if col_index == 0:
                    ax.set_ylabel(str(y_name))

    def _finish(self) -> "PairGrid":
        self._outer_labels()
        if (self._hue_values is not None and self.legend_out
                and not self._legend_added):
            self.add_legend(legend_out=True)
            self._legend_added = True
        return self

    def map(self, func: Any, **kwargs: Any) -> "PairGrid":
        """Draw `func(x, y, **kwargs)` in every cell."""
        for row_index, y_name in enumerate(self.y_vars):
            for col_index, x_name in enumerate(self.x_vars):
                ax = self.axes[row_index][col_index]
                self._draw(ax, func, x_name, y_name, kwargs)
        return self._finish()

    def map_diag(self, func: Any, **kwargs: Any) -> "PairGrid":
        """Draw `func(x, **kwargs)` on the diagonal cells."""
        for index in range(min(len(self.x_vars), len(self.y_vars))):
            ax = self.axes[index][index]
            self._draw(ax, func, self.x_vars[index], None, kwargs)
        return self._finish()

    def map_offdiag(self, func: Any, **kwargs: Any) -> "PairGrid":
        """Draw `func(x, y, **kwargs)` outside the diagonal."""
        for row_index, y_name in enumerate(self.y_vars):
            for col_index, x_name in enumerate(self.x_vars):
                if row_index == col_index:
                    continue
                ax = self.axes[row_index][col_index]
                self._draw(ax, func, x_name, y_name, kwargs)
        return self._finish()

    def map_lower(self, func: Any, **kwargs: Any) -> "PairGrid":
        """Draw `func(x, y, **kwargs)` below the diagonal."""
        for row_index, y_name in enumerate(self.y_vars):
            for col_index, x_name in enumerate(self.x_vars):
                if row_index <= col_index:
                    continue
                ax = self.axes[row_index][col_index]
                self._draw(ax, func, x_name, y_name, kwargs)
        return self._finish()

    def map_upper(self, func: Any, **kwargs: Any) -> "PairGrid":
        """Draw `func(x, y, **kwargs)` above the diagonal."""
        for row_index, y_name in enumerate(self.y_vars):
            for col_index, x_name in enumerate(self.x_vars):
                if row_index >= col_index:
                    continue
                ax = self.axes[row_index][col_index]
                self._draw(ax, func, x_name, y_name, kwargs)
        return self._finish()

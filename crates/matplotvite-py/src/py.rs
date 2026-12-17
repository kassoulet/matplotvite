//! Python bindings for the extension module.

use numpy::{PyArray1, PyReadonlyArray1};
use pyo3::exceptions::{PyRuntimeError, PyValueError};
use pyo3::prelude::*;

use matplotvite_core::cmap_data;
use matplotvite_core::export::render_pdf_pages;
use matplotvite_core::layout;
use matplotvite_core::model::{Panel, RenderOptions};
use matplotvite_core::profile;
use matplotvite_core::render::{backend_name, render_figure};
use matplotvite_core::scale as scales;
use matplotvite_core::stats;

use crate::cmap_py;
use crate::cmap_py::Colormap;

/// Name of the active plotting backend: `"plotters"` or `"ruviz"`.
#[pyfunction]
#[pyo3(name = "backend_name")]
fn backend_name_py() -> &'static str {
    backend_name()
}

/// Render a figure and return its encoded bytes. All drawing and validation
/// happen off the GIL; only the Python exception mapping runs with it held.
#[pyfunction]
#[pyo3(name = "render", signature = (size, grid, panels, options))]
fn render_figure_py(
    py: Python<'_>,
    size: (u32, u32),
    grid: (usize, usize),
    panels: Vec<Panel>,
    options: RenderOptions,
) -> PyResult<Vec<u8>> {
    py.detach(move || render_figure(size, grid, &panels, options))
        .map_err(|err| {
            if err.is_value_error() {
                PyValueError::new_err(err.into_message())
            } else {
                PyRuntimeError::new_err(err.into_message())
            }
        })
}

/// Enable or disable per-stage render timing on the calling thread.
///
/// Used by `tools/benchmark_profile.py`; a normal build leaves it off.
#[pyfunction]
#[pyo3(name = "set_render_profile")]
fn set_render_profile_py(enabled: bool) {
    profile::set_enabled(enabled);
}

/// Stage timings (milliseconds) since profiling was enabled, by stage name.
///
/// Each stage name sums all its guards. Reading the timings clears them.
#[pyfunction]
#[pyo3(name = "take_render_profile")]
fn take_render_profile_py() -> std::collections::HashMap<String, f64> {
    let mut stages = std::collections::HashMap::new();
    for (name, ms) in profile::take() {
        *stages.entry(name.to_string()).or_insert(0.0) += ms;
    }
    stages
}

/// Colormap tables as `{name: bytes}` (packed RGB triples).
/// Canonical registry name, including the `_r` reversal suffix.
#[pyfunction]
#[pyo3(name = "cmap_name")]
fn cmap_name_py(name: &str) -> PyResult<String> {
    let text = name.trim();
    let (base, reversed) = match text.strip_suffix("_r") {
        Some(base) => (base, true),
        None => (text, false),
    };
    let canonical = if cmap_py::has_custom(base) {
        base.to_string()
    } else {
        cmap_data::lookup(base)
            .ok_or_else(|| PyValueError::new_err(format!("unsupported colormap: {name:?}")))?
            .name
            .to_string()
    };
    Ok(format!("{}{}", canonical, if reversed { "_r" } else { "" }))
}

/// Add a Python-built colormap table to the native registry.
#[pyfunction]
#[pyo3(name = "register_colormap")]
fn register_colormap_py(name: &str, colors: &[u8]) -> PyResult<()> {
    cmap_py::register(name, colors)
}

#[pyfunction]
fn colormaps<'py>(py: Python<'py>) -> PyResult<Bound<'py, pyo3::types::PyDict>> {
    let d = pyo3::types::PyDict::new(py);
    for c in cmap_data::cmaps() {
        d.set_item(
            c.name,
            pyo3::types::PyBytes::new(py, c.colors.as_flattened()),
        )?;
    }
    Ok(d)
}

#[pyfunction]
#[pyo3(name = "render_pdf_pages")]
fn render_pdf_pages_py(py: Python<'_>, svgs: Vec<Vec<u8>>, dpis: Vec<f64>) -> PyResult<Vec<u8>> {
    py.detach(move || render_pdf_pages(&svgs, &dpis))
        .map_err(PyRuntimeError::new_err)
}

#[pyfunction]
#[pyo3(name = "auto_ticks")]
#[pyo3(signature = (lo, hi, log=false, base=10.0, target=8))]
fn auto_ticks_py(lo: f64, hi: f64, log: bool, base: f64, target: usize) -> Vec<f64> {
    layout::data_ticks(lo, hi, log, base, target)
}

#[pyfunction]
#[pyo3(name = "tick_target")]
fn tick_target_py(pixels: f64, pixels_per_label: f64) -> usize {
    layout::tick_target(pixels, pixels_per_label)
}

#[pyfunction]
#[pyo3(name = "symlog")]
fn symlog_py<'py>(
    py: Python<'py>,
    values: PyReadonlyArray1<'py, f64>,
    linthresh: f64,
    base: f64,
    linscale: f64,
) -> Bound<'py, PyArray1<f64>> {
    let out: Vec<f64> = values
        .as_array()
        .iter()
        .map(|&value| scales::symlog(value, linthresh, base, linscale))
        .collect();
    PyArray1::from_vec(py, out)
}

#[pyfunction]
#[pyo3(name = "symlog_inverse")]
fn symlog_inverse_py<'py>(
    py: Python<'py>,
    values: PyReadonlyArray1<'py, f64>,
    linthresh: f64,
    base: f64,
    linscale: f64,
) -> Bound<'py, PyArray1<f64>> {
    let out: Vec<f64> = values
        .as_array()
        .iter()
        .map(|&value| scales::symlog_inverse(value, linthresh, base, linscale))
        .collect();
    PyArray1::from_vec(py, out)
}

#[pyfunction]
#[pyo3(name = "logit")]
fn logit_py<'py>(py: Python<'py>, values: PyReadonlyArray1<'py, f64>) -> Bound<'py, PyArray1<f64>> {
    let out: Vec<f64> = values
        .as_array()
        .iter()
        .map(|&value| scales::logit(value))
        .collect();
    PyArray1::from_vec(py, out)
}

#[pyfunction]
#[pyo3(name = "logit_inverse")]
fn logit_inverse_py<'py>(
    py: Python<'py>,
    values: PyReadonlyArray1<'py, f64>,
) -> Bound<'py, PyArray1<f64>> {
    let out: Vec<f64> = values
        .as_array()
        .iter()
        .map(|&value| scales::logit_inverse(value))
        .collect();
    PyArray1::from_vec(py, out)
}

#[pyfunction]
#[pyo3(name = "asinh")]
fn asinh_py<'py>(
    py: Python<'py>,
    values: PyReadonlyArray1<'py, f64>,
    linear_width: f64,
) -> Bound<'py, PyArray1<f64>> {
    let out: Vec<f64> = values
        .as_array()
        .iter()
        .map(|&value| scales::asinh_scale(value, linear_width))
        .collect();
    PyArray1::from_vec(py, out)
}

#[pyfunction]
#[pyo3(name = "asinh_inverse")]
fn asinh_inverse_py<'py>(
    py: Python<'py>,
    values: PyReadonlyArray1<'py, f64>,
    linear_width: f64,
) -> Bound<'py, PyArray1<f64>> {
    let out: Vec<f64> = values
        .as_array()
        .iter()
        .map(|&value| scales::asinh_inverse(value, linear_width))
        .collect();
    PyArray1::from_vec(py, out)
}

/// `(xs, ys)` of one violin outline.
type ViolinArrays<'py> = (Bound<'py, PyArray1<f64>>, Bound<'py, PyArray1<f64>>);

/// The shared violin outline, so the Python facade draws the same body as
/// `matplotvite::Axes::violin`.
#[pyfunction]
#[pyo3(name = "violin_outline")]
#[pyo3(signature = (coords, vals, position, width, horizontal=false, side="both"))]
fn violin_outline_py<'py>(
    py: Python<'py>,
    coords: PyReadonlyArray1<'py, f64>,
    vals: PyReadonlyArray1<'py, f64>,
    position: f64,
    width: f64,
    horizontal: bool,
    side: &str,
) -> PyResult<ViolinArrays<'py>> {
    let side = stats::ViolinSide::parse(side)
        .ok_or_else(|| PyValueError::new_err(format!("unsupported side: {side:?}")))?;
    let outline = stats::violin_outline(
        coords.as_slice()?,
        vals.as_slice()?,
        position,
        width,
        horizontal,
        side,
    )
    .map_err(|err| PyValueError::new_err(err.message()))?;
    Ok((
        PyArray1::from_vec(py, outline.xs),
        PyArray1::from_vec(py, outline.ys),
    ))
}

/// Padding for one autoscaled axis: a fraction of the data span.
#[pyfunction]
#[pyo3(name = "margin_pad")]
fn margin_pad_py(lo: f64, hi: f64, fraction: f64) -> f64 {
    stats::margin_pad(lo, hi, fraction)
}

#[pymodule]
fn _core(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    m.add_function(wrap_pyfunction!(backend_name_py, m)?)?;
    m.add_function(wrap_pyfunction!(colormaps, m)?)?;
    m.add_function(wrap_pyfunction!(cmap_name_py, m)?)?;
    m.add_function(wrap_pyfunction!(register_colormap_py, m)?)?;
    m.add_function(wrap_pyfunction!(render_figure_py, m)?)?;
    m.add_function(wrap_pyfunction!(set_render_profile_py, m)?)?;
    m.add_function(wrap_pyfunction!(take_render_profile_py, m)?)?;
    m.add_function(wrap_pyfunction!(render_pdf_pages_py, m)?)?;
    m.add_function(wrap_pyfunction!(auto_ticks_py, m)?)?;
    m.add_function(wrap_pyfunction!(tick_target_py, m)?)?;
    m.add_function(wrap_pyfunction!(symlog_py, m)?)?;
    m.add_function(wrap_pyfunction!(symlog_inverse_py, m)?)?;
    m.add_function(wrap_pyfunction!(logit_py, m)?)?;
    m.add_function(wrap_pyfunction!(logit_inverse_py, m)?)?;
    m.add_function(wrap_pyfunction!(asinh_py, m)?)?;
    m.add_function(wrap_pyfunction!(asinh_inverse_py, m)?)?;
    m.add_function(wrap_pyfunction!(violin_outline_py, m)?)?;
    m.add_function(wrap_pyfunction!(margin_pad_py, m)?)?;
    m.add_class::<Colormap>()?;
    m.add_class::<crate::norms::Normalize>()?;
    m.add_class::<crate::norms::LogNorm>()?;
    m.add_class::<crate::norms::PowerNorm>()?;
    m.add_class::<crate::norms::SymLogNorm>()?;
    m.add_class::<crate::norms::AsinhNorm>()?;
    m.add_class::<crate::norms::TwoSlopeNorm>()?;
    m.add_class::<crate::norms::BoundaryNorm>()
}

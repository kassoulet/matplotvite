//! Plotting backend abstraction.
//!
//! The render pipeline validates the request, chooses a backend at compile
//! time and then reuses the shared rasterisers and encoders in `export`.
//! When both features are enabled, `ruviz` takes precedence.

#[cfg(feature = "ruviz")]
pub(crate) mod ruviz;

use crate::export::{Bbox, FigureDecorations, RenderOutput};
use crate::model::{FigureImage, Panel};

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_svg(
    size: (u32, u32),
    grid: (usize, usize),
    panels: &[Panel],
    figure_images: &[FigureImage],
    background: Option<crate::color::RGBAColor>,
    decorations: FigureDecorations<'_>,
    output: RenderOutput,
) -> Result<(String, Option<Bbox>), String> {
    #[cfg(feature = "ruviz")]
    {
        self::ruviz::render_svg(
            size,
            grid,
            panels,
            figure_images,
            background,
            decorations,
            output,
        )
    }
    #[cfg(all(feature = "plotters", not(feature = "ruviz")))]
    {
        crate::export::render_svg(
            size,
            grid,
            panels,
            figure_images,
            background,
            decorations,
            output,
        )
    }
    #[cfg(not(any(feature = "ruviz", feature = "plotters")))]
    {
        let _ = (
            size,
            grid,
            panels,
            figure_images,
            background,
            decorations,
            output,
        );
        Err("no plotting backend enabled; enable the `plotters` or `ruviz` feature".into())
    }
}

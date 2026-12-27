use ndarray::{Array1, Array2, ArrayD, ArrayView1, ArrayView2, ArrayViewD};

use crate::color::{Cmap, Color, RGBAColor};
#[cfg(feature = "python")]
use pyo3::FromPyObject;

/// Array data copied out of NumPy while the GIL is held. Owning the buffer
/// makes every panel `Send + Sync`, so rendering can run on Rayon threads (or
/// under `allow_threads`) without borrowing Python memory.
pub struct OwnedArray1(Array1<f64>);

impl OwnedArray1 {
    pub fn from_array(array: Array1<f64>) -> Self {
        Self(array)
    }
}

impl OwnedArray1 {
    pub fn as_array(&self) -> ArrayView1<'_, f64> {
        self.0.view()
    }
}

impl std::ops::Deref for OwnedArray1 {
    type Target = Array1<f64>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Default for OwnedArray1 {
    fn default() -> Self {
        Self(Array1::from_vec(Vec::new()))
    }
}

impl From<Vec<f64>> for OwnedArray1 {
    fn from(values: Vec<f64>) -> Self {
        Self(Array1::from_vec(values))
    }
}

pub struct OwnedArray2(Array2<f64>);

impl OwnedArray2 {
    pub fn from_array(array: Array2<f64>) -> Self {
        Self(array)
    }
}

impl OwnedArray2 {
    pub fn as_array(&self) -> ArrayView2<'_, f64> {
        self.0.view()
    }
}

impl std::ops::Deref for OwnedArray2 {
    type Target = Array2<f64>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

pub struct OwnedArrayD(ArrayD<f64>);

impl OwnedArrayD {
    pub fn from_array(array: ArrayD<f64>) -> Self {
        Self(array)
    }
}

impl OwnedArrayD {
    pub fn as_array(&self) -> ArrayViewD<'_, f64> {
        self.0.view()
    }
}

impl std::ops::Deref for OwnedArrayD {
    type Target = ArrayD<f64>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// How the figure should be rendered. Passed as one object so the PyO3
/// boundary keeps a short signature.
#[derive(Default)]
#[cfg_attr(feature = "python", derive(FromPyObject))]
pub struct RenderOptions {
    #[cfg_attr(feature = "python", pyo3(item))]
    pub format: String,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub transparent: bool,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub tight: bool,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub dpi: f64,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub facecolor: Option<Color>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub edgecolor: Option<Color>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub compression: Option<String>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub suptitle: String,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub suptitle_family: String,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub suptitle_size: f64,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub suptitle_x: f64,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub suptitle_y: f64,
    /// Figure-fraction text, drawn after the panels so it is never clipped.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub figure_texts: Vec<TextItem>,
    /// Images placed directly in figure pixel space, under every panel.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub figure_images: Vec<FigureImage>,
    /// Figure-level legend: its rows come from every panel, in axes order.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub figure_legend: Option<Legend>,
}

/// Figure-level title drawn above the panel grid.
pub struct Suptitle<'a> {
    pub text: &'a str,
    pub family: &'a str,
    pub size: f64,
    pub x: f64,
    pub y: f64,
}

/// PNG compression level selectable through `savefig(compression=...)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PngCompression {
    Fast,
    Default,
    Best,
}

impl PngCompression {
    pub fn parse(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "fast" => Some(Self::Fast),
            "default" => Some(Self::Default),
            "best" => Some(Self::Best),
            _ => None,
        }
    }

    pub fn to_png(self) -> png::Compression {
        match self {
            Self::Fast => png::Compression::Fast,
            Self::Default => png::Compression::Balanced,
            Self::Best => png::Compression::High,
        }
    }
}

/// How a line connects consecutive data points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DrawStyle {
    #[default]
    Normal,
    StepsPre,
    StepsMid,
    StepsPost,
}

impl DrawStyle {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "default" => Some(Self::Normal),
            "steps-pre" => Some(Self::StepsPre),
            "steps-mid" => Some(Self::StepsMid),
            "steps-post" => Some(Self::StepsPost),
            _ => None,
        }
    }

    pub fn is_step(self) -> bool {
        !matches!(self, Self::Normal)
    }
}

/// The stroke pattern used by a line or gridline.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum LineStyle {
    #[default]
    Solid,
    Dashed,
    Dotted,
    DashDot,
    Hidden,
    /// Matplotlib custom dashes: a start offset and on/off lengths in points.
    /// They scale with the line width unless `lines.scale_dashes` is off.
    Custom {
        offset: f64,
        pattern: Vec<f64>,
        scale_by_linewidth: bool,
    },
}

impl LineStyle {
    pub fn parse(value: &str) -> Option<Self> {
        let text = value.trim();
        if let Some(rest) = text.strip_prefix("custom:") {
            let (offset, rest) = rest.split_once(':')?;
            // A trailing `:fixed` marks a pattern that keeps its point lengths
            // when `lines.scale_dashes` is off.
            let (sequence, flags) = rest.split_once(':').unwrap_or((rest, ""));
            let scale_by_linewidth = !flags.trim().eq_ignore_ascii_case("fixed");
            let offset = offset.trim().parse::<f64>().ok()?;
            if !offset.is_finite() {
                return None;
            }
            let mut pattern: Vec<f64> = sequence
                .split(',')
                .map(|item| item.trim().parse::<f64>().ok())
                .collect::<Option<Vec<f64>>>()?;
            if pattern.is_empty()
                || pattern
                    .iter()
                    .any(|value| !value.is_finite() || *value < 0.0)
                || !pattern.iter().any(|value| *value > 0.0)
            {
                return None;
            }
            if !pattern.len().is_multiple_of(2) {
                let repeated = pattern.clone();
                pattern.extend(repeated);
            }
            return Some(Self::Custom {
                offset,
                pattern,
                scale_by_linewidth,
            });
        }
        match text.to_ascii_lowercase().as_str() {
            "-" | "solid" => Some(Self::Solid),
            "--" | "dashed" => Some(Self::Dashed),
            ":" | "dotted" => Some(Self::Dotted),
            "-." | "dashdot" => Some(Self::DashDot),
            "none" => Some(Self::Hidden),
            _ => None,
        }
    }

    pub fn is_hidden(&self) -> bool {
        matches!(self, Self::Hidden)
    }

    pub fn is_dashed(&self) -> bool {
        matches!(
            self,
            Self::Dashed | Self::Dotted | Self::DashDot | Self::Custom { .. }
        )
    }

    /// Dash and gap lengths in multiples of the line width.
    pub fn dash_pattern(&self) -> Option<(f64, f64)> {
        self.dash_array().map(|values| {
            let dash = values.first().copied().unwrap_or(0.0);
            let gap = values.get(1).copied().unwrap_or(dash);
            (dash, gap)
        })
    }

    /// Dash pattern in multiples of the line width, for any dash style.
    pub fn dash_array(&self) -> Option<Vec<f64>> {
        match self {
            Self::Dashed => Some(vec![3.7, 1.6]),
            Self::Dotted => Some(vec![1.0, 1.65]),
            Self::DashDot => Some(vec![6.4, 1.6]),
            Self::Custom { pattern, .. } => Some(pattern.clone()),
            Self::Solid | Self::Hidden => None,
        }
    }

    /// Dash pattern scaled by `line_width`, unless the style keeps its points.
    pub fn scaled_dash(&self, line_width: f64) -> Option<Vec<f64>> {
        let scale = self.dash_scale(line_width);
        self.dash_array()
            .map(|values| values.into_iter().map(|value| value * scale).collect())
    }

    /// Dash start offset, scaled like `scaled_dash`.
    pub fn scaled_dash_offset(&self, line_width: f64) -> f64 {
        match self {
            Self::Custom { offset, .. } => offset * self.dash_scale(line_width),
            _ => 0.0,
        }
    }

    fn dash_scale(&self, line_width: f64) -> f64 {
        match self {
            Self::Custom {
                scale_by_linewidth: false,
                ..
            } => 1.0,
            _ => line_width,
        }
    }
}

/// Marker symbols understood by the raster and vector renderers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Marker {
    #[default]
    None,
    Circle,
    Square,
    TriangleUp,
    TriangleDown,
    TriangleLeft,
    TriangleRight,
    Diamond,
    ThinDiamond,
    Cross,
    Plus,
    Point,
    Star,
    Hexagon1,
    Hexagon2,
    Pentagon,
    PlusFilled,
    X,
    Vline,
    Hline,
    Tick1,
    Tick2,
    Tick3,
    Tick4,
    Octagon,
}

impl Marker {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim() {
            "" | "none" | "None" => Some(Self::None),
            "o" => Some(Self::Circle),
            "s" => Some(Self::Square),
            "^" => Some(Self::TriangleUp),
            "v" => Some(Self::TriangleDown),
            "<" => Some(Self::TriangleLeft),
            ">" => Some(Self::TriangleRight),
            "D" => Some(Self::Diamond),
            "d" => Some(Self::ThinDiamond),
            "x" => Some(Self::Cross),
            "+" => Some(Self::Plus),
            "." => Some(Self::Point),
            "*" => Some(Self::Star),
            "h" => Some(Self::Hexagon1),
            "H" => Some(Self::Hexagon2),
            "p" => Some(Self::Pentagon),
            "P" => Some(Self::PlusFilled),
            "X" => Some(Self::X),
            "|" => Some(Self::Vline),
            "_" => Some(Self::Hline),
            "1" => Some(Self::Tick1),
            "2" => Some(Self::Tick2),
            "3" => Some(Self::Tick3),
            "4" => Some(Self::Tick4),
            "8" => Some(Self::Octagon),
            _ => None,
        }
    }

    pub fn is_none(self) -> bool {
        matches!(self, Self::None)
    }

    pub fn is_stroked(self) -> bool {
        matches!(self, Self::Cross | Self::Plus)
    }
}

/// One `plot` call, including its styling keywords.
#[derive(Default)]
#[cfg_attr(feature = "python", derive(FromPyObject))]
pub struct Series {
    #[cfg_attr(feature = "python", pyo3(item))]
    pub x: OwnedArray1,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub y: OwnedArray1,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub label: String,
    /// Creation stamp, so `legend(handles=...)` can name this artist; 0 when
    /// the caller does not track one.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub key: u32,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub color: Color,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub linestyle: LineStyle,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub linewidth: f64,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub marker: Marker,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub markersize: f64,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub mfc: Option<Color>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub mec: Option<Color>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub mew: f64,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub alpha: Option<f64>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub drawstyle: DrawStyle,
    /// SVG element id, emitted as a group around this artist's output.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub gid: String,
}

#[cfg_attr(feature = "python", derive(FromPyObject))]
pub struct TextBBox {
    #[cfg_attr(feature = "python", pyo3(item))]
    pub facecolor: Option<Color>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub edgecolor: Option<Color>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub alpha: f64,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub pad: f64,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub rounded: bool,
}

/// (x, y, text, color, font size, horizontal align, vertical align, bbox,
/// rotation in degrees, font family, offset in points).
pub type TextItem = (
    f64,
    f64,
    String,
    Color,
    f64,
    String,
    String,
    Option<TextBBox>,
    f64,
    String,
    (f64, f64),
);

/// (data, colormap, vmin, vmax, (left, right, bottom, top), origin-is-upper,
/// opacity, interpolation).
pub type ImageItem = (
    OwnedArrayD,
    Cmap,
    Option<f64>,
    Option<f64>,
    (f64, f64, f64, f64),
    bool,
    f64,
    String,
);

/// A `Figure.figimage`: its pixel array, colormap, opacity, origin and pixel
/// offsets from the lower-left corner of the figure.
pub type FigureImage = (
    OwnedArrayD,
    Cmap,
    Option<f64>,
    Option<f64>,
    f64,
    bool,
    i64,
    i64,
);

/// (text, xy, xytext, color, font size, font family).
pub type Annotation = (String, (f64, f64), Option<(f64, f64)>, Color, f64, String);

/// (x, y, yerr-lo, yerr-hi, xerr-lo, xerr-hi, color, cap half-width in px).
pub type ErrorItem = (
    OwnedArray1,
    OwnedArray1,
    OwnedArray1,
    OwnedArray1,
    OwnedArray1,
    OwnedArray1,
    Color,
    f64,
);

/// (colormap, vmin, vmax, label, log scale, display limits, log base,
/// orientation, extend, rectangular extensions, extension fraction): a
/// gradient strip panel.
pub type ColorbarItem = (
    Cmap,
    f64,
    f64,
    String,
    bool,
    Option<(f64, f64)>,
    f64,
    String,
    String,
    bool,
    f64,
    bool,
);

/// One `scatter` call: per-point sizes and either per-point colours or values
/// mapped through `cmap`.
#[cfg_attr(feature = "python", derive(FromPyObject))]
pub struct Scatter {
    #[cfg_attr(feature = "python", pyo3(item))]
    pub x: OwnedArray1,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub y: OwnedArray1,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub sizes: OwnedArray1,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub values: Option<OwnedArray1>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub cmap: Cmap,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub clim: Option<(f64, f64)>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub colors: Vec<Color>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub marker: Marker,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub alpha: f64,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub label: String,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub key: u32,
}

/// The axes measurement used to turn quiver vector lengths into pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QuiverUnits {
    #[default]
    Width,
    Height,
    Dots,
    Inches,
    X,
    Y,
    Xy,
}

impl QuiverUnits {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "width" => Some(Self::Width),
            "height" => Some(Self::Height),
            "dots" => Some(Self::Dots),
            "inches" => Some(Self::Inches),
            "x" => Some(Self::X),
            "y" => Some(Self::Y),
            "xy" => Some(Self::Xy),
            _ => None,
        }
    }
}

/// One `quiver` call: arrow tails, vector components and styling.
#[cfg_attr(feature = "python", derive(FromPyObject))]
pub struct Arrow {
    #[cfg_attr(feature = "python", pyo3(item))]
    pub x: OwnedArray1,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub y: OwnedArray1,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub u: OwnedArray1,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub v: OwnedArray1,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub colors: Vec<Color>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub scale: Option<f64>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub units: QuiverUnits,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub scale_units: Option<QuiverUnits>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub angles: String,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub width: Option<f64>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub headwidth: f64,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub headlength: f64,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub headaxislength: f64,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub pivot: String,
}

/// (x, y, z, levels, linewidths, colors, colormap, filled, opacity, hatches).
///
/// `hatches` holds one hatch string per level, cycled from the caller's list;
/// an empty string draws no hatch for that level.
pub type ContourItem = (
    OwnedArray1,
    OwnedArray1,
    OwnedArray2,
    Vec<f64>,
    Vec<f64>,
    Vec<Color>,
    Cmap,
    bool,
    f64,
    Vec<String>,
);

#[derive(Default)]
#[cfg_attr(feature = "python", derive(FromPyObject))]
pub struct TickStyle {
    #[cfg_attr(feature = "python", pyo3(item))]
    pub labelsize: f64,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub length: f64,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub width: f64,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub color: Option<Color>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub labelcolor: Option<Color>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub rotation: f64,
}

#[derive(Default)]
#[cfg_attr(feature = "python", derive(FromPyObject))]
pub struct Ticks {
    #[cfg_attr(feature = "python", pyo3(item))]
    pub xticks: Option<Vec<f64>>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub xticklabels: Option<Vec<String>>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub yticks: Option<Vec<f64>>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub yticklabels: Option<Vec<String>>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub xstyle: TickStyle,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub ystyle: TickStyle,
    /// Shared axes hide the inner tick labels, matching matplotlib.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub hide_xlabels: bool,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub hide_ylabels: bool,
    /// `"left"` or `"right"` forces the y tick side; empty keeps the default.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub yside: String,
}

/// One collected legend row; icons match the artist that registered it.
#[derive(Clone)]
pub enum LegendSwatch {
    /// A dash pattern in pixels keeps the artist's dashes so style groups stay
    /// apart in the legend; `None` draws a solid line.
    Line(RGBAColor, u32, Option<Vec<f64>>),
    LineMarker(RGBAColor, u32, Option<Vec<f64>>, Marker),
    Marker(RGBAColor, Marker),
    Rect(RGBAColor),
    Collection(RGBAColor),
}

/// One collected legend row; the key is the creation stamp of the artist that
/// registered it, so two rows can name the same artist.
#[derive(Clone)]
pub struct LegendEntry {
    pub label: String,
    pub swatch: LegendSwatch,
    pub key: u32,
}

/// One row `legend(handles=...)` asks for: the artist's creation stamp, and the
/// label the plan expects for the case where the stamp is not known.
#[derive(Clone, Default)]
#[cfg_attr(feature = "python", derive(FromPyObject))]
pub struct LegendRow {
    #[cfg_attr(feature = "python", pyo3(item))]
    pub key: u32,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub label: String,
}

#[derive(Default)]
#[cfg_attr(feature = "python", derive(FromPyObject))]
pub struct Legend {
    #[cfg_attr(feature = "python", pyo3(item))]
    pub family: String,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub show: bool,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub loc: String,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub ncol: usize,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub frameon: bool,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub fontsize: f64,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub title: String,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub title_fontsize: f64,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub anchor: Option<(f64, f64)>,
    /// Labels supplied directly to `legend(labels)`; they replace artist labels.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub labels: Vec<String>,
    /// The drawn artists in creation order, as Matplotlib lists them.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub order: Vec<LegendRow>,
    /// True when the labels came from `legend(handles=...)`: list those artists
    /// only, and drop the ones it did not name.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub explicit: bool,
}

impl Legend {
    /// The plotters legend only covers the upper-right layout; every placement
    /// (including the scored `"best"` one) goes through the manual renderer.
    pub fn is_custom(&self) -> bool {
        self.loc == "best"
            || self.ncol > 1
            || !self.frameon
            || !self.title.is_empty()
            || self.anchor.is_some()
            || (self.fontsize - 10.0).abs() > 0.01
    }
}

/// Keep the rows a legend asks for, in the order it asks for them.
///
/// `legend(handles=...)` lists exactly the rows it was given, in its own order.
/// A row names its artist by creation stamp, so the same handle twice fills two
/// rows; a stamp the model does not carry falls back to the first free entry
/// that has the row's label.
pub(crate) fn legend_rows(entries: &mut Vec<LegendEntry>, legend: &Legend) {
    let kind = |entry: &LegendEntry| match &entry.swatch {
        LegendSwatch::Line(..) | LegendSwatch::LineMarker(..) | LegendSwatch::Marker(..) => 0,
        LegendSwatch::Rect(_) => 1,
        LegendSwatch::Collection(_) => 2,
    };
    if legend.explicit {
        let mut taken = vec![false; entries.len()];
        let mut rows: Vec<LegendEntry> = Vec::with_capacity(legend.order.len());
        for wanted in &legend.order {
            let mut slot = None;
            if wanted.key != 0 {
                slot = (0..entries.len()).find(|&i| !taken[i] && entries[i].key == wanted.key);
                // The stamp is taken: the same handle again, so repeat its row.
                if slot.is_none() {
                    slot = (0..entries.len()).find(|&i| entries[i].key == wanted.key);
                }
            }
            if slot.is_none() {
                slot = (0..entries.len()).find(|&i| !taken[i] && entries[i].label == wanted.label);
            }
            let Some(slot) = slot else {
                continue;
            };
            taken[slot] = true;
            rows.push(entries[slot].clone());
        }
        *entries = rows;
    } else {
        entries.sort_by_key(|entry| {
            let seen = legend.order.iter().position(|row| row.label == entry.label);
            (seen.unwrap_or(usize::MAX), kind(entry))
        });
    }
    if legend.labels.is_empty() {
        // Matplotlib hides artists whose label starts with an underscore from
        // automatic legends (`_nolegend_` is the common sentinel).
        entries.retain(|entry| !entry.label.starts_with('_'));
    } else {
        for (entry, label) in entries.iter_mut().zip(&legend.labels) {
            entry.label = label.clone();
        }
    }
}

#[derive(Default)]
#[cfg_attr(feature = "python", derive(FromPyObject))]
pub struct Grid {
    #[cfg_attr(feature = "python", pyo3(item))]
    pub show: bool,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub color: Option<Color>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub linewidth: Option<f64>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub alpha: Option<f64>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub linestyle: Option<LineStyle>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub axis: String,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub minor_show: bool,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub minor_color: Option<Color>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub minor_linewidth: Option<f64>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub minor_alpha: Option<f64>,
}

/// One axis of a panel: limits, scale flags and label presentation.
#[derive(Default)]
#[cfg_attr(feature = "python", derive(FromPyObject))]
pub struct AxisSpec {
    /// Explicit `(low, high)` limits; `None` autoscales the axis.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub lim: Option<(f64, f64)>,
    /// Evenly spaced `log_base` data values, drawn on a log scale.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub log: bool,
    /// Symmetric-log scale: linear inside `±symlog_linthresh`.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub symlog: bool,
    /// Logit scale: probabilities mapped through `log(p / (1 - p))`.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub logit: bool,
    /// Asinh scale: smooth log-like scaling, linear near zero.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub asinh: bool,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub symlog_linthresh: f64,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub asinh_linear_width: f64,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub label: String,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub label_size: Option<f64>,
    /// Explicit axis-label colours; `None` follows the axes foreground.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub label_color: Option<Color>,
    /// Per-axis label font; `None` follows the panel family.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub label_family: Option<String>,
}

#[derive(Default)]
#[cfg_attr(feature = "python", derive(FromPyObject))]
pub struct Panel {
    /// Fingerprint from the Python layer; empty disables the fragment cache.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub cache_key: String,
    /// Font family for this panel's text, resolved from `rcParams["font.family"]`.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub font_family: String,
    /// Per-artist overrides; `None` follows `font_family`.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub title_family: Option<String>,
    /// Effective output resolution, used to convert point sizes to pixels.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub dpi: f64,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub pos: usize, // row-major cell index
    #[cfg_attr(feature = "python", pyo3(item))]
    pub series: Vec<Series>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub title: String,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub title_size: Option<f64>,
    /// The x and y axes: limits, scale flags and label presentation.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub x: AxisSpec,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub y: AxisSpec,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub legend: Legend,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub texts: Vec<TextItem>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub images: Vec<ImageItem>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub annotations: Vec<Annotation>,
    /// `None` is matplotlib's "auto"; a number is the y-unit/x-unit scale
    /// (1.0 == "equal").
    #[cfg_attr(feature = "python", pyo3(item))]
    pub aspect: Option<f64>,
    /// `set_adjustable("datalim")`: widen the data limits instead of
    /// shrinking the plot area to reach `aspect`.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub aspect_datalim: bool,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub contours: Vec<ContourItem>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub errors: Vec<ErrorItem>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub scatter: Vec<Scatter>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub arrows: Vec<Arrow>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub bars: Vec<Bar>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub bands: Vec<Band>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub grid: Grid,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub ticks: Ticks,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub log_base: f64,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub colorbar: Option<ColorbarItem>,
    /// Figure-fraction `(x, y, width, height)` of the colorbar strip; `None`
    /// lets the backend reserve its own strip beside the plot area.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub colorbar_bounds: Option<(f64, f64, f64, f64)>,
    /// `axis("off")`: keep the data, drop axes, ticks and tick labels.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub axis_off: bool,
    /// Axes background and the colour used for titles, labels and ticks.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub facecolor: Option<Color>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub foreground: Option<Color>,
    /// Figure-fraction `(x, y, width, height)`; `None` uses the grid cell.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub bounds: Option<(f64, f64, f64, f64)>,
    /// Figure-fraction `(x, y, width, height)` of the exact plotting area
    /// inside `bounds`; `None` lets the backend choose its own margins.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub plot_bounds: Option<(f64, f64, f64, f64)>,
    /// The bounds are a precise plotting rectangle (`add_axes`/inset), not a
    /// panel that still needs the roomier label margins.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub axes_bounds: bool,
    /// Empty for a normal axes, `"y"` for `twinx`, `"x"` for `twiny`.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub twin: String,
    /// Gap reserved for the twin axis labels, as a figure-width fraction.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub twin_gap: f64,
    /// Side that reserves label room for a twin axis, on both panels.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub twin_reserve: String,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub patches: Vec<ArtistPatch>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub collections: Vec<ArtistCollection>,
}

// Panels own their array data, so `Send + Sync` is derived automatically and
// rendering can safely leave the GIL.

/// A patch added through `add_patch`, reduced to simple data-space geometry.
#[cfg_attr(feature = "python", derive(FromPyObject))]
pub struct ArtistPatch {
    #[cfg_attr(feature = "python", pyo3(item))]
    pub kind: String,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub x: f64,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub y: f64,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub width: f64,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub height: f64,
    /// Flattened xy pairs for `kind == "polygon"`.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub points: Vec<f64>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub facecolor: Option<Color>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub edgecolor: Option<Color>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub linewidth: f64,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub alpha: f64,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub gid: String,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub label: String,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub key: u32,
}

/// A collection added through `add_collection`: point offsets and/or polylines.
#[cfg_attr(feature = "python", derive(FromPyObject))]
pub struct ArtistCollection {
    #[cfg_attr(feature = "python", pyo3(item))]
    pub points: Vec<f64>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub segments: Vec<Vec<f64>>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub sizes: Vec<f64>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub colors: Vec<Color>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub marker: Marker,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub alpha: f64,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub linewidth: f64,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub label: String,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub key: u32,
}

/// One `bar`/`barh` call: axis-aligned rectangles in data coordinates.
#[cfg_attr(feature = "python", derive(FromPyObject))]
pub struct Bar {
    #[cfg_attr(feature = "python", pyo3(item))]
    pub left: OwnedArray1,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub bottom: OwnedArray1,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub width: OwnedArray1,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub height: OwnedArray1,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub colors: Vec<Color>,
    /// One edge colour per bar; a shorter list cycles.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub edgecolor: Option<Vec<Color>>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub alpha: Option<f64>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub label: String,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub key: u32,
}

/// One closed filled area (`fill_between`/`fill`) in data coordinates.
#[cfg_attr(feature = "python", derive(FromPyObject))]
pub struct Band {
    #[cfg_attr(feature = "python", pyo3(item))]
    pub x: OwnedArray1,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub y: OwnedArray1,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub color: Color,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub alpha: Option<f64>,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub label: String,
    #[cfg_attr(feature = "python", pyo3(item))]
    pub key: u32,
    /// Number of closed rings packed into `x`/`y`; zero means one polygon.
    #[cfg_attr(feature = "python", pyo3(item))]
    pub cells: usize,
    /// Six hex digits per cell when `cells > 0` (hexbin's per-cell colours).
    #[cfg_attr(feature = "python", pyo3(item))]
    pub cell_colors: String,
    /// SVG element id for the filled area (pie wedges use this).
    #[cfg_attr(feature = "python", pyo3(item))]
    pub gid: String,
}

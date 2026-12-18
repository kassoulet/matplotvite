use std::sync::{Arc, OnceLock};

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
#[cfg(feature = "plotters")]
use plotters::style::FontStyle;

// DejaVu Sans (Bitstream Vera licence, see assets/fonts/LICENSE_DEJAVU.txt)
// is Matplotlib's default sans-serif face. Geist remains the serif/mono face.
static FONT_SANS: &[u8] = include_bytes!("../../../assets/fonts/DejaVuSans.ttf");
static FONT_SANS_BOLD: &[u8] = include_bytes!("../../../assets/fonts/DejaVuSans-Bold.ttf");
// Geist (OFL, see assets/fonts/LICENSE_GEIST_OFL.txt)
static FONT_SERIF: &[u8] = include_bytes!("../../../assets/fonts/GeistSerif-Regular.ttf");
static FONT_MONO: &[u8] = include_bytes!("../../../assets/fonts/GeistMono-Regular.ttf");

/// Font stack written into SVG text. The embedded face comes first so viewers
/// with DejaVu Sans (including cairosvg on Linux) draw the same glyphs as the
/// PNG/PDF backends, notably U+2212 MINUS SIGN, which some generic sans-serif
/// fallbacks (Noto Sans here) do not contain. The generic entry keeps the SVG
/// portable when the named face is unavailable.
pub const SANS_FAMILY: &str = "DejaVu Sans, sans-serif";

/// Advance width of `text` at `px`, using the embedded DejaVu Sans metrics.
/// Falls back to the old character-count estimate if the font cannot load.
pub fn text_width(text: &str, px: f64) -> f64 {
    let px = px.max(1.0) as f32;
    static SANS_FONT: OnceLock<Option<FontRef<'static>>> = OnceLock::new();
    let Some(font) = SANS_FONT
        .get_or_init(|| FontRef::try_from_slice(FONT_SANS).ok())
        .as_ref()
    else {
        return text.chars().count() as f64 * px as f64 * 0.55;
    };
    let scaled = font.as_scaled(PxScale::from(px));
    text.chars()
        .map(|ch| scaled.h_advance(font.glyph_id(ch)) as f64)
        .sum()
}

/// One of the embedded families ruviz text layout can use.
#[cfg(feature = "ruviz")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RuvizFontFace {
    Sans,
    Serif,
    Mono,
}

/// Pick the embedded family a CSS family value asks for; unknown names fall
/// back to the default sans face, like `panel_font_family`.
#[cfg(feature = "ruviz")]
pub(crate) fn ruviz_font_face(family: &str) -> RuvizFontFace {
    let name = family.trim().to_ascii_lowercase();
    if name == "serif" || name.contains("geist serif") {
        RuvizFontFace::Serif
    } else if name == "monospace" || name == "mono" || name.contains("geist mono") {
        RuvizFontFace::Mono
    } else {
        RuvizFontFace::Sans
    }
}

/// Register only the embedded faces the figure uses with ruviz's text system.
///
/// Each `register_font_bytes` call rebuilds ruviz's font database (including a
/// system font scan), so registering faces a figure never names cost tens of
/// milliseconds on the first save of every process.
#[cfg(feature = "ruviz")]
pub(crate) fn register_ruviz_fonts<'a>(families: impl IntoIterator<Item = &'a str>) {
    let mut wanted = [false; 3];
    for family in families {
        wanted[ruviz_font_face(family) as usize] = true;
    }
    if !wanted.iter().any(|&want| want) {
        wanted[RuvizFontFace::Sans as usize] = true;
    }
    static SANS: std::sync::Once = std::sync::Once::new();
    static SERIF: std::sync::Once = std::sync::Once::new();
    static MONO: std::sync::Once = std::sync::Once::new();
    if wanted[RuvizFontFace::Sans as usize] {
        SANS.call_once(|| {
            let _ = ruviz::render::register_font_bytes(FONT_SANS.to_vec());
        });
    }
    if wanted[RuvizFontFace::Serif as usize] {
        SERIF.call_once(|| {
            let _ = ruviz::render::register_font_bytes(FONT_SERIF.to_vec());
        });
    }
    if wanted[RuvizFontFace::Mono as usize] {
        MONO.call_once(|| {
            let _ = ruviz::render::register_font_bytes(FONT_MONO.to_vec());
        });
    }
}

/// Register fonts into plotters (for SVG text element names) — called once.
#[cfg(feature = "plotters")]
pub fn register_plotters_fonts() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        // The SVG backend prints the family verbatim, so the stack name is a
        // registration key as well as the CSS value.
        for family in [SANS_FAMILY, "sans-serif"] {
            let _ = plotters::style::register_font(family, FontStyle::Normal, FONT_SANS);
            let _ = plotters::style::register_font(family, FontStyle::Bold, FONT_SANS_BOLD);
        }
        let fonts: &[(&str, &[u8])] = &[
            ("serif", FONT_SERIF),
            ("monospace", FONT_MONO),
            ("Geist Serif", FONT_SERIF),
            ("Geist Mono", FONT_MONO),
        ];
        for (name, bytes) in fonts {
            let _ = plotters::style::register_font(name, FontStyle::Normal, bytes);
        }
    });
}

/// Fonts for the `usvg` bundled with `svg2pdf` (a different major version than
/// the one used for rasterisation), loaded with the same embedded faces.
pub fn pdf_fontdb() -> Arc<svg2pdf::usvg::fontdb::Database> {
    static FONTDB: OnceLock<Arc<svg2pdf::usvg::fontdb::Database>> = OnceLock::new();
    FONTDB
        .get_or_init(|| {
            let mut db = svg2pdf::usvg::fontdb::Database::new();
            db.load_font_data(FONT_SANS.to_vec());
            db.load_font_data(FONT_SANS_BOLD.to_vec());
            db.load_font_data(FONT_SERIF.to_vec());
            db.load_font_data(FONT_MONO.to_vec());
            db.set_sans_serif_family("DejaVu Sans");
            db.set_serif_family("Geist Serif");
            db.set_monospace_family("Geist Mono");
            Arc::new(db)
        })
        .clone()
}

/// Options for the `usvg` bundled with `svg2pdf`.
pub fn pdf_options() -> svg2pdf::usvg::Options<'static> {
    svg2pdf::usvg::Options {
        fontdb: pdf_fontdb(),
        ..Default::default()
    }
}

/// Build a fontdb loaded with our embedded faces (for resvg rasterisation).
pub fn build_fontdb() -> usvg::fontdb::Database {
    let mut db = usvg::fontdb::Database::new();
    db.load_font_data(FONT_SANS.to_vec());
    db.load_font_data(FONT_SANS_BOLD.to_vec());
    db.load_font_data(FONT_SERIF.to_vec());
    db.load_font_data(FONT_MONO.to_vec());
    // Map CSS generic families to the embedded faces
    db.set_sans_serif_family("DejaVu Sans");
    db.set_serif_family("Geist Serif");
    db.set_monospace_family("Geist Mono");
    db
}

/// The embedded font database is immutable, so build it once per process.
pub fn fontdb() -> Arc<usvg::fontdb::Database> {
    static FONTDB: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    FONTDB.get_or_init(|| Arc::new(build_fontdb())).clone()
}

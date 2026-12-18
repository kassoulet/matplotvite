use crate::cmap_data::lookup;

/// Straight-alpha RGBA colour used by the model and by every backend.
///
/// This replaces the public `plotters::RGBAColor` type that used to leak
/// through the model API, so a build with only the `ruviz` feature does not
/// need `plotters` at all.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RGBAColor(pub u8, pub u8, pub u8, pub f64);

impl RGBAColor {
    /// Blend this colour toward its alpha channel by `amount` in `0..=1`.
    pub fn mix(self, amount: f64) -> Self {
        Self(self.0, self.1, self.2, self.3 * amount.clamp(0.0, 1.0))
    }

    #[cfg(feature = "plotters")]
    pub fn to_plotters(self) -> plotters::prelude::RGBAColor {
        plotters::prelude::RGBAColor(self.0, self.1, self.2, self.3)
    }

    #[cfg(feature = "plotters")]
    pub fn filled(self) -> plotters::style::ShapeStyle {
        plotters::prelude::Color::filled(&self.to_plotters())
    }

    #[cfg(feature = "plotters")]
    pub fn stroke_width(self, width: u32) -> plotters::style::ShapeStyle {
        plotters::prelude::Color::stroke_width(&self.to_plotters(), width)
    }
}

#[cfg(feature = "plotters")]
impl plotters::style::Color for RGBAColor {
    fn to_backend_color(&self) -> plotters_backend::BackendColor {
        plotters::style::Color::to_backend_color(&self.to_plotters())
    }

    fn rgb(&self) -> (u8, u8, u8) {
        (self.0, self.1, self.2)
    }

    fn alpha(&self) -> f64 {
        self.3
    }
}

/// A parsed colour. Unknown names use the historical matplotlib-blue fallback.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color(pub RGBAColor);

impl Color {
    pub fn parse(value: &str) -> Self {
        Self(color(value))
    }

    pub fn rgba(self) -> RGBAColor {
        self.0
    }
}

impl Default for Color {
    fn default() -> Self {
        Self(RGBAColor(31, 119, 180, 1.0))
    }
}

/// Parse a normalised colour (`#rgb`, `#rrggbb`, `#rrggbbaa`) or a legacy name.
/// "none"/"transparent" become fully transparent so callers can draw them
/// without special-casing.
pub fn color(s: &str) -> RGBAColor {
    let raw = s.trim();
    let lower = raw.to_ascii_lowercase();
    if lower == "none" || lower == "transparent" {
        return RGBAColor(0, 0, 0, 0.0);
    }
    let named = match lower.as_str() {
        "red" | "r" => Some("ff0000"),
        "green" | "g" => Some("008000"),
        "blue" | "b" => Some("0000ff"),
        "orange" => Some("ffa500"),
        "black" | "k" => Some("000000"),
        "white" | "w" => Some("ffffff"),
        "cyan" | "c" => Some("00ffff"),
        "magenta" | "m" => Some("ff00ff"),
        "yellow" | "y" => Some("ffff00"),
        "grey" | "gray" => Some("808080"),
        _ => None,
    };
    let h = named
        .unwrap_or(raw)
        .trim_start_matches('#')
        .to_ascii_lowercase();
    let valid = h.chars().all(|c| c.is_ascii_hexdigit());
    let expand = |ch: char| {
        let v = ch.to_digit(16).unwrap_or(1) as u8;
        v * 16 + v
    };
    let byte = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0);
    if !valid {
        return RGBAColor(31, 119, 180, 1.0);
    }
    match h.len() {
        3 => {
            let chars: Vec<char> = h.chars().collect();
            RGBAColor(expand(chars[0]), expand(chars[1]), expand(chars[2]), 1.0)
        }
        6 => RGBAColor(byte(0), byte(2), byte(4), 1.0),
        8 => RGBAColor(byte(0), byte(2), byte(4), byte(6) as f64 / 255.0),
        _ => RGBAColor(31, 119, 180, 1.0),
    }
}

/// A parsed colormap name, including its optional `_r` reversal.
///
/// Unknown names fall back to viridis, matching the renderer's previous
/// behaviour for custom Python colormaps the Rust registry does not contain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cmap {
    name: &'static str,
    reversed: bool,
}

impl Cmap {
    /// Colormap name for the ruviz backend, including `_r` for reversals.
    pub fn name(self) -> String {
        if self.reversed {
            format!("{}_r", self.name)
        } else {
            self.name.to_string()
        }
    }

    pub fn parse(value: &str) -> Self {
        let text = value.trim();
        let (base, reversed) = match text.strip_suffix("_r") {
            Some(base) => (base, true),
            None => (text, false),
        };
        let name = lookup(base)
            .or_else(|| lookup("viridis"))
            .map(|def| def.name)
            .unwrap_or("");
        Self { name, reversed }
    }

    /// The full registry colour table in ascending order, reversed when
    /// requested. Empty when the name is not in the registry.
    pub fn rgb_table(self) -> Vec<[u8; 3]> {
        let Some(def) = lookup(self.name) else {
            return Vec::new();
        };
        let mut table = def.colors.clone();
        if self.reversed {
            table.reverse();
        }
        table
    }

    /// One matplotlib colormap lookup, clamped to the sampled LUT.
    pub fn sample(self, t: f64) -> [u8; 4] {
        // If the registry itself is empty, return opaque black rather than
        // panicking on user input.
        let Some(def) = lookup(self.name) else {
            return [0, 0, 0, 255];
        };
        let n = def.colors.len();
        if n == 0 {
            return [0, 0, 0, 255];
        }
        let t = if t.is_finite() {
            t.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let mut index = (t * n as f64) as usize;
        if index >= n {
            index = n - 1;
        }
        if self.reversed {
            index = n - 1 - index;
        }
        let color = def.colors[index];
        [color[0], color[1], color[2], 255]
    }
}

#[cfg(test)]
mod tests {
    use super::{color, Cmap, Color, RGBAColor};

    #[test]
    fn hex_colours_expand_to_rgba() {
        assert_eq!(color("#f00"), RGBAColor(255, 0, 0, 1.0));
        assert_eq!(color("#3366CC"), RGBAColor(51, 102, 204, 1.0));
        assert_eq!(color("#3366cc80"), RGBAColor(51, 102, 204, 128.0 / 255.0));
    }

    #[test]
    fn names_transparency_and_malformed_values_are_normalised() {
        assert_eq!(color("RED"), RGBAColor(255, 0, 0, 1.0));
        assert_eq!(color(" r "), RGBAColor(255, 0, 0, 1.0));
        assert_eq!(color("gray"), RGBAColor(128, 128, 128, 1.0));
        assert_eq!(color("none"), RGBAColor(0, 0, 0, 0.0));
        assert_eq!(color("transparent"), RGBAColor(0, 0, 0, 0.0));
        assert_eq!(color("#zzzzzz"), RGBAColor(31, 119, 180, 1.0));
        assert_eq!(color("#abcd"), RGBAColor(31, 119, 180, 1.0));
        assert_eq!(color("rebeccapurple"), RGBAColor(31, 119, 180, 1.0));
    }

    #[test]
    fn parsed_colours_keep_their_rgba() {
        assert_eq!(Color::parse("#123456").rgba(), RGBAColor(18, 52, 86, 1.0));
        assert_eq!(Color::default().rgba(), RGBAColor(31, 119, 180, 1.0));
    }

    #[test]
    fn colormaps_reverse_clamp_and_fall_back_to_viridis() {
        let plain = Cmap::parse("viridis");
        let reversed = Cmap::parse("viridis_r");
        let low = plain.sample(0.0);
        let high = plain.sample(1.0);
        assert_ne!(low, high);
        assert_eq!(reversed.sample(0.0), high);
        assert_eq!(reversed.sample(1.0), low);
        assert_eq!(plain.sample(-5.0), low);
        assert_eq!(plain.sample(9.0), high);
        assert_eq!(plain.sample(f64::NAN), low);
        // Unknown and empty names fall back to viridis; `_r` survives trimming.
        assert_eq!(Cmap::parse("no-such-map").sample(0.0), low);
        assert_eq!(Cmap::parse("").sample(0.0), low);
        assert_eq!(Cmap::parse(" viridis_r ").sample(1.0), low);
    }

    #[test]
    fn colormap_tables_reverse_with_the_lookup() {
        let plain = Cmap::parse("RdBu").rgb_table();
        let reversed = Cmap::parse("RdBu_r").rgb_table();
        assert!(plain.len() > 1);
        assert_eq!(reversed.len(), plain.len());
        let mut expected = plain.clone();
        expected.reverse();
        assert_eq!(reversed, expected);
        assert_eq!(Cmap::parse("RdBu").sample(0.0)[..3], plain[0]);
    }
}

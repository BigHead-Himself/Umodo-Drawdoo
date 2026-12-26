//! The readout at the tips bar's right end (2026-12-26): the colour under the pointer, and the length of the curve
//! from the active point to the selected point farthest from it (`Editor::selected_length`). F6's menu chooses which
//! ways of writing the colour show beside HSV, and which one vkC0+C copies.

use crate::editor::rgb_to_hsv;
use serde::{Deserialize, Serialize};

/// A way of writing a colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColorFormat {
    #[default]
    Hsv,
    Rgb,
    Hex,
    Hsl,
}

impl ColorFormat {
    pub const ALL: [ColorFormat; 4] = [ColorFormat::Hsv, ColorFormat::Rgb, ColorFormat::Hex, ColorFormat::Hsl];

    pub fn label(self) -> &'static str {
        match self {
            ColorFormat::Hsv => "HSV",
            ColorFormat::Rgb => "RGB",
            ColorFormat::Hex => "HEX",
            ColorFormat::Hsl => "HSL",
        }
    }

    /// The colour written this way, as the bar shows it and vkC0+C copies it: "210, 45, 80" (hue 0 to 360, the
    /// others 0 to 100), "112, 160, 204", "#70a0cc" (as the eyedropper writes it).
    pub fn text(self, c: [u8; 3]) -> String {
        let three = |v: [f64; 3]| format!("{:.0}, {:.0}, {:.0}", v[0], v[1], v[2]);
        match self {
            ColorFormat::Hsv => three(rgb_to_hsv(c[0], c[1], c[2])),
            ColorFormat::Rgb => format!("{}, {}, {}", c[0], c[1], c[2]),
            ColorFormat::Hex => format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]),
            ColorFormat::Hsl => three(rgb_to_hsl(c[0], c[1], c[2])),
        }
    }

    /// The widest text it can give: its place in the bar, so nothing moves as the colour changes.
    pub fn widest(self) -> &'static str {
        match self {
            ColorFormat::Hsv | ColorFormat::Hsl => "360, 100, 100",
            ColorFormat::Rgb => "255, 255, 255",
            ColorFormat::Hex => "#dddddd",
        }
    }
}

/// F6's settings of it (kept in prefs.json as "readout"). HSV always shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Readout {
    pub rgb: bool,
    pub hex: bool,
    pub hsl: bool,
    /// What vkC0+C copies.
    pub copy: ColorFormat,
}

impl Default for Readout {
    fn default() -> Readout {
        Readout { rgb: true, hex: false, hsl: false, copy: ColorFormat::Hsv }
    }
}

impl Readout {
    pub fn shows(&self, f: ColorFormat) -> bool {
        match f {
            ColorFormat::Hsv => true,
            ColorFormat::Rgb => self.rgb,
            ColorFormat::Hex => self.hex,
            ColorFormat::Hsl => self.hsl,
        }
    }

    /// The ways that show, in their order.
    pub fn shown(&self) -> Vec<ColorFormat> {
        ColorFormat::ALL.into_iter().filter(|f| self.shows(*f)).collect()
    }

    pub fn toggle(&mut self, f: ColorFormat) {
        match f {
            ColorFormat::Hsv => {}
            ColorFormat::Rgb => self.rgb = !self.rgb,
            ColorFormat::Hex => self.hex = !self.hex,
            ColorFormat::Hsl => self.hsl = !self.hsl,
        }
    }
}

/// Red, green, blue (0-255) as hue 0-360, saturation and lightness 0-100.
pub fn rgb_to_hsl(r: u8, g: u8, b: u8) -> [f64; 3] {
    let h = rgb_to_hsv(r, g, b)[0];
    let (max, min) = (r.max(g).max(b) as f64 / 255.0, r.min(g).min(b) as f64 / 255.0);
    let l = (max + min) / 2.0;
    let s = if max - min <= 1e-12 { 0.0 } else { (max - min) / (1.0 - (2.0 * l - 1.0).abs()) };
    [h, s * 100.0, l * 100.0]
}

/// The colour below a black layer of alpha 1 (the drawing window's veil, which takes the clicks): Windows shows it a
/// little darker (white as 254), so a copy of the screen is not quite what the program below shows. Exact but for
/// one value of the 256 (127 and 128 come out alike).
pub fn unveiled(c: [u8; 3]) -> [u8; 3] {
    c.map(|v| ((v as u32 * 255 + 127) / 254).min(255) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_is_written_each_way() {
        let all = |c| ColorFormat::ALL.map(|f| f.text(c));
        assert_eq!(all([112, 160, 204]), ["209, 45, 80", "112, 160, 204", "#70a0cc", "209, 47, 62"]);
        assert_eq!(all([255, 0, 0]), ["0, 100, 100", "255, 0, 0", "#ff0000", "0, 100, 50"]);
        assert_eq!(all([255, 255, 255]), ["0, 0, 100", "255, 255, 255", "#ffffff", "0, 0, 100"]);
        assert_eq!(all([0, 0, 0]), ["0, 0, 0", "0, 0, 0", "#000000", "0, 0, 0"]);
        // No longer than the room kept for it.
        for c in [[255, 0, 1], [200, 255, 255], [128, 100, 199]] {
            for f in ColorFormat::ALL {
                assert!(f.text(c).len() <= f.widest().len(), "{f:?} {}", f.text(c));
            }
        }
    }

    #[test]
    fn the_veil_is_taken_off() {
        // As Windows blends it: c * 254 / 255, rounded (tested on the screen with all 256 greys, 2026-12-26).
        let veiled = |c: u32| ((c * 254 * 2 + 255) / (255 * 2)) as u8;
        for c in 0..=255u32 {
            let back = unveiled([veiled(c); 3])[0] as u32;
            assert!(back == c || (c == 127 && back == 128), "{c} comes back as {back}");
        }
    }

    #[test]
    fn hsv_always_shows_and_old_prefs_read_as_the_defaults() {
        let r: Readout = serde_json::from_str("{}").unwrap();
        assert_eq!(r, Readout::default());
        assert_eq!(r.shown(), [ColorFormat::Hsv, ColorFormat::Rgb]);
        let mut r: Readout = serde_json::from_str("{\"hex\": true, \"rgb\": false, \"copy\": \"hsl\"}").unwrap();
        r.toggle(ColorFormat::Hsv);
        assert_eq!(r.shown(), [ColorFormat::Hsv, ColorFormat::Hex]);
        assert_eq!(r.copy, ColorFormat::Hsl);
        assert_eq!(serde_json::to_string(&r).unwrap(), "{\"rgb\":false,\"hex\":true,\"hsl\":false,\"copy\":\"hsl\"}");
    }
}

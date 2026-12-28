//! The fonts that pictures and reports bring along, and how wide a text gets.

use resvg::usvg::{FontdbResolver, fontdb};
use skrifa::instance::{LocationRef, Size};
use skrifa::{FontRef, MetadataProvider};
use std::sync::LazyLock;

/// Family of the text in pictures. Programs without it take the next one. In quotation marks, because a name with a word
/// that starts with a figure is no valid family without them, and a browser would then drop the whole list.
pub const FAMILY: &str = "'Source Sans 3', Helvetica, Arial, sans-serif";

/// File name and content of all fonts: the sans serif of pictures and tables, the serif of running text.
pub const FILES: [(&str, &[u8]); 6] = [
    ("SourceSans3-Regular.otf", include_bytes!("../fonts/SourceSans3-Regular.otf")),
    ("SourceSans3-It.otf", include_bytes!("../fonts/SourceSans3-It.otf")),
    ("SourceSans3-Semibold.otf", include_bytes!("../fonts/SourceSans3-Semibold.otf")),
    ("SourceSerif4-Regular.otf", include_bytes!("../fonts/SourceSerif4-Regular.otf")),
    ("SourceSerif4-It.otf", include_bytes!("../fonts/SourceSerif4-It.otf")),
    ("SourceSerif4-Semibold.otf", include_bytes!("../fonts/SourceSerif4-Semibold.otf")),
];

/// Only these fonts, never those of the computer, so that a picture looks the same everywhere.
pub(crate) static RESOLVER: LazyLock<FontdbResolver> = LazyLock::new(|| FontdbResolver::new(database));

fn database() -> fontdb::Database {
    let mut fonts = fontdb::Database::new();
    for (_, content) in FILES {
        fonts.load_font_data(content.to_vec());
    }
    fonts.set_sans_serif_family("Source Sans 3");
    fonts.set_serif_family("Source Serif 4");
    fonts
}

/// Advance widths in thousandths of the size for the characters up to U+2FFF, 0 where the font has none.
static WIDTHS: LazyLock<Vec<u16>> = LazyLock::new(|| {
    let Ok(font) = FontRef::new(FILES[0].1) else { return Vec::new() };
    let (glyphs, metrics) = (font.charmap(), font.glyph_metrics(Size::unscaled(), LocationRef::default()));
    let of = |c: u32| metrics.advance_width(glyphs.map(c)?).map(|w| w as u16);
    (0..0x3000).map(|c| of(c).unwrap_or(0)).collect()
});

/// Width of a text of the given size in the sans serif.
pub fn width(text: &str, size: f64) -> f64 {
    let sum: f64 =
        text.chars().map(|c| f64::from(WIDTHS.get(c as usize).copied().filter(|w| *w > 0).unwrap_or(550))).sum();
    sum * size / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widths_come_from_the_font() {
        // All figures are equally wide, a full stop is narrower.
        assert!((width("0123456789", 10.0) - 10.0 * width("7", 10.0)).abs() < 1e-9);
        assert!(width("7", 10.0) > 4.0 && width("7", 10.0) < 6.0 && width(".", 10.0) < width("7", 10.0));
        assert!(width("⁺", 10.0) > 0.0);
    }

    #[test]
    fn all_fonts_are_readable() {
        assert_eq!(database().len(), FILES.len());
    }
}

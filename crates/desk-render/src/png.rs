//! From SVG to pixels.

use crate::{Drawing, font};
use resvg::{tiny_skia, usvg};

#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    #[error("the drawing cannot be read: {0}")]
    Svg(String),
    #[error("a picture of {0} x {1} pixels cannot be made")]
    Size(u32, u32),
    #[error("the picture cannot be packed: {0}")]
    Png(String),
}

/// Largest edge that is ever drawn.
const MOST: u32 = 12_000;

/// Draws with `scale` pixels per unit of the drawing.
pub fn png(drawing: &Drawing, scale: f64) -> Result<Vec<u8>, RenderError> {
    // The fonts of the computer are left alone and nothing is loaded from outside.
    let options =
        usvg::Options { font_family: "Source Sans 3".to_owned(), resources_dir: None, ..usvg::Options::default() };
    let resolvers = usvg::Resolvers { font: &*font::RESOLVER, ..usvg::Resolvers::default() };
    let tree = usvg::Tree::from_str(&drawing.svg, &options, &resolvers).map_err(|e| RenderError::Svg(e.to_string()))?;
    let edge = |length: f64| (length * scale).round().clamp(1.0, f64::from(MOST) + 1.0) as u32;
    let (width, height) = (edge(drawing.width), edge(drawing.height));
    let too_large = RenderError::Size(width, height);
    if width > MOST || height > MOST {
        return Err(too_large);
    }
    let mut pixels = tiny_skia::Pixmap::new(width, height).ok_or(too_large)?;
    let scale = scale as f32;
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixels.as_mut());
    pixels.encode_png().map_err(|e| RenderError::Png(e.to_string()))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// A missing font leaves text out without an error, so the pixels have to be looked at.
    #[test]
    fn text_is_really_drawn() {
        let ink = |words: &str| {
            let family = font::FAMILY;
            let svg = format!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"80\" height=\"20\">\
                 <text x=\"2\" y=\"15\" font-family=\"{family}\" font-size=\"14\">{words}</text></svg>"
            );
            let drawing = Drawing { svg, width: 80.0, height: 20.0, remarks: vec![] };
            let picture = tiny_skia::Pixmap::decode_png(&png(&drawing, 2.0).unwrap()).unwrap();
            picture.pixels().iter().filter(|p| p.alpha() > 128).count()
        };
        assert_eq!(ink(" "), 0);
        assert!(ink("¹³C δ") > 100 && ink("¹³C δ 163.11") > ink("¹³C δ"));
    }
}

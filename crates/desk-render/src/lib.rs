//! Pictures of spectra and structures without a window.
//!
//! The same drawing serves people (SVG, PNG, the report) and the AI (PNG with clear labels). It looks like the interface: a
//! 2D spectrum is a chart of contour lines, what was measured is blue, what somebody chose or entered lies on top in
//! magenta, and the kind of line tells how certain it is ([`Line`]). Nothing here knows about projects; the caller says
//! what to draw.

pub mod font;
pub mod molecule;
pub mod palette;
mod png;
pub mod scale;
pub mod spectrum;
mod svg;

pub use palette::Palette;
pub use png::{RenderError, png};

/// How certain something is, told by the kind of line, so that it survives printing without colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Line {
    /// Used: every structure has to satisfy it.
    Solid,
    /// Held back.
    Dashed,
    /// Used, but may span more bonds than usual.
    Dotted,
    /// Rejected, or not a signal of the substance.
    Struck,
    /// Marked, but nothing was concluded from it yet.
    Open,
}

/// A finished drawing.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawing {
    pub svg: String,
    pub width: f64,
    pub height: f64,
    /// What could not be shown and why, for whoever reads the picture without seeing it.
    pub remarks: Vec<Remark>,
}

impl Drawing {
    /// The drawing for a page that holds several: its names get a prefix, because a page may use each only once, and it
    /// takes the width it is given.
    pub fn inline(&self, prefix: &str) -> String {
        let size = format!("width=\"{}\" height=\"{}\" ", svg::number(self.width, 2), svg::number(self.height, 2));
        self.svg
            .replacen(&size, "role=\"img\" ", 1)
            .replace(" id=\"", &format!(" id=\"{prefix}-"))
            .replace("url(#", &format!("url(#{prefix}-"))
    }
}

/// Something the picture does not show although it was asked for.
#[derive(Debug, Clone, PartialEq)]
pub enum Remark {
    /// So many labels found no free place.
    LabelsLeftOut(usize),
    /// The contours closest to the noise were left out because they would fill the picture; the lowest one drawn, in
    /// multiples of the noise.
    ContoursFrom(f64),
    /// Lines of the solvent or of impurities are higher than the picture, because the others would vanish beside them.
    ForeignCutOff,
}

//! Writing SVG. Only attributes every program understands: no style sheets, no variables.

use crate::font;
use std::fmt::Write;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    Start,
    Middle,
    End,
}

/// How a line is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pen {
    pub colour: &'static str,
    pub width: f64,
    pub dash: Option<&'static str>,
    pub opacity: f64,
}

impl Pen {
    pub fn new(colour: &'static str, width: f64) -> Self {
        Self { colour, width, dash: None, opacity: 1.0 }
    }

    pub fn dashed(self, dash: &'static str) -> Self {
        Self { dash: Some(dash), ..self }
    }

    pub fn opacity(self, opacity: f64) -> Self {
        Self { opacity, ..self }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Type {
    pub size: f64,
    pub colour: &'static str,
    pub anchor: Anchor,
    pub bold: bool,
    pub italic: bool,
    /// Degrees; -90 reads from bottom to top.
    pub turn: f64,
    /// Rim in this colour, so that the text stays readable on lines.
    pub halo: Option<&'static str>,
    pub struck: bool,
}

impl Type {
    pub fn new(size: f64, colour: &'static str) -> Self {
        Self { size, colour, anchor: Anchor::Start, bold: false, italic: false, turn: 0.0, halo: None, struck: false }
    }

    pub fn anchor(self, anchor: Anchor) -> Self {
        Self { anchor, ..self }
    }

    pub fn bold(self) -> Self {
        Self { bold: true, ..self }
    }

    pub fn turned(self, turn: f64) -> Self {
        Self { turn, ..self }
    }

    pub fn halo(self, colour: &'static str) -> Self {
        Self { halo: Some(colour), ..self }
    }

    pub fn struck(self, struck: bool) -> Self {
        Self { struck, ..self }
    }
}

/// Text for XML, without the characters XML cannot carry.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' | '\r' => out.push(' '),
            c if c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}') => {}
            c => out.push(c),
        }
    }
    out
}

/// A number with at most `digits` decimals and no superfluous ones.
pub fn number(value: f64, digits: usize) -> String {
    let mut text = format!("{value:.digits$}");
    if text.contains('.') {
        text.truncate(text.trim_end_matches('0').trim_end_matches('.').len());
    }
    if text == "-0" { "0".to_owned() } else { text }
}

pub struct Svg {
    width: f64,
    height: f64,
    body: String,
}

impl Svg {
    pub fn new(width: f64, height: f64, paper: &str, title: &str) -> Self {
        let mut svg = Self { width, height, body: String::new() };
        let _ = write!(
            svg.body,
            "<title>{}</title>\n<rect width=\"100%\" height=\"100%\" fill=\"{paper}\"/>\n",
            escape(title)
        );
        svg
    }

    /// Everything until [`Svg::close`] is cut off outside this rectangle.
    pub fn open_clipped(&mut self, name: &str, x: f64, y: f64, width: f64, height: f64) {
        let _ = write!(
            self.body,
            "<clipPath id=\"{name}\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/></clipPath>\n<g clip-path=\"url(#{name})\">\n",
            number(x, 2),
            number(y, 2),
            number(width, 2),
            number(height, 2)
        );
    }

    /// A named group, so that parts can be found again in a drawing program.
    pub fn open(&mut self, name: &str) {
        let _ = writeln!(self.body, "<g id=\"{}\">", escape(name));
    }

    pub fn close(&mut self) {
        self.body.push_str("</g>\n");
    }

    pub fn line(&mut self, d: &str, pen: Pen) {
        self.shape(d, None, Some(pen));
    }

    pub fn area(&mut self, d: &str, fill: &str) {
        self.shape(d, Some(fill), None);
    }

    pub fn shape(&mut self, d: &str, fill: Option<&str>, pen: Option<Pen>) {
        if d.is_empty() {
            return;
        }
        let _ = write!(self.body, "<path d=\"{d}\" fill=\"{}\"", fill.unwrap_or("none"));
        if fill.is_some() {
            self.body.push_str(" fill-rule=\"evenodd\"");
        }
        if let Some(pen) = pen {
            let _ = write!(
                self.body,
                " stroke=\"{}\" stroke-width=\"{}\" stroke-linejoin=\"round\"",
                pen.colour,
                number(pen.width, 2)
            );
            if let Some(dash) = pen.dash {
                let _ = write!(self.body, " stroke-dasharray=\"{dash}\"");
                if dash.starts_with("0.") {
                    self.body.push_str(" stroke-linecap=\"round\"");
                }
            }
            if pen.opacity < 1.0 {
                let _ = write!(self.body, " stroke-opacity=\"{}\"", number(pen.opacity, 2));
            }
        }
        self.body.push_str("/>\n");
    }

    pub fn text(&mut self, x: f64, y: f64, words: &str, look: Type) {
        if words.trim().is_empty() {
            return;
        }
        let place = if look.turn == 0.0 {
            format!("x=\"{}\" y=\"{}\"", number(x, 2), number(y, 2))
        } else {
            format!("transform=\"translate({} {}) rotate({})\"", number(x, 2), number(y, 2), number(look.turn, 1))
        };
        let mut attributes = format!(
            "{place} font-family=\"{}\" font-size=\"{}\" fill=\"{}\"",
            font::FAMILY,
            number(look.size, 2),
            look.colour
        );
        match look.anchor {
            Anchor::Start => {}
            Anchor::Middle => attributes.push_str(" text-anchor=\"middle\""),
            Anchor::End => attributes.push_str(" text-anchor=\"end\""),
        }
        if look.bold {
            attributes.push_str(" font-weight=\"600\"");
        }
        if look.italic {
            attributes.push_str(" font-style=\"italic\"");
        }
        let words = escape(words);
        if let Some(rim) = look.halo {
            // Twice instead of `paint-order`, which not every program knows.
            let _ = writeln!(
                self.body,
                "<text {attributes} stroke=\"{rim}\" stroke-width=\"{}\" stroke-linejoin=\"round\">{words}</text>",
                number(look.size * 0.26, 2)
            );
        }
        let _ = writeln!(self.body, "<text {attributes}>{words}</text>");
        if look.struck {
            let length = font::width(&words, look.size);
            let (from, to) = match look.anchor {
                Anchor::Start => (0.0, length),
                Anchor::Middle => (-length / 2.0, length / 2.0),
                Anchor::End => (-length, 0.0),
            };
            let _ = writeln!(
                self.body,
                "<path transform=\"translate({} {}) rotate({})\" d=\"M{} {}H{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"0.9\"/>",
                number(x, 2),
                number(y, 2),
                number(look.turn, 1),
                number(from - 1.0, 2),
                number(-look.size * 0.31, 2),
                number(to + 1.0, 2),
                look.colour
            );
        }
    }

    pub fn finish(self) -> String {
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">\n{}</svg>\n",
            self.body,
            w = number(self.width, 2),
            h = number(self.height, 2)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_short() {
        assert_eq!(number(12.50, 2), "12.5");
        assert_eq!(number(-0.001, 2), "0");
        assert_eq!(number(100.0, 0), "100");
        assert_eq!(number(3.0, 2), "3");
    }

    #[test]
    fn text_from_files_cannot_break_out() {
        assert_eq!(escape("<a href=\"x\">&\u{0}\u{7}\n"), "&lt;a href=&quot;x&quot;&gt;&amp; ");
    }
}

//! Text with raised, lowered and italic parts, as plain text, HTML and Word document.
//!
//! Written as `^{13}C`, `CDCl_{3}`, `*J*`, `**bold**`. The marks only occur in the templates of this module's users;
//! whatever comes from the project goes through [`plain`] first.

use crate::why::{Why as _, because};
use desk_core::exec::Refusal;
use desk_core::text::Text;
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::io::Write as _;
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum Look {
    Plain,
    Raised,
    Lowered,
    Italic,
    Bold,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Span {
    pub text: String,
    pub look: Look,
}

pub type Line = Vec<Span>;

/// Takes the meaning from marks in text that is not ours.
pub fn plain(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .flat_map(|c| if "\\^_*{}".contains(c) { vec!['\\', c] } else { vec![c] })
        .collect()
}

/// Reads the marks. A mark that is not closed is taken literally.
pub fn read(text: &str) -> Line {
    let mut out: Line = Vec::new();
    let mut push = |c: &str, look: Look| match out.last_mut() {
        Some(last) if last.look == look => last.text.push_str(c),
        _ => out.push(Span { text: c.to_owned(), look }),
    };
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let marks =
            [("^{", "}", Look::Raised), ("_{", "}", Look::Lowered), ("**", "**", Look::Bold), ("*", "*", Look::Italic)];
        let found = marks.iter().find_map(|(open, close, look)| {
            let inside = rest.strip_prefix(open)?;
            let end = inside.find(close)?;
            Some((&inside[..end], &inside[end + close.len()..], *look))
        });
        if let Some((inside, after, look)) = found {
            push(inside, look);
            rest = after;
        } else if let Some(next) = rest.strip_prefix('\\').and_then(|r| r.chars().next()) {
            push(&next.to_string(), Look::Plain);
            rest = &rest[1 + next.len_utf8()..];
        } else {
            push(&c.to_string(), Look::Plain);
            rest = &rest[c.len_utf8()..];
        }
    }
    out
}

/// Without marks. Raised letters stay raised, because `7b` would be another position than 7 with a footnote.
pub fn to_text(line: &[Span]) -> String {
    let one = |s: &Span| match (s.look, s.text.as_str()) {
        (Look::Raised, "a") => "ᵃ".to_owned(),
        (Look::Raised, "b") => "ᵇ".to_owned(),
        _ => s.text.clone(),
    };
    line.iter().map(one).collect()
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn to_html(line: &[Span]) -> String {
    let one = |s: &Span| {
        let text = escape(&s.text);
        match s.look {
            Look::Plain => text,
            Look::Raised => format!("<sup>{text}</sup>"),
            Look::Lowered => format!("<sub>{text}</sub>"),
            Look::Italic => format!("<i>{text}</i>"),
            Look::Bold => format!("<b>{text}</b>"),
        }
    };
    line.iter().map(one).collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Table {
    pub title: Line,
    pub head: Vec<Line>,
    pub rows: Vec<Vec<Line>>,
    pub notes: Vec<Line>,
}

/// A piece of text to paste or to save.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Document {
    pub lines: Vec<Line>,
    pub table: Option<Table>,
}

impl Document {
    /// Columns separated by tabs, so that a spreadsheet takes them apart.
    pub fn to_text(&self) -> String {
        let mut out: Vec<String> = self.lines.iter().map(|l| to_text(l)).collect();
        if let Some(table) = &self.table {
            if !out.is_empty() {
                out.push(String::new());
            }
            let one = |c: &Line| super::tables::cell(&to_text(c)).into_owned();
            let row = |cells: &[Line]| cells.iter().map(one).collect::<Vec<_>>().join("\t");
            out.push(to_text(&table.title));
            out.push(row(&table.head));
            out.extend(table.rows.iter().map(|r| row(r)));
            out.extend(table.notes.iter().map(|n| to_text(n)));
        }
        out.join("\n") + "\n"
    }

    pub fn to_html(&self) -> String {
        let mut out: String = self.lines.iter().map(|l| format!("<p>{}</p>\n", to_html(l))).collect();
        if let Some(table) = &self.table {
            let cells = |tag: &str, cells: &[Line]| {
                cells.iter().map(|c| format!("<{tag}>{}</{tag}>", to_html(c))).collect::<String>()
            };
            let _ = write!(
                out,
                "<p>{}</p>\n<table>\n<thead><tr>{}</tr></thead>\n<tbody>\n",
                to_html(&table.title),
                cells("th", &table.head)
            );
            for row in &table.rows {
                let _ = writeln!(out, "<tr>{}</tr>", cells("td", row));
            }
            out.push_str("</tbody>\n</table>\n");
            out.extend(table.notes.iter().map(|n| format!("<p>{}</p>\n", to_html(n))));
        }
        out
    }

    /// A Word document with nothing but paragraphs and a table, to be copied into the manuscript.
    pub fn to_docx(&self) -> Result<Vec<u8>, Refusal> {
        let failed = |why: Text| Refusal {
            code: "output".into(),
            text: because("The document cannot be written: {}.", "Das Dokument lässt sich nicht schreiben: {}.", &why),
        };
        let mut body: String = self.lines.iter().map(|l| paragraph(l, false)).collect();
        if let Some(table) = &self.table {
            body += &paragraph(&table.title, false);
            body += &word_table(table);
            body.extend(table.notes.iter().map(|n| paragraph(n, false)));
        }
        let document = format!(
            "{XML}<w:document xmlns:w=\"{WORD}\"><w:body>{body}<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar \
             w:top=\"1134\" w:right=\"1134\" w:bottom=\"1134\" w:left=\"1134\" w:header=\"567\" w:footer=\"567\" \
             w:gutter=\"0\"/></w:sectPr></w:body></w:document>"
        );
        let mut file = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        for (name, content) in
            [("[Content_Types].xml", TYPES), ("_rels/.rels", RELATIONS), ("word/document.xml", document.as_str())]
        {
            file.start_file(name, options).map_err(|e| failed(e.why()))?;
            file.write_all(content.as_bytes()).map_err(|e| failed(e.why()))?;
        }
        Ok(file.finish().map_err(|e| failed(e.why()))?.into_inner())
    }
}

const XML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const WORD: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const TYPES: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
    <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
    <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
    <Default Extension=\"xml\" ContentType=\"application/xml\"/>\
    <Override PartName=\"/word/document.xml\" \
    ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/></Types>";
const RELATIONS: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
    <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
    <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" \
    Target=\"word/document.xml\"/></Relationships>";

fn paragraph(line: &[Span], bold: bool) -> String {
    let mut out = String::from("<w:p>");
    for span in line {
        let mut look = match span.look {
            Look::Plain => String::new(),
            Look::Raised => "<w:vertAlign w:val=\"superscript\"/>".to_owned(),
            Look::Lowered => "<w:vertAlign w:val=\"subscript\"/>".to_owned(),
            Look::Italic => "<w:i/>".to_owned(),
            Look::Bold => "<w:b/>".to_owned(),
        };
        if bold && span.look != Look::Bold {
            look.insert_str(0, "<w:b/>");
        }
        let _ = write!(out, "<w:r><w:rPr>{look}</w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>", escape(&span.text));
    }
    out + "</w:p>"
}

fn word_table(table: &Table) -> String {
    let rule = "w:val=\"single\" w:sz=\"6\" w:space=\"0\" w:color=\"auto\"";
    let mut out = format!(
        "<w:tbl><w:tblPr><w:tblW w:w=\"0\" w:type=\"auto\"/><w:tblBorders><w:top {rule}/><w:bottom {rule}/></w:tblBorders>\
         </w:tblPr><w:tblGrid>{}</w:tblGrid>",
        "<w:gridCol/>".repeat(table.head.len())
    );
    let mut row = |cells: &[Line], head: bool| {
        out.push_str("<w:tr>");
        if head {
            out.push_str("<w:trPr><w:tblHeader/></w:trPr>");
        }
        for cell in cells {
            let border = if head { format!("<w:tcBorders><w:bottom {rule}/></w:tcBorders>") } else { String::new() };
            let _ = write!(
                out,
                "<w:tc><w:tcPr><w:tcW w:w=\"0\" w:type=\"auto\"/>{border}</w:tcPr>{}</w:tc>",
                paragraph(cell, head)
            );
        }
        out.push_str("</w:tr>");
    };
    row(&table.head, true);
    table.rows.iter().for_each(|r| row(r, false));
    out + "</w:tbl>"
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn marks_are_read() {
        let line = read("^{13}C{^{1}H} NMR (CDCl_{3}): *J* = 2 Hz, **a** \\*b\\_{");
        assert_eq!(to_text(&line), "13C{1H} NMR (CDCl3): J = 2 Hz, a *b_{");
        assert_eq!(
            to_html(&line),
            "<sup>13</sup>C{<sup>1</sup>H} NMR (CDCl<sub>3</sub>): <i>J</i> = 2 Hz, <b>a</b> *b_{"
        );
    }

    #[test]
    fn foreign_text_stays_what_it_is() {
        for text in ["a*b*c", "x_{2}", "\\", "^{", "2_3 ** 4", "<b>&"] {
            assert_eq!(to_text(&read(&plain(text))), text);
            assert!(!to_html(&read(&plain(text))).contains("<i>"));
        }
    }
}

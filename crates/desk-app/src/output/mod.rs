//! What leaves the app: report, text for journals, tables, structures, records, pictures.

pub mod clean;
pub mod engine;
pub mod html;
pub mod inputs;
pub mod journal;
pub mod nmredata;
pub mod report;
pub mod rich;
pub mod signals;
pub mod tables;

use crate::app::App;
use crate::candidates::Candidate;
use crate::picture::{self, PictureWish};
use desk_core::exec::Refusal;
use desk_core::text;
use desk_core::text::{Language, ppm};
use journal::Style;
use serde::{Deserialize, Serialize};
use std::path::Path;
use ts_rs::TS;

/// Candidates written to a file.
const MOST_WRITTEN: usize = 200;

/// Something to be saved. Where several formats are possible, the ending of the file name decides.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "what", rename_all = "snake_case")]
pub enum Export {
    /// The report as a document that needs nothing else: `html`. The window prints it as PDF.
    Report { language: Language, paper: html::Paper },
    /// Text for the supporting information: `txt`, `html`, `docx`.
    Journal { style: Style, positions: bool },
    /// Table of shifts, assignments and deviations: `csv`.
    Shifts,
    /// One candidate or all: `sdf`, `smi`.
    Structures { key: Option<String> },
    /// The structure with assignment, multiplets and the correlations in use as an NMReDATA record: `sdf`.
    Nmredata { key: Option<String> },
    /// A spectrum: `svg`, `png`.
    Picture { wish: Box<PictureWish> },
    /// A structure with its shifts: `svg`, `png`.
    Structure { key: Option<String> },
}

fn nothing() -> Refusal {
    Refusal {
        code: "no_result".into(),
        text: text!("There is no structure to write yet.", "Es gibt noch keine Struktur zum Schreiben."),
    }
}

/// The structure drawn with observed shifts and, where it does not fit, the deviation.
pub fn drawn(candidate: &Candidate) -> desk_render::Drawing {
    use desk_render::molecule::{Atom, Bond, Molecule, draw};
    let sign = |v: f64| format!("{}{:.1}", if v < 0.0 { "−" } else { "+" }, v.abs());
    let atoms = candidate.atoms.iter().map(|a| Atom {
        element: a.element.clone(),
        hydrogens: a.h,
        charge: a.charge,
        x: a.x,
        y: a.y,
        name: a.observed.map(ppm),
        deviation: a.deviation.filter(|_| a.outside).map(sign),
        outside: a.outside,
        chosen: false,
    });
    draw(&Molecule {
        title: candidate.smiles.clone(),
        atoms: atoms.collect(),
        bonds: candidate.bonds.iter().map(|b| Bond { a: b.a as usize, b: b.b as usize, order: b.order }).collect(),
        palette: desk_render::Palette::CHART,
        bond: 36.0,
    })
}

fn wrong_ending(allowed: &str) -> Refusal {
    Refusal::invalid(text!(
        "The file name has to end with one of these: {}.",
        "Der Dateiname muss auf eine dieser Endungen enden: {}."; allowed
    ))
}

/// The content of a file with this ending.
pub fn content(app: &App, export: &Export, ending: &str) -> Result<Vec<u8>, Refusal> {
    let drawing_png = |drawing: &desk_render::Drawing| {
        desk_render::png(drawing, 1600.0 / drawing.width.max(drawing.height)).map_err(|e| Refusal {
            code: "picture".into(),
            text: text!("The picture cannot be drawn: {}.", "Das Bild lässt sich nicht zeichnen: {}."; e),
        })
    };
    match export {
        Export::Report { language, paper } => match ending {
            "html" => Ok(html::document(app, *language, *paper)?.into_bytes()),
            _ => Err(wrong_ending("html")),
        },
        Export::Journal { style, positions } => {
            let case = signals::gather(app, None, signals::FOR_REPORT)?;
            let text = journal::journal_text(&case, *style, *positions);
            match ending {
                "txt" => Ok(text.text.into_bytes()),
                "html" => Ok(format!(
                    "<!DOCTYPE html>\n<html lang=\"en\">\n<meta charset=\"utf-8\">\n<title>NMR data</title>\n{}</html>\n",
                    text.html
                )
                .into_bytes()),
                "docx" => text.document.to_docx(),
                _ => Err(wrong_ending("docx, html, txt")),
            }
        }
        Export::Shifts => match ending {
            "csv" => Ok(tables::shifts_csv(&signals::gather(app, None, signals::FOR_REPORT)?).into_bytes()),
            _ => Err(wrong_ending("csv")),
        },
        Export::Structures { key } => {
            let case = signals::gather(app, key.as_deref(), MOST_WRITTEN)?;
            let chosen: Vec<Candidate> = match key {
                Some(_) => case.chosen.into_iter().collect(),
                None => case.list.map(|l| l.items.clone()).unwrap_or_default(),
            };
            if chosen.is_empty() {
                return Err(case.trouble.map_or_else(nothing, |text| Refusal { code: "no_result".into(), text }));
            }
            match ending {
                "sdf" => Ok(tables::structures_sdf(&case.state, &chosen).into_bytes()),
                "smi" => Ok(tables::structures_smiles(&case.state, &chosen).into_bytes()),
                _ => Err(wrong_ending("sdf, smi")),
            }
        }
        Export::Nmredata { key } => match ending {
            "sdf" => Ok(nmredata::write(&signals::gather(app, key.as_deref(), signals::FOR_REPORT)?)?.into_bytes()),
            _ => Err(wrong_ending("sdf")),
        },
        Export::Picture { wish } => {
            let picture = picture::draw(app, wish)?;
            match ending {
                "svg" => Ok(picture.drawing.svg.into_bytes()),
                "png" => picture.png(u32::MAX),
                _ => Err(wrong_ending("svg, png")),
            }
        }
        Export::Structure { key } => {
            let case = signals::gather(app, key.as_deref(), signals::FOR_REPORT)?;
            let drawing = drawn(&case.chosen.ok_or_else(nothing)?);
            match ending {
                "svg" => Ok(drawing.svg.into_bytes()),
                "png" => drawing_png(&drawing),
                _ => Err(wrong_ending("svg, png")),
            }
        }
    }
}

/// Writes a file completely or not at all. A file of this name is replaced; the dialog has asked.
pub fn save(app: &App, export: &Export, path: &Path) -> Result<(), Refusal> {
    let ending = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let content = content(app, export, &ending)?;
    write_whole(path, &content)
}

pub fn write_whole(path: &Path, content: &[u8]) -> Result<(), Refusal> {
    let failed = |e: std::io::Error| Refusal {
        code: "storage".into(),
        text: text!("The file cannot be written: {}.", "Die Datei lässt sich nicht schreiben: {}."; e),
    };
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(format!(".{}.part", std::process::id()));
    let part = path.with_file_name(name);
    let done = std::fs::write(&part, content).and_then(|()| std::fs::rename(&part, path));
    done.map_err(|e| {
        let _ = std::fs::remove_file(&part);
        failed(e)
    })
}

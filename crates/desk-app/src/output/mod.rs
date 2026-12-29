//! What leaves the app: report, text for journals, tables, structures, records, pictures.

pub mod clean;
pub mod engine;
pub mod html;
pub mod inputs;
pub mod journal;
pub mod nmredata;
pub mod original;
pub mod report;
pub mod rich;
pub mod signals;
pub mod tables;

use crate::app::App;
use crate::candidates::Candidate;
use crate::picture::{self, PictureWish};
use crate::why::because;
use desk_core::exec::Refusal;
use desk_core::text;
use desk_core::text::{Language, Text, ppm};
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

/// What a file could not hold, for whoever saves it; none if everything is in it.
pub type LeftOut = Option<Text>;

/// An assignment without its structure means nothing, and with another one it is wrong.
fn not_concluded() -> Refusal {
    Refusal {
        code: "no_conclusion".into(),
        text: text!(
            "A record ties the assignment to one structure, and none has been decided on yet. Draw a conclusion first; then the record holds the structure you name in it.",
            "Ein Datensatz bindet die Zuordnung an eine Struktur, und noch ist keine festgelegt. Zieh zuerst einen Schluss; der Datensatz enthält dann die Struktur, die Du darin nennst."
        ),
    }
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
    Ok(made(app, export, ending)?.0)
}

/// The content of a file, and what whoever saves it has to know: that there are later entries, or what it could not hold.
fn made(app: &App, export: &Export, ending: &str) -> Result<(Vec<u8>, Option<Text>), Refusal> {
    let drawing_png = |drawing: &desk_render::Drawing| {
        desk_render::png(drawing, 1600.0 / drawing.width.max(drawing.height)).map_err(|e| Refusal {
            code: "picture".into(),
            text: text!("The picture cannot be drawn: {}.", "Das Bild lässt sich nicht zeichnen: {}."; e),
        })
    };
    match export {
        Export::Report { language, paper } => match ending {
            // A report says at its head that there are later entries.
            "html" => Ok((html::document(app, *language, *paper)?.into_bytes(), None)),
            _ => Err(wrong_ending("html")),
        },
        Export::Journal { style, positions } => {
            let case = signals::gather(app, None, signals::FOR_REPORT)?;
            let text = journal::journal_text(&case, *style, *positions);
            let bytes = match ending {
                "txt" => text.text.into_bytes(),
                "html" => format!(
                    "<!DOCTYPE html>\n<html lang=\"en\">\n<meta charset=\"utf-8\">\n<title>NMR data</title>\n{}</html>\n",
                    text.html
                )
                .into_bytes(),
                "docx" => text.document.to_docx()?,
                _ => return Err(wrong_ending("docx, html, txt")),
            };
            Ok((bytes, case.later()))
        }
        Export::Shifts => match ending {
            "csv" => {
                let case = signals::gather(app, None, signals::FOR_REPORT)?;
                Ok((tables::shifts_csv(&case).into_bytes(), case.later()))
            }
            _ => Err(wrong_ending("csv")),
        },
        Export::Structures { key } => {
            let case = signals::gather(app, key.as_deref(), MOST_WRITTEN)?;
            let later = case.later();
            let chosen: Vec<Candidate> = match key {
                Some(_) => case.chosen.into_iter().collect(),
                None => case.list.map(|l| l.items.clone()).unwrap_or_default(),
            };
            if chosen.is_empty() {
                return Err(case.trouble.map_or_else(nothing, |text| Refusal { code: "no_result".into(), text }));
            }
            match ending {
                "sdf" => Ok((tables::structures_sdf(&case.state, &chosen).into_bytes(), later)),
                "smi" => Ok((tables::structures_smiles(&case.state, &chosen).into_bytes(), later)),
                _ => Err(wrong_ending("sdf, smi")),
            }
        }
        Export::Nmredata { key } => match ending {
            "sdf" => record(app, key.as_deref()).map(|(sdf, note)| (sdf.into_bytes(), note)),
            _ => Err(wrong_ending("sdf")),
        },
        Export::Picture { wish } => {
            let picture = picture::draw(app, wish)?;
            match ending {
                "svg" => Ok((picture.drawing.svg.into_bytes(), None)),
                "png" => Ok((picture.png(u32::MAX)?, None)),
                _ => Err(wrong_ending("svg, png")),
            }
        }
        Export::Structure { key } => {
            let case = signals::gather(app, key.as_deref(), signals::FOR_REPORT)?;
            let later = case.later();
            let drawing = drawn(&case.chosen.ok_or_else(nothing)?);
            match ending {
                "svg" => Ok((drawing.svg.into_bytes(), later)),
                "png" => Ok((drawing_png(&drawing)?, later)),
                _ => Err(wrong_ending("svg, png")),
            }
        }
    }
}

/// The case as an NMReDATA record, and what has to be said about it.
fn record(app: &App, key: Option<&str>) -> Result<(String, Option<Text>), Refusal> {
    let case = signals::gather(app, key, signals::FOR_REPORT)?;
    if case.chosen.is_none() {
        return Err(case.trouble.map_or_else(nothing, |text| Refusal { code: "no_result".into(), text }));
    }
    let named = key.is_some() || case.conclusion.as_ref().is_some_and(|c| c.key.is_some());
    if !named && !case.from_file {
        return Err(not_concluded());
    }
    let (sdf, left_out) = nmredata::write(&case, original::original(app, &case.state).as_ref())?;
    let note = match (case.later(), left_out) {
        (Some(a), Some(b)) => Some(Text::new(format!("{} {}", a.en, b.en), format!("{} {}", a.de, b.de))),
        (a, b) => a.or(b),
    };
    Ok((sdf, note))
}

/// Writes a file completely or not at all, and returns what has to be said about it. A file of this name is replaced; the dialog
/// has asked.
pub fn save(app: &App, export: &Export, path: &Path) -> Result<Option<Text>, Refusal> {
    let ending = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let (bytes, note) = made(app, export, &ending)?;
    write_whole(path, &bytes)?;
    Ok(note)
}

pub fn write_whole(path: &Path, content: &[u8]) -> Result<(), Refusal> {
    let failed = |e: std::io::Error| Refusal {
        code: "storage".into(),
        text: because("The file cannot be written: {}.", "Die Datei lässt sich nicht schreiben: {}.", &e),
    };
    if path.is_dir() {
        return Err(failed(std::io::ErrorKind::IsADirectory.into()));
    }
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(format!(".{}.part", std::process::id()));
    let part = path.with_file_name(name);
    let done = std::fs::write(&part, content).and_then(|()| std::fs::rename(&part, path));
    done.map_err(|e| {
        let _ = std::fs::remove_file(&part);
        failed(e)
    })
}

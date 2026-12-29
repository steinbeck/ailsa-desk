//! NMReDATA: a structure with the assignment of its NMR signals (<https://nmredata.org>, versions 1.1 and 2.0).
//!
//! A record is an SD file with a molfile and tags such as `<NMREDATA_ASSIGNMENT>`. It holds no measured points, only lists of
//! signals; the spectra lie beside it in a folder or archive. [`open`] gives the whole [`Record`], [`Record::to_sdf`]
//! writes one. In the list of finds a record appears with zero dimensions.
//!
//! Reading is lenient, because real files deviate a lot: tags of older drafts, missing backslashes, other line ends,
//! attributes without a comma between them. What had to be interpreted stands in [`Record::remarks`]. Writing follows the
//! description of version 1.1 closely.

mod structure;
mod tags;
mod write;

pub use structure::{Atom, Bond, Drawn, Structure};
pub use write::NotWritable;

use crate::bytes::{self, natural};
use crate::data::{Dataset, Domain};
use crate::error::{Error, ErrorKind, Result};
use crate::experiment::{Experiment, ExperimentKind};
use crate::scan::{Find, FindStatus, Format};
use crate::source::Source;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Everything a record says.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Record {
    /// Version of the format as written in the file, `1.1`.
    pub version: String,
    pub structure: Structure,
    /// Coordinates of the same atoms in space, from the second molfile of version 2.0.
    pub model: Option<Vec<[f64; 3]>>,
    /// `CDCl3`; mixtures as written in the file.
    pub solvent: Option<String>,
    pub temperature_k: Option<f64>,
    pub ph: Option<f64>,
    /// In mmol/l.
    pub concentration_mm: Option<f64>,
    pub formula: Option<String>,
    pub smiles: Option<String>,
    pub inchi: Option<String>,
    /// Names and numbers the record is known by: `Doi`, `Title`, `DB_ID`.
    pub ids: Vec<(String, String)>,
    pub authors: Vec<Author>,
    pub assignment: Vec<Signal>,
    /// Sets of signals whose assignments may be exchanged: in `[[a, A], [b, B]]` a and A together with b and B.
    pub interchangeable: Vec<Vec<Vec<String>>>,
    /// Labels of signals that are equivalent by symmetry.
    pub equivalent: Vec<Vec<String>>,
    pub couplings: Vec<Coupling>,
    pub spectra: Vec<SignalList>,
    /// Tags this program has no place for: name and text as in the file.
    pub other: Vec<(String, String)>,
    /// What was repaired, guessed or left out in reading.
    pub remarks: Vec<String>,
}

/// Contribution of a person or a program, version 2.0.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Author {
    /// Name or ORCID.
    pub name: String,
    /// `Role`, `Organization`, `Department`, ...
    pub details: Vec<(String, String)>,
}

/// A label with its shift and the atoms it stands for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Signal {
    pub label: String,
    /// In ppm; none if the file says that it is unknown.
    pub shift: Option<f64>,
    pub atoms: Vec<AtomRef>,
}

/// An atom of the structure. Indices count from 0; in the file they count from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AtomRef {
    Atom(usize),
    /// The hydrogens at this atom that are not atoms of their own, `H12` in the file.
    HydrogensOf(usize),
}

/// A coupling between two signals.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Coupling {
    pub a: String,
    pub b: String,
    /// In Hz, with its sign if that is known.
    pub value: f64,
    /// Number of bonds between the nuclei.
    pub bonds: Option<u8>,
}

/// What the record says about one spectrum.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SignalList {
    pub kind: ExperimentKind,
    /// `13C`, `1H`; the detected nucleus is the last one.
    pub nuclei: Vec<String>,
    /// 1 or 2 (or more) as the name of the tag says; a selective 1D spectrum has two nuclei.
    pub dimensions: u8,
    /// Path of the magnetisation between the nuclei: `1J`, `NJ`, `TJ`, `D`.
    pub mixing: Vec<String>,
    /// Frequency of the detected nucleus in MHz.
    pub larmor_mhz: Option<f64>,
    /// Where the spectrum lies, as written: `file:./nmr/10/pdata/1`. See [`SignalList::find_spectrum`].
    pub location: Option<String>,
    pub pulse_sequence: Option<String>,
    /// Other statements about the spectrum: `Decoupled`, `Sequence`, `CorType`, `MD5_fid`, ...
    pub properties: Vec<(String, String)>,
    pub signals: Vec<ListedSignal>,
}

/// One line of a list: a multiplet of a 1D spectrum or a cross-peak of a 2D spectrum.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ListedSignal {
    /// 1D: one entry. 2D: indirect dimension first.
    pub at: Vec<Position>,
    /// `d`, `dd`, `m` as written.
    pub multiplicity: Option<String>,
    /// Couplings with the label of the partner if it is known. In 2D spectra these are the couplings in the detected
    /// dimension.
    pub couplings: Vec<PartnerCoupling>,
    /// 2D: couplings seen in the indirect dimension.
    pub couplings_indirect: Vec<PartnerCoupling>,
    /// 2D: the coupling that gives the cross-peak.
    pub active_coupling: Option<f64>,
    /// Number of nuclei. For 13C the number of attached hydrogens.
    pub nuclei: Option<f64>,
    /// Integral of a multiplet or volume of a cross-peak, in units of the file.
    pub integral: Option<f64>,
    pub intensity: Option<f64>,
    /// At half height in Hz.
    pub width_hz: Option<f64>,
    pub width_indirect_hz: Option<f64>,
    pub t1_s: Option<f64>,
    pub t2_s: Option<f64>,
    /// In m²/s.
    pub diffusion: Option<f64>,
}

/// Where a signal lies in one dimension, and what it is.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Position {
    /// In ppm. For cross-peaks only if they are not assigned.
    pub shift: Option<f64>,
    /// End of the range if the signal covers one; `shift` is then its beginning.
    pub until: Option<f64>,
    /// Signals that lie here. More than one: they overlap, or, if `ambiguous`, it is one of them.
    pub labels: Vec<String>,
    pub ambiguous: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartnerCoupling {
    pub value: f64,
    pub with: Option<String>,
}

/// An atom that is not hydrogen, with what the record says about it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeavyAtom {
    /// Index in the structure.
    pub index: usize,
    pub element: String,
    pub charge: i8,
    /// All hydrogens, drawn or counted.
    pub hydrogens: usize,
    /// Name of its signal, otherwise the name in the drawing, otherwise element and number: `C7`.
    pub label: String,
    pub shift: Option<f64>,
    /// Shifts of its hydrogens, each value once.
    pub proton_shifts: Vec<f64>,
    /// Heavy atoms bound to it, with the bond order (4: aromatic).
    pub bonds: Vec<(usize, u8)>,
}

/// A cross-peak between heavy atoms; more than one atom on a side means one of them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Correlation {
    pub kind: ExperimentKind,
    /// Index of the spectrum in [`Record::spectra`] and of the line in its list.
    pub from: (usize, usize),
    /// Indirect dimension: atom, or atom that carries the hydrogen.
    pub a: Vec<usize>,
    /// Detected dimension.
    pub b: Vec<usize>,
}

impl Record {
    pub fn signal(&self, label: &str) -> Option<&Signal> {
        self.assignment.iter().find(|s| s.label == label)
    }

    /// The level of the format: 1 if assignments can be exchanged, plus 2 if a signal has several possible assignments.
    pub fn level(&self) -> u8 {
        let positions = self.spectra.iter().flat_map(|s| &s.signals).flat_map(|s| &s.at);
        u8::from(!self.interchangeable.is_empty()) + 2 * u8::from(positions.into_iter().any(|p| p.ambiguous))
    }

    /// The atoms with their shifts and hydrogens.
    pub fn heavy_atoms(&self) -> Vec<HeavyAtom> {
        let structure = &self.structure;
        let near = structure.neighbours();
        let mut list: Vec<HeavyAtom> = Vec::new();
        let mut place = vec![None; structure.atoms.len()];
        for (index, atom) in structure.atoms.iter().enumerate().filter(|(i, _)| !structure.is_hydrogen(*i)) {
            if let Some(slot) = place.get_mut(index) {
                *slot = Some(list.len());
            }
            let drawn = near.get(index).into_iter().flatten().filter(|n| structure.is_hydrogen(**n)).count();
            list.push(HeavyAtom {
                index,
                element: atom.element.clone(),
                charge: atom.charge,
                hydrogens: usize::from(atom.hydrogens) + drawn,
                label: atom.label.clone().unwrap_or_else(|| format!("{}{}", atom.element, index + 1)),
                shift: None,
                proton_shifts: Vec::new(),
                bonds: Vec::new(),
            });
        }
        for bond in &structure.bonds {
            for (from, to) in [(bond.a, bond.b), (bond.b, bond.a)] {
                let from = place.get(from).copied().flatten().and_then(|at| list.get_mut(at));
                if let Some(from) = from.filter(|_| !structure.is_hydrogen(to)) {
                    from.bonds.push((to, bond.order));
                }
            }
        }
        for signal in &self.assignment {
            for atom in &signal.atoms {
                let own = matches!(atom, AtomRef::Atom(i) if !structure.is_hydrogen(*i));
                let heavy = self.carrier(*atom).and_then(|i| place.get(i).copied().flatten());
                let Some(heavy) = heavy.and_then(|at| list.get_mut(at)) else { continue };
                if own {
                    heavy.label = signal.label.clone();
                    heavy.shift = heavy.shift.or(signal.shift);
                } else if let Some(shift) = signal.shift.filter(|s| !heavy.proton_shifts.contains(s)) {
                    heavy.proton_shifts.push(shift);
                }
            }
        }
        list
    }

    /// The heavy atom itself, or the one that carries this hydrogen.
    pub fn carrier(&self, atom: AtomRef) -> Option<usize> {
        match atom {
            AtomRef::HydrogensOf(i) => Some(i),
            AtomRef::Atom(i) if self.structure.is_hydrogen(i) => {
                let bond = self.structure.bonds.iter().find(|b| b.a == i || b.b == i)?;
                Some(if bond.a == i { bond.b } else { bond.a })
            }
            AtomRef::Atom(i) => Some(i),
        }
    }

    /// All cross-peaks with both sides assigned, as pairs of heavy atoms.
    pub fn correlations(&self) -> Vec<Correlation> {
        let atoms = |signal: &Signal| {
            let mut atoms: Vec<usize> = signal.atoms.iter().filter_map(|a| self.carrier(*a)).collect();
            atoms.sort_unstable();
            atoms.dedup();
            atoms
        };
        let known: HashMap<&str, Vec<usize>> = self.assignment.iter().map(|s| (s.label.as_str(), atoms(s))).collect();
        let at = |position: &Position| {
            let mut found: Vec<usize> =
                position.labels.iter().filter_map(|l| known.get(l.as_str())).flatten().copied().collect();
            found.sort_unstable();
            found.dedup();
            found
        };
        let mut list = Vec::new();
        for (n, spectrum) in self.spectra.iter().enumerate().filter(|(_, s)| s.dimensions == 2) {
            for (m, signal) in spectrum.signals.iter().enumerate() {
                let [a, b] = signal.at.as_slice() else { continue };
                let (a, b) = (at(a), at(b));
                if !a.is_empty() && !b.is_empty() {
                    list.push(Correlation { kind: spectrum.kind, from: (n, m), a, b });
                }
            }
        }
        list
    }
}

impl SignalList {
    pub fn property(&self, name: &str) -> Option<&str> {
        self.properties.iter().find(|(key, _)| key.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str())
    }

    /// The folder or file in `source` the location points to, for a record at `record` (path inside the source).
    ///
    /// Many files name a folder of the computer they were written on. Then the longest end of that path that exists
    /// beside the record is taken: `file:C:/data/menthol/10/pdata/1` finds `10/pdata/1`.
    pub fn find_spectrum(&self, source: &dyn Source, record: &str) -> Option<String> {
        let location = self.location.as_deref()?.trim();
        // `https://host/file.zip ./nmr/10` names the folder inside the archive last.
        let location = match location.split_once("://") {
            Some((_, rest)) => rest.split_once(' ').map(|(_, inside)| inside)?,
            None => location.trim_start_matches("file:").trim_start_matches(':'),
        };
        let unified = location.trim().replace('\\', "/");
        let mut parts: Vec<&str> = unified.split('/').filter(|p| !p.is_empty() && *p != ".").collect();
        parts.drain(..parts.len().saturating_sub(MOST_FOLDERS));
        let base = bytes::parent(record);
        let exists = |path: &str| {
            let inside = format!("{path}/");
            source.entries().iter().any(|e| e.path == path || e.path.starts_with(&inside))
        };
        (0..parts.len()).find_map(|from| {
            let end = parts.get(from..)?;
            // A single number such as `1` would fit too many folders to be trusted as the end of a longer path.
            if from > 0 && end.len() < 2 && parts.len() > 1 {
                return None;
            }
            let path = bytes::join(base, &end.join("/"));
            exists(&path).then_some(path)
        })
    }
}

/// Folders of a location that are compared.
const MOST_FOLDERS: usize = 12;
/// Largest SD file looked into.
const MOST_BYTES: u64 = 64 << 20;
/// More records than this in one file are a database and not a case.
const MOST_RECORDS: usize = 1000;

fn is_candidate(path: &str, size: u64) -> bool {
    let name = bytes::file_name(path).to_ascii_lowercase();
    let known = [".sdf", ".sd", ".nmredata", ".mol"].iter().any(|end| name.ends_with(end));
    known && (1..=MOST_BYTES).contains(&size)
}

/// The text of a file with `\n` as the only line end; none if it holds no NMReDATA tag.
fn text_of(source: &dyn Source, path: &str) -> Result<Option<String>> {
    let bytes = source.read(path)?;
    if !bytes.windows(10).any(|w| w == b"<NMREDATA_") {
        return Ok(None);
    }
    Ok(Some(bytes::text(&bytes).replace("\r\n", "\n").replace('\r', "\n")))
}

pub fn scan(source: &dyn Source) -> Vec<Find> {
    let mut finds = Vec::new();
    for entry in source.entries().iter().filter(|e| is_candidate(&e.path, e.bytes)) {
        let damaged = |error: Error| Find {
            format: Format::NmreData,
            path: entry.path.clone(),
            part: String::new(),
            group: entry.path.clone(),
            domain: Domain::Frequency,
            dimensions: 0,
            experiment: Experiment::unknown(),
            status: FindStatus::Damaged { error },
        };
        let text = match text_of(source, &entry.path) {
            Ok(Some(text)) => text,
            Ok(None) => continue,
            Err(error) => {
                finds.push(damaged(error));
                continue;
            }
        };
        let records = tags::records(&text);
        if records.len() > MOST_RECORDS {
            let message = format!("the file holds more than {MOST_RECORDS} records; split it first");
            finds.push(damaged(Error::new(ErrorKind::TooLarge, &entry.path, message)));
            continue;
        }
        let single = records.len() == 1;
        for (n, lines) in records.iter().enumerate() {
            let mut find = match tags::read(&entry.path, lines) {
                Ok(record) => Find {
                    experiment: describe(&record),
                    status: FindStatus::Readable,
                    ..damaged(Error::malformed("", ""))
                },
                Err(error) => damaged(error),
            };
            if !single {
                find.part = format!("record {}", n + 1);
                find.group = format!("{} {}", entry.path, find.part);
            }
            finds.push(find);
        }
    }
    finds.sort_by(|a, b| natural(&a.path, &b.path));
    finds
}

fn describe(record: &Record) -> Experiment {
    let one = record.spectra.iter().filter(|s| s.dimensions == 1).count();
    let two = record.spectra.len() - one;
    let title = Some(record.structure.title.clone()).filter(|t| !t.is_empty());
    Experiment {
        basis: format!(
            "NMReDATA record {}: {} assigned signals, lists of {one} 1D and {two} 2D spectra",
            record.version,
            record.assignment.len()
        ),
        title: title.or_else(|| record.ids.iter().find(|(k, _)| k == "Title").map(|(_, v)| v.clone())),
        solvent: record.solvent.clone(),
        temperature_k: record.temperature_k,
        ..Experiment::unknown()
    }
}

/// Reads one of the records listed by [`scan`].
pub fn open(source: &dyn Source, find: &Find) -> Result<Record> {
    let Some(text) = text_of(source, &find.path)? else {
        return Err(Error::malformed(&find.path, "the file has no NMReDATA tags"));
    };
    let records = tags::records(&text);
    let number = match find.part.strip_prefix("record ") {
        Some(n) => n.parse::<usize>().unwrap_or(0),
        None => 1,
    };
    match number.checked_sub(1).and_then(|n| records.get(n)) {
        Some(lines) => tags::read(&find.path, lines),
        None => Err(Error::new(ErrorKind::NotAccessible, &find.path, format!("there is no {}", find.part))),
    }
}

/// Reads the first record of a text, for text that does not come from a file.
pub fn parse(text: &str) -> Result<Record> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    match tags::records(&text).first() {
        Some(lines) => tags::read("record", lines),
        None => Err(Error::malformed("record", "the text has no NMReDATA tags")),
    }
}

/// A record has no points to show; it is opened with [`open`].
pub fn read(_source: &dyn Source, find: &Find) -> Result<Dataset> {
    Err(Error::unsupported(
        &find.path,
        "an NMReDATA record holds a structure and lists of signals, but no spectrum; the spectra lie beside it",
    ))
}

//! The record a project was opened from: its structure, and its lists as far as the project does not know better.
//!
//! An assignment belongs to one structure. As long as nobody has concluded anything, the structure of a project that began with
//! a record is the one in that record, never the first of the candidates.

use super::nmredata::{Labels, frequency, is_own, link_of};
use super::signals::{Case, Paths, reach};
use crate::app::App;
use crate::candidates::{self, Candidate};
use crate::search::StoredCandidates;
use crate::why::{Why as _, because};
use crate::words::Remark;
use case_engine::graph::{Node, Structure};
use desk_core::exec::Refusal;
use desk_core::model::{Atom, Fragment, Id, Link, LinkStatus, Origin, SourceFiles};
use desk_core::state::State;
use desk_core::text::Text;
use serde::{Deserialize, Serialize};
use serde_json::json;
use spectro_io::ExperimentKind;
use spectro_io::formats::nmredata::{self, AtomRef, Bond, Coupling, Drawn, ListedSignal, Record, SignalList};
use spectro_io::source::MemorySource;
use std::collections::{BTreeSet, HashMap};
use std::time::Duration;
use ts_rs::TS;

/// Who the origin of everything taken from a record names.
pub const BY: &str = "NMReDATA";

/// The structure that came with the file the project was opened from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
pub struct FromFile {
    /// Name of the file or folder that was opened.
    pub name: String,
    /// With the assignment of the file and the coordinates of its drawing.
    pub structure: Candidate,
    /// What was repaired, guessed or left out in reading.
    pub remarks: Vec<Remark>,
}

/// The drawing of the record, as long as the assignment still belongs to it: each atom of the project is one of its atoms.
fn drawing(state: &State) -> Option<&Fragment> {
    let by = Origin::Imported { by: BY.to_owned() };
    let whole = |f: &&Fragment| {
        let known: BTreeSet<&Id> = f.atoms.iter().filter_map(|a| a.is.as_ref()).collect();
        known.len() == f.atoms.len() && state.all::<Atom>().map(|a| &a.id).collect::<BTreeSet<_>>() == known
    };
    state.all::<Fragment>().find(|f| f.origin == by && whole(f))
}

/// The structure of the record with the assignment of the project; none if the project did not begin with a record, or if atoms
/// were added or removed since.
pub fn structure(app: &App, state: &State) -> Result<Option<Candidate>, Refusal> {
    #[derive(Deserialize)]
    struct Line {
        a: usize,
        b: usize,
        order: u8,
    }
    #[derive(Deserialize)]
    struct Mol {
        bonds: Vec<Line>,
    }
    let Some(drawn) = drawing(state) else { return Ok(None) };
    let atom = |a: &desk_core::model::FragmentAtom| a.is.as_ref().and_then(|id| state.get::<Atom>(id));
    let charge = |a| atom(a).map_or(0, |a| a.charge);
    let hydrogens = |a: &desk_core::model::FragmentAtom| a.hydrogens.first().copied().unwrap_or(0);
    let of_record = nmredata::Structure {
        atoms: drawn
            .atoms
            .iter()
            .map(|a| nmredata::Atom {
                element: a.element.clone(),
                position: [a.x, a.y, 0.0],
                charge: charge(a),
                isotope: None,
                unpaired: 0,
                hydrogens: hydrogens(a),
                label: None,
            })
            .collect(),
        bonds: drawn
            .bonds
            .iter()
            .map(|b| Bond {
                a: b.a as usize,
                b: b.b as usize,
                // Aromatic bonds were taken in without an order.
                order: if b.order == 0 { 4 } else { b.order },
                drawn: Drawn::Plain,
            })
            .collect(),
        ..nmredata::Structure::default()
    };
    let trouble = |why: Text| Refusal {
        code: "chem".into(),
        text: because(
            "The structure from the file cannot be drawn: {}.",
            "Die Struktur aus der Datei lässt sich nicht zeichnen: {}.",
            &why,
        ),
    };
    // The chemistry service gives aromatic bonds their order.
    let sdf = Record { structure: of_record, ..Record::default() }
        .to_sdf()
        .map_err(|e| trouble(crate::words::said(&e.to_string())))?;
    let end = sdf.find("M  END").map_or(sdf.len(), |at| at + "M  END\n".len());
    let molblock = sdf.get(..end).unwrap_or(&sdf);
    let answer = app
        .chem
        .call("mol.from_molblock", json!({ "molblock": molblock }), Duration::from_secs(20))
        .map_err(|e| trouble(e.why()))?;
    let mol: Mol = serde_json::from_value(answer).map_err(|e| trouble(e.why()))?;
    let bonds: Vec<_> =
        mol.bonds.iter().filter_map(|b| Some((b.a.checked_sub(1)?, b.b.checked_sub(1)?, b.order))).collect();
    let nodes = drawn
        .atoms
        .iter()
        .map(|a| Node { element: a.element.clone(), hydrogens: hydrogens(a), charge: charge(a) })
        .collect();
    let structure = Structure::new(nodes, bonds, true);
    let ids: Vec<Id> = drawn.atoms.iter().filter_map(|a| a.is.clone()).collect();
    let observed = candidates::observed(&ids, state, true);
    let one = case_engine::search::Candidate { identity: String::new(), assignments: vec![structure.clone()] };
    let stored = StoredCandidates { atoms: ids, candidates: vec![one], ..StoredCandidates::default() };
    // Without a prediction it is drawn all the same.
    let ranked = (!observed.is_empty())
        .then(|| candidates::ranked(app, &stored, &observed, state.sample().solvent.as_deref(), 1).ok())
        .flatten()
        .and_then(|list| list.items.into_iter().next());
    let mut shown = match ranked {
        Some(shown) => shown,
        None => candidates::drawn(app, &stored, &structure)?,
    };
    shown.rank = 0;
    shown.support = None;
    let places: BTreeSet<_> = drawn.atoms.iter().map(|a| (a.x.to_bits(), a.y.to_bits())).collect();
    if places.len() == drawn.atoms.len() {
        // Whoever knows the drawing recognises it.
        let of: HashMap<&Id, (f64, f64)> =
            drawn.atoms.iter().filter_map(|a| Some((a.is.as_ref()?, (a.x, a.y)))).collect();
        for atom in &mut shown.atoms {
            if let Some((x, y)) = atom.id.as_ref().and_then(|id| of.get(id)) {
                (atom.x, atom.y) = (*x, *y);
            }
        }
    }
    Ok(Some(shown))
}

/// The record as it stands in the file, with the atoms of the project its heavy atoms became.
pub struct Original {
    pub source: Id,
    pub name: String,
    pub record: Record,
    pub atoms: HashMap<usize, Id>,
}

pub fn original(app: &App, state: &State) -> Option<Original> {
    let by = Origin::Imported { by: BY.to_owned() };
    let drawn = state.all::<Fragment>().find(|f| f.origin == by)?;
    for source in state.all::<SourceFiles>() {
        let named = |path: &str| {
            let path = path.to_ascii_lowercase();
            [".sdf", ".sd", ".nmredata", ".mol"].iter().any(|end| path.ends_with(end))
        };
        let mut files = Vec::new();
        for file in source.files.iter().filter(|f| named(&f.path)) {
            files.push((file.path.clone(), app.with_desk(|desk| Ok(desk.store().file(&file.sha256)?)).ok()?));
        }
        if files.is_empty() {
            continue;
        }
        let files = MemorySource::new(source.name.clone(), files);
        let record = nmredata::scan(&files).iter().find_map(|find| nmredata::open(&files, find).ok());
        let Some(record) = record else { continue };
        let heavy = record.heavy_atoms();
        if heavy.len() != drawn.atoms.len() {
            continue;
        }
        let atoms = heavy.iter().zip(&drawn.atoms).filter_map(|(h, a)| Some((h.index, a.is.clone()?))).collect();
        return Some(Original { source: source.id.clone(), name: source.name.clone(), record, atoms });
    }
    None
}

/// What the window shows of it.
pub fn from_file(app: &App, state: &State) -> Result<Option<FromFile>, Refusal> {
    let Some(structure) = structure(app, state)? else { return Ok(None) };
    let Some(original) = original(app, state) else { return Ok(None) };
    let remarks = app.import_report(&original.source)?.record;
    Ok(Some(FromFile { name: original.name, structure, remarks }))
}

/// The signals of the file, each with the labels that are written for it now.
struct Renamed<'a>(Vec<(&'a nmredata::Signal, Vec<String>)>);

impl Renamed<'_> {
    /// What a label of the file is called now. Some files use one name for several signals; then the shift tells which is meant,
    /// and without one it may be any of them.
    fn of(&self, label: &str, place: Option<(f64, f64)>) -> Vec<String> {
        let all = || self.0.iter().filter(|(s, _)| s.label == label);
        let far = |shift: Option<f64>, (a, b): (f64, f64)| {
            shift.map_or(f64::INFINITY, |s| (a.min(b) - s).max(s - a.max(b)).max(0.0))
        };
        let nearest = place.and_then(|at| all().min_by(|x, y| far(x.0.shift, at).total_cmp(&far(y.0.shift, at))));
        match nearest {
            Some((_, new)) => new.clone(),
            None => all().flat_map(|(_, new)| new.iter().cloned()).collect(),
        }
    }

    /// The one signal a label stands for; none if there are several.
    fn one(&self, label: &str) -> Option<String> {
        let mut all = self.0.iter().filter(|(s, _)| s.label == label);
        let (_, new) = all.next()?;
        if all.next().is_some() { None } else { new.first().cloned() }
    }
}

impl Original {
    fn renamed(&self, labels: &Labels) -> Renamed<'_> {
        let new = |signal: &nmredata::Signal| {
            let mut list: Vec<String> = Vec::new();
            for atom in &signal.atoms {
                let Some(id) = self.record.carrier(*atom).and_then(|i| self.atoms.get(&i)) else { continue };
                // The atom itself, or hydrogens at it.
                let own = matches!(atom, AtomRef::Atom(i) if self.atoms.contains_key(i));
                let label =
                    if own { labels.heavy.get(id).map(String::as_str) } else { labels.proton(id, signal.shift) };
                list.extend(label.filter(|l| !list.iter().any(|x| x == l)).map(str::to_owned));
            }
            list
        };
        Renamed(self.record.assignment.iter().map(|s| (s, new(s))).collect())
    }

    /// The lists of the file with the present labels, without the correlations that were held back, rejected or removed since,
    /// and the correlations of the project that stand in them. `measured`: the project has integrals of its own.
    pub fn lists(&self, case: &Case, labels: &Labels, measured: bool) -> (Vec<SignalList>, BTreeSet<Id>) {
        let state = &case.state;
        let renamed = self.renamed(labels);
        let paths = case.chosen.as_ref().map(Paths::of);
        let by = Origin::Imported { by: BY.to_owned() };
        // Held back only because the structure in the file is too small for it: in that structure it belongs to the record.
        let long = |l: &Link| {
            let span = paths.as_ref().and_then(|p| p.shortest(l));
            case.from_file && l.status == LinkStatus::Held && l.origin == by && span.is_some_and(|n| n > reach(l)[1])
        };
        let correlations: HashMap<(usize, usize), nmredata::Correlation> =
            self.record.correlations().into_iter().map(|c| (c.from, c)).collect();
        let (mut written, mut dropped) = (BTreeSet::new(), BTreeSet::new());
        let mut out = Vec::new();
        for (n, list) in self.record.spectra.iter().enumerate() {
            if list.kind == ExperimentKind::Proton && list.dimensions == 1 && measured {
                continue;
            }
            let mut signals = Vec::new();
            for (m, signal) in list.signals.iter().enumerate() {
                let correlation = correlations.get(&(n, m)).filter(|c| !is_own(c));
                if let (Some(kind), Some(c)) = (link_of(list.kind), correlation) {
                    let ids = |of: &[usize]| of.iter().filter_map(|i| self.atoms.get(i).cloned()).collect::<Vec<Id>>();
                    let (a, b) = (ids(&c.a), ids(&c.b));
                    // Two cross-peaks of the file may say the same; each became a link of its own.
                    let link = state.all::<Link>().find(|l| {
                        l.kind == kind && l.a == a && l.b == b && !written.contains(&l.id) && !dropped.contains(&l.id)
                    });
                    let Some(link) = link else { continue };
                    if link.status != LinkStatus::Used && !long(link) {
                        dropped.insert(link.id.clone());
                        continue;
                    }
                    written.insert(link.id.clone());
                }
                signals.extend(with_labels(signal, &renamed));
            }
            let direct = list.nuclei.last().map_or("", String::as_str);
            out.push(SignalList {
                larmor_mhz: list.larmor_mhz.filter(|f| *f > 0.0).or_else(|| frequency(state, None, direct)),
                location: list.location.clone().filter(|l| !is_private(l)),
                signals,
                ..list.clone()
            });
        }
        (out, written)
    }

    /// The structure as it stands in the file, with its wedges, drawn hydrogens and names, instead of the one put together from
    /// the project, which knows only the constitution. Nothing happens if somebody has changed the drawing since.
    pub fn draw_in(&self, record: &mut Record, chosen: &Candidate, labels: &Labels) {
        let pair = |a: &Id, b: &Id| if a < b { (a.clone(), b.clone()) } else { (b.clone(), a.clone()) };
        let id = |i: u32| chosen.atoms.get(i as usize).and_then(|a| a.id.as_ref());
        let here: BTreeSet<_> = chosen.bonds.iter().filter_map(|b| Some(pair(id(b.a)?, id(b.b)?))).collect();
        let heavy = self.record.heavy_atoms();
        let ends = heavy.iter().flat_map(|a| a.bonds.iter().map(|(b, _)| (a.index, *b)));
        let there: BTreeSet<_> =
            ends.filter_map(|(a, b)| Some(pair(self.atoms.get(&a)?, self.atoms.get(&b)?))).collect();
        if here != there {
            return;
        }
        let index: HashMap<&Id, usize> = self.atoms.iter().map(|(i, id)| (id, *i)).collect();
        let place = |i: usize| chosen.atoms.get(i)?.id.as_ref().and_then(|id| index.get(id)).copied();
        let structure = &self.record.structure;
        let near = structure.neighbours();
        let drawn = |i: usize| near.get(i).into_iter().flatten().copied().filter(|h| !self.atoms.contains_key(h));
        let renamed = self.renamed(labels);
        for signal in &mut record.assignment {
            // The file knows which of two drawn hydrogens is meant.
            let stated = renamed.0.iter().filter(|(_, new)| new.contains(&signal.label));
            let mut atoms: BTreeSet<AtomRef> = stated.flat_map(|(s, _)| s.atoms.iter().copied()).collect();
            if atoms.is_empty() {
                atoms.extend(signal.atoms.iter().flat_map(|atom| match *atom {
                    AtomRef::Atom(i) => place(i).map(AtomRef::Atom).into_iter().collect::<Vec<_>>(),
                    AtomRef::HydrogensOf(i) => {
                        let Some(i) = place(i) else { return Vec::new() };
                        let own: Vec<AtomRef> = drawn(i).map(AtomRef::Atom).collect();
                        if own.is_empty() { vec![AtomRef::HydrogensOf(i)] } else { own }
                    }
                }));
            }
            signal.atoms = atoms.into_iter().collect();
        }
        let title = record.structure.title.clone();
        record.structure = structure.clone();
        if record.structure.title.is_empty() {
            record.structure.title = title;
        }
        let usable = |s: &&String| !s.is_empty() && !s.contains(char::is_whitespace) && !s.ends_with('\\');
        if let Some(smiles) = self.record.smiles.as_ref().filter(usable) {
            record.smiles = Some(smiles.clone());
        }
        record.inchi = self.record.inchi.clone().filter(|s| usable(&s));
    }

    /// Conditions of the measurement, couplings and exchangeable assignments.
    pub fn add_to(&self, record: &mut Record, labels: &Labels) {
        let renamed = self.renamed(labels);
        let one = |label: &String| renamed.one(label);
        record.temperature_k = self.record.temperature_k.filter(|k| *k > 0.0);
        record.ph = self.record.ph.filter(|ph| *ph > 0.0);
        record.concentration_mm = self.record.concentration_mm;
        for c in &self.record.couplings {
            if let (Some(a), Some(b)) = (one(&c.a), one(&c.b)) {
                record.couplings.push(Coupling { a, b, ..c.clone() });
            }
        }
        for set in &self.record.interchangeable {
            let groups: Vec<Vec<String>> = set.iter().map(|group| group.iter().filter_map(one).collect()).collect();
            if groups.len() > 1 && groups.iter().zip(set).all(|(new, old)| new.len() == old.len()) {
                record.interchangeable.push(groups);
            }
        }
        for set in &self.record.equivalent {
            let mut set: Vec<String> = set.iter().filter_map(one).collect();
            set.sort();
            set.dedup();
            if set.len() > 1 {
                record.equivalent.push(set);
            }
        }
    }

    /// Signals of the file that no label is left for.
    pub fn loose(&self, labels: &Labels) -> usize {
        self.renamed(labels).0.iter().filter(|(_, new)| new.is_empty()).count()
    }

    /// Names the file uses for more than one signal.
    pub fn twice(&self) -> usize {
        let mut seen = BTreeSet::new();
        let again: BTreeSet<&str> =
            self.record.assignment.iter().map(|s| s.label.as_str()).filter(|l| !seen.insert(*l)).collect();
        again.len()
    }

    /// Whether the record says something about itself that would be wrong or unasked for in another one.
    pub fn has_more(&self) -> bool {
        let r = &self.record;
        !(r.ids.is_empty() && r.authors.is_empty() && r.other.is_empty()) || r.model.is_some()
    }
}

/// A line of a list with other labels; none if nothing is left that says where it belongs.
fn with_labels(signal: &ListedSignal, renamed: &Renamed<'_>) -> Option<ListedSignal> {
    let mut signal = signal.clone();
    for position in &mut signal.at {
        let place = position.shift.map(|s| (s, position.until.unwrap_or(s)));
        let open = place.is_none() && position.labels.iter().any(|l| renamed.one(l).is_none());
        let mut list: Vec<String> = position.labels.iter().flat_map(|l| renamed.of(l, place)).collect();
        list.sort();
        list.dedup();
        position.labels = list;
        position.ambiguous = (position.ambiguous || open) && position.labels.len() > 1;
        if position.labels.is_empty() && position.shift.is_none() {
            return None;
        }
    }
    for coupling in signal.couplings.iter_mut().chain(&mut signal.couplings_indirect) {
        coupling.with = coupling.with.take().and_then(|label| renamed.one(&label));
    }
    Some(signal)
}

/// A place on somebody's computer. It is of no use to others and may name a person.
fn is_private(location: &str) -> bool {
    let place = location.trim().trim_start_matches("file:");
    let place = place.strip_prefix("//").unwrap_or(place);
    let drive = place.as_bytes().get(1) == Some(&b':');
    drive || place.starts_with(['/', '\\', '~'])
}

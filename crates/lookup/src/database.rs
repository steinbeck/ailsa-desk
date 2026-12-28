//! The reference database: an SQLite file with the tables `compounds`, `shifts` and `schema_meta`, only ever read.

use crate::compare::{Fit, Observed, Pairs, Signal, Tolerance, compare, distinct, order, same};
use crate::formula::Formula;
use crate::{Problem, index};
use rusqlite::{Connection, OpenFlags, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use std::path::Path;
use ts_rs::TS;

/// Where a compound comes from, and with it what its shifts are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(rename = "LookupSource")]
pub enum Source {
    /// Natural products; all shifts are predicted.
    Coconut,
    /// All shifts are measured.
    Nmrshiftdb,
}

impl Source {
    fn named(name: &str) -> Option<Self> {
        match name {
            "coconut" => Some(Self::Coconut),
            "nmrshiftdb" => Some(Self::Nmrshiftdb),
            _ => None,
        }
    }
}

/// What the database holds, as it says itself.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[ts(rename = "LookupContents")]
pub struct Contents {
    /// Natural products of COCONUT.
    #[ts(type = "number")]
    pub coconut: u64,
    /// Compounds of nmrshiftdb2.
    #[ts(type = "number")]
    pub nmrshiftdb: u64,
    /// `COCONUT 2.0, December 2026 release`
    pub release: Option<String>,
    /// What predicted the shifts: `shiftpred 1.2.0`.
    pub predictor: Option<String>,
    /// When the shifts were computed.
    pub made: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Query {
    pub signals: Vec<Signal>,
    /// Without a formula every compound is compared, which needs the list made by [`index::build`].
    pub formula: Option<Formula>,
    pub tolerance: Tolerance,
    pub most: usize,
}

/// Answer to a [`Query`], best first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(rename = "LookupFound")]
pub struct Found {
    /// Compounds compared.
    #[ts(type = "number")]
    pub compared: u64,
    /// Compounds with this formula that have no shifts and could not be compared.
    #[ts(type = "number")]
    pub without_shifts: u64,
    pub hits: Vec<Hit>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(rename = "LookupHit")]
pub struct Hit {
    /// Row in the database.
    #[ts(type = "number")]
    pub id: i64,
    /// Name for nmrshiftdb2, number of the entry for COCONUT (`CNP0523576.1`); may be empty.
    pub name: String,
    pub source: Source,
    pub formula: String,
    pub smiles: String,
    pub inchi: String,
    pub inchikey: String,
    /// Orders the results, from 0 to 1. Not a probability.
    pub score: f64,
    /// Results with the same number fit equally well; 1 is the best group.
    pub group: u32,
    /// Mean and largest absolute deviation of the signals that found a shift.
    pub mean: Option<f64>,
    pub largest: Option<f64>,
    /// One per signal, by falling shift.
    pub lines: Vec<Line>,
    /// Shifts of the compound that no signal took.
    pub missing: Vec<Reference>,
}

/// A signal and the shift it was compared with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(rename = "LookupLine")]
pub struct Line {
    pub signal: Signal,
    pub reference: Option<Reference>,
    /// Shift of the compound minus signal, in ppm.
    pub deviation: Option<f64>,
    /// What was allowed here.
    pub tolerance: f64,
}

/// A 13C shift of a known compound.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(rename = "LookupReference")]
pub struct Reference {
    pub shift: f64,
    pub hydrogens: Option<u8>,
    /// Position of the carbon in the SMILES, from 1; none if the database does not tell.
    pub atom: Option<u32>,
    /// Predicted, and the predictor knew few similar surroundings.
    pub unsure: bool,
}

pub(crate) struct Compound {
    id: i64,
    name: String,
    smiles: String,
    formula: String,
    inchi: String,
    inchikey: String,
    carbons: u32,
    source: Source,
}

impl Compound {
    const COLUMNS: &str = "id, name, smiles, formula, inchi, inchi_key, carbon_count, source";

    fn of(row: &Row<'_>) -> rusqlite::Result<Self> {
        let source: String = row.get(7)?;
        Ok(Self {
            id: row.get(0)?,
            name: row.get(1)?,
            smiles: row.get(2)?,
            formula: row.get(3)?,
            inchi: row.get(4)?,
            inchikey: row.get(5)?,
            carbons: row.get(6)?,
            // Anything unknown is shown as the source with the weaker claim.
            source: Source::named(&source).unwrap_or(Source::Coconut),
        })
    }
}

/// Hydrogens as the database states them; other values mean nothing.
pub(crate) fn hydrogens(value: Option<i64>) -> Option<u8> {
    value.and_then(|h| u8::try_from(h).ok()).filter(|h| *h <= 3)
}

pub struct Database {
    connection: Connection,
}

impl Database {
    /// Opens the file for reading and makes sure that it is the database.
    pub fn open(path: &Path) -> Result<Self, Problem> {
        let not = |e: &dyn std::fmt::Display| Problem::NotTheDatabase(e.to_string());
        if !path.is_file() {
            return Err(std::io::Error::from(std::io::ErrorKind::NotFound).into());
        }
        let connection =
            Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
        for (table, columns) in [("compounds", Compound::COLUMNS), ("shifts", "id, compound_id, atom_index, shift_ppm")]
        {
            connection.prepare(&format!("SELECT {columns} FROM {table} LIMIT 1")).map_err(|e| not(&e))?;
        }
        Ok(Self { connection })
    }

    pub(crate) fn connection(&self) -> &Connection {
        &self.connection
    }

    /// Reads every compound once; takes seconds.
    pub fn contents(&self) -> Result<Contents, Problem> {
        let mut contents = Contents::default();
        let mut counts = self.connection.prepare("SELECT source, COUNT(*) FROM compounds GROUP BY source")?;
        let mut rows = counts.query([])?;
        while let Some(row) = rows.next()? {
            let (source, n): (String, i64) = (row.get(0)?, row.get(1)?);
            let n = u64::try_from(n).unwrap_or(0);
            match Source::named(&source) {
                Some(Source::Coconut) => contents.coconut = n,
                Some(Source::Nmrshiftdb) => contents.nmrshiftdb = n,
                None => {}
            }
        }
        let meta = |key: &str| -> Result<Option<String>, Problem> {
            Ok(self
                .connection
                .query_row("SELECT value FROM schema_meta WHERE key = ?1", [key], |r| r.get(0))
                .optional()?)
        };
        contents.release = meta("coconut_release")?;
        contents.predictor = match (meta("shifts_source")?, meta("shiftpred_version")?) {
            (Some(name), Some(version)) => Some(format!("{name} {version}")),
            _ => None,
        };
        contents.made = meta("shifts_built_utc")?;
        Ok(contents)
    }

    /// Compares the signals with the compounds of the formula, or with all compounds using the list at `list`.
    pub fn search(&self, query: &Query, list: &Path, cancelled: &(dyn Fn() -> bool + Sync)) -> Result<Found, Problem> {
        let observed = Observed::new(&query.signals, query.tolerance);
        let mut compared = 0;
        let mut without_shifts = 0;
        let mut all: Vec<(Compound, Vec<Known>, Fit)> = Vec::new();
        let mut pairs = Pairs::default();
        let with_formula = query.formula.is_some();
        let mut add = |compound: Compound, known: Vec<Known>| {
            let (_, fit) = fit_of(&observed, &compound, &known, with_formula, &mut pairs);
            all.push((compound, known, fit));
        };
        if let Some(formula) = &query.formula {
            for spelling in formula.stored_as() {
                for compound in self.of_formula(&spelling)? {
                    if cancelled() {
                        return Err(Problem::Cancelled);
                    }
                    let known = self.shifts_of(compound.id)?;
                    if known.is_empty() {
                        without_shifts += 1;
                        continue;
                    }
                    compared += 1;
                    add(compound, known);
                }
            }
        } else {
            let best = index::best(list, &observed, query.most, cancelled)?;
            compared = best.compared;
            for id in best.ids {
                let Some(compound) = self.compound(id)? else {
                    return Err(Problem::Index("it does not belong to this database".into()));
                };
                let known = self.shifts_of(id)?;
                add(compound, known);
            }
        }
        // The last two keys only make the order of exact ties reproducible; they are those of AILSA.
        all.sort_by(|(a, _, x), (b, _, y)| {
            order(x, y).then_with(|| a.name.cmp(&b.name)).then_with(|| a.id.to_string().cmp(&b.id.to_string()))
        });
        let mut hits: Vec<Hit> = Vec::new();
        let mut group = 0;
        let mut last: Option<Fit> = None;
        for (compound, known, fit) in all.into_iter().take(query.most) {
            if last.is_none_or(|l| !same(&l, &fit)) {
                group += 1;
                last = Some(fit);
            }
            hits.push(hit(compound, &known, with_formula, group, &observed));
        }
        Ok(Found { compared, without_shifts, hits })
    }

    fn of_formula(&self, formula: &str) -> Result<Vec<Compound>, Problem> {
        let mut find = self.connection.prepare_cached(&format!(
            "SELECT {} FROM compounds WHERE formula_normalized = ?1 ORDER BY id",
            Compound::COLUMNS
        ))?;
        Ok(find.query_map([formula], Compound::of)?.collect::<Result<_, _>>()?)
    }

    fn compound(&self, id: i64) -> Result<Option<Compound>, Problem> {
        let mut find =
            self.connection.prepare_cached(&format!("SELECT {} FROM compounds WHERE id = ?1", Compound::COLUMNS))?;
        Ok(find.query_row([id], Compound::of).optional()?)
    }

    /// SMILES and InChI of a compound, for drawing it.
    pub fn structure(&self, id: i64) -> Result<Option<(String, String)>, Problem> {
        Ok(self.compound(id)?.map(|c| (c.smiles, c.inchi)))
    }

    /// In the order of the table, which decides when two shifts are equally near.
    fn shifts_of(&self, id: i64) -> Result<Vec<Known>, Problem> {
        let mut find = self.connection.prepare_cached(
            "SELECT shift_ppm, hydrogen_count, atom_index, status FROM shifts WHERE compound_id = ?1 ORDER BY id",
        )?;
        let known = find.query_map([id], |row| {
            let atom: Option<i64> = row.get(2)?;
            let status: Option<String> = row.get(3)?;
            Ok(Known {
                shift: row.get(0)?,
                hydrogens: hydrogens(row.get(1)?),
                atom: atom.and_then(|a| u32::try_from(a).ok()),
                unsure: status.is_some_and(|s| s != "ok"),
            })
        })?;
        Ok(known.collect::<Result<_, _>>()?)
    }
}

type Known = Reference;

impl Known {
    fn signal(&self) -> Signal {
        Signal { shift: self.shift, hydrogens: self.hydrogens }
    }
}

/// Compares a compound, and says which of its shifts were compared.
fn fit_of(
    observed: &Observed,
    compound: &Compound,
    known: &[Known],
    with_formula: bool,
    pairs: &mut Pairs,
) -> (Vec<usize>, Fit) {
    let all: Vec<Signal> = known.iter().map(Known::signal).collect();
    if with_formula {
        let fit = compare(observed, &all, Some(compound.carbons), pairs);
        return ((0..all.len()).collect(), fit);
    }
    let rated = distinct(&all);
    let shifts: Vec<Signal> = rated.iter().filter_map(|i| all.get(*i).copied()).collect();
    let fit = compare(observed, &shifts, None, pairs);
    (rated, fit)
}

fn hit(compound: Compound, known: &[Known], with_formula: bool, group: u32, observed: &Observed) -> Hit {
    let mut pairs = Pairs::default();
    let (rated, fit) = fit_of(observed, &compound, known, with_formula, &mut pairs);
    let of_signal: Vec<Option<usize>> = pairs.of_signal.iter().map(|i| i.and_then(|i| rated.get(i).copied())).collect();
    // Atom numbers follow the SMILES. nmrshiftdb2 entries come without one, so their numbers point nowhere.
    let numbered = !compound.smiles.is_empty();
    let told = |i: usize| known.get(i).map(|k| Reference { atom: k.atom.filter(|_| numbered), ..k.clone() });
    let mut lines: Vec<Line> = observed
        .signals
        .iter()
        .zip(&of_signal)
        .map(|(signal, i)| {
            let reference = i.and_then(told);
            Line {
                signal: *signal,
                deviation: reference.as_ref().map(|r| r.shift - signal.shift),
                reference,
                tolerance: observed.tolerance.at(signal.shift),
            }
        })
        .collect();
    lines.sort_by(|a, b| b.signal.shift.total_cmp(&a.signal.shift));
    let mut missing: Vec<Reference> =
        (0..known.len()).filter(|i| !of_signal.contains(&Some(*i))).filter_map(told).collect();
    missing.sort_by(|a, b| b.shift.total_cmp(&a.shift));
    Hit {
        id: compound.id,
        name: compound.name,
        source: compound.source,
        formula: compound.formula,
        smiles: compound.smiles,
        inchi: compound.inchi,
        inchikey: compound.inchikey,
        score: fit.score,
        group,
        mean: fit.mean.is_finite().then_some(fit.mean),
        largest: lines.iter().filter_map(|l| l.deviation).map(f64::abs).reduce(f64::max),
        lines,
        missing,
    }
}

//! The search gives what AILSA gives, line by line, on a small database.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use lookup::{Database, Formula, Problem, Query, Signal, Source, Tolerance, build_index};
use rusqlite::{Connection, params};
use serde::Deserialize;
use std::path::{Path, PathBuf};

fn data(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name);
    std::fs::read_to_string(path).unwrap()
}

struct Small {
    folder: tempfile::TempDir,
    database: Database,
}

impl Small {
    fn list(&self) -> PathBuf {
        self.folder.path().join("shifts.bin")
    }
}

fn small() -> Small {
    // A path as users have it.
    let folder = tempfile::Builder::new().prefix("Müller & Söhne #1 ").tempdir().unwrap();
    let path = folder.path().join("small.db");
    let mut made = Connection::open(&path).unwrap();
    made.execute_batch(
        "CREATE TABLE compounds (id INTEGER PRIMARY KEY, name TEXT, smiles TEXT, formula TEXT, formula_normalized TEXT,
             inchi TEXT, inchi_key TEXT, carbon_count INTEGER, source TEXT);
         CREATE TABLE shifts (id INTEGER PRIMARY KEY, compound_id INTEGER, atom_index INTEGER, shift_ppm REAL,
             hydrogen_count INTEGER, sigma REAL, status TEXT, support INTEGER);
         CREATE TABLE schema_meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
         INSERT INTO schema_meta VALUES ('coconut_release', 'COCONUT, some'), ('shifts_source', 'shiftpred'),
             ('shiftpred_version', '1.2.0');",
    )
    .unwrap();
    let all = made.transaction().unwrap();
    for line in data("compounds.tsv").lines() {
        let f: Vec<&str> = line.split('\t').collect();
        all.execute(
            "INSERT INTO compounds VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                f[0].parse::<i64>().unwrap(),
                f[1],
                f[2],
                f[3],
                f[4],
                f[5],
                f[6],
                f[7].parse::<i64>().unwrap(),
                f[8]
            ],
        )
        .unwrap();
        for shift in f[9].split_whitespace() {
            let s: Vec<&str> = shift.split(':').collect();
            all.execute(
                "INSERT INTO shifts (compound_id, atom_index, shift_ppm, hydrogen_count, status) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    f[0].parse::<i64>().unwrap(),
                    s[0].parse::<i64>().unwrap(),
                    s[1].parse::<f64>().unwrap(),
                    s[2].parse::<i64>().ok(),
                    if s[3] == "u" { "low support" } else { "ok" }
                ],
            )
            .unwrap();
        }
    }
    all.commit().unwrap();
    let small = Small { database: Database::open(&path).unwrap(), folder };
    build_index(&small.database, &small.list(), &|| false, &mut |_, _| {}).unwrap();
    small
}

#[derive(Deserialize)]
struct Asked {
    signals: Vec<Signal>,
    formula: Option<String>,
    tolerance: Option<f64>,
}

#[derive(Deserialize)]
struct Expected {
    compared: u64,
    without_shifts: u64,
    hits: Vec<ExpectedHit>,
}

#[derive(Deserialize)]
struct ExpectedHit {
    id: i64,
    score: f64,
    group: u32,
    pairs: Vec<(f64, f64)>,
    unmatched: Vec<f64>,
    missing: Vec<f64>,
}

#[test]
fn every_answer_is_the_one_of_ailsa() {
    let small = small();
    let asked: Vec<Asked> = serde_json::from_str(&data("queries.json")).unwrap();
    let expected: Vec<Expected> = serde_json::from_str(&data("expected.json")).unwrap();
    assert!(asked.len() >= 20 && asked.len() == expected.len());
    assert!(asked.iter().any(|a| a.formula.is_none()));
    let mut lines = 0;
    for (n, (a, e)) in asked.into_iter().zip(expected).enumerate() {
        let without_formula = a.formula.is_none();
        let query = Query {
            signals: a.signals,
            formula: a.formula.map(|f| Formula::parse(&f, 0).unwrap()),
            tolerance: a.tolerance.map_or(Tolerance::Usual, Tolerance::Fixed),
            most: 20,
        };
        let found = small.database.search(&query, &small.list(), &|| false).unwrap();
        assert_eq!((found.compared, found.without_shifts), (e.compared, e.without_shifts), "query {n}");
        let ours: Vec<i64> = found.hits.iter().map(|h| h.id).collect();
        assert_eq!(ours, e.hits.iter().map(|h| h.id).collect::<Vec<_>>(), "query {n}");
        for (ours, theirs) in found.hits.iter().zip(&e.hits) {
            assert!((ours.score - theirs.score).abs() < 1e-12, "query {n}, compound {}", ours.id);
            assert_eq!(ours.group, theirs.group, "query {n}, compound {}", ours.id);
            let mut rising: Vec<_> = ours.lines.iter().collect();
            rising.sort_by(|a, b| a.signal.shift.total_cmp(&b.signal.shift));
            let pairs: Vec<(f64, f64)> =
                rising.iter().filter_map(|l| Some((l.signal.shift, l.reference.as_ref()?.shift))).collect();
            let free: Vec<f64> = rising.iter().filter(|l| l.reference.is_none()).map(|l| l.signal.shift).collect();
            assert_eq!(pairs, theirs.pairs, "query {n}, compound {}", ours.id);
            assert_eq!(free, theirs.unmatched, "query {n}, compound {}", ours.id);
            let mut missing: Vec<f64> = ours.missing.iter().map(|m| m.shift).collect();
            if without_formula {
                // AILSA was given equal shifts once; the app also returns the others.
                missing.dedup();
                missing.retain(|m| theirs.missing.contains(m));
            }
            assert_eq!(missing, theirs.missing, "query {n}, compound {}", ours.id);
            lines += pairs.len();
        }
    }
    assert!(lines > 1000, "{lines}");
}

fn signals(shifts: &[f64]) -> Vec<Signal> {
    shifts.iter().map(|s| Signal { shift: *s, hydrogens: None }).collect()
}

#[test]
fn predicted_and_measured_shifts_are_told_apart() {
    let small = small();
    let query = |formula: Option<&str>| Query {
        signals: signals(&[214.5, 61.35, 48.2, 44.85, 40.1, 31.95, 26.4, 21.33, 17.8, 11.71]),
        formula: formula.map(|f| Formula::parse(f, 0).unwrap()),
        tolerance: Tolerance::Usual,
        most: 5,
    };
    for formula in [Some("C10H16O"), None] {
        let found = small.database.search(&query(formula), &small.list(), &|| false).unwrap();
        // Two entries with the same shifts: one group. The one without a name comes first, as with AILSA.
        assert_eq!(found.hits[..2].iter().map(|h| (h.id, h.group)).collect::<Vec<_>>(), [(901, 1), (900, 1)]);
        assert_eq!(found.hits[1].name, "Invented ketone");
        assert_eq!((found.hits[1].source, found.hits[1].mean), (Source::Nmrshiftdb, Some(0.0)));
        // Without a SMILES the number of an atom would point nowhere.
        assert!(found.hits[1].lines.iter().all(|l| l.reference.as_ref().unwrap().atom.is_none()));
        let predicted = found.hits.iter().find(|h| h.source == Source::Coconut).unwrap();
        assert!(predicted.name.starts_with("CNP"));
        assert!(predicted.lines.iter().filter_map(|l| l.reference.as_ref()).all(|r| r.atom.is_some()));
    }
    let contents = small.database.contents().unwrap();
    assert_eq!((contents.coconut, contents.nmrshiftdb), (296, 4));
    assert_eq!(contents.predictor.as_deref(), Some("shiftpred 1.2.0"));
}

#[test]
fn compounds_without_shifts_are_counted_and_not_ranked() {
    let small = small();
    let query =
        Query { signals: signals(&[20.0]), formula: Formula::parse("H2O", 0), tolerance: Tolerance::Usual, most: 5 };
    let found = small.database.search(&query, &small.list(), &|| false).unwrap();
    assert_eq!((found.compared, found.without_shifts, found.hits.len()), (0, 1, 0));
}

#[test]
fn a_search_can_be_stopped() {
    let small = small();
    for formula in [None, Formula::parse("C10H16O", 0)] {
        let query = Query { signals: signals(&[20.0]), formula, tolerance: Tolerance::Usual, most: 5 };
        let outcome = small.database.search(&query, &small.list(), &|| true);
        assert!(matches!(outcome, Err(Problem::Cancelled)));
    }
}

#[test]
fn damaged_and_foreign_files_are_refused() {
    let small = small();
    let path = small.folder.path().join("other");
    assert!(matches!(Database::open(&path), Err(Problem::Io(_))));
    std::fs::write(&path, vec![7; 10_000]).unwrap();
    assert!(Database::open(&path).is_err());
    std::fs::remove_file(&path).unwrap();
    Connection::open(&path).unwrap().execute_batch("CREATE TABLE compounds (id INTEGER)").unwrap();
    assert!(matches!(Database::open(&path), Err(Problem::NotTheDatabase(_))));

    let query = Query { signals: signals(&[20.0]), formula: None, tolerance: Tolerance::Usual, most: 5 };
    let ask = |list: &Path| small.database.search(&query, list, &|| false);
    let whole = std::fs::read(small.list()).unwrap();
    assert!(matches!(ask(&small.folder.path().join("nothing")), Err(Problem::Index(_))));
    for damage in [&whole[..10], &whole[..whole.len() - 1], b"ADSHIFT0", &[whole.as_slice(), &[0; 4]].concat()] {
        std::fs::write(&path, damage).unwrap();
        assert!(matches!(ask(&path), Err(Problem::Index(_))));
    }
    // Counts that would need more memory than there is.
    let mut huge = whole.clone();
    huge[8..20].fill(0xff);
    std::fs::write(&path, &huge).unwrap();
    assert!(matches!(ask(&path), Err(Problem::Index(_))));
}

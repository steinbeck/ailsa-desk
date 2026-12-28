//! `search <database> <list of shifts> <queries.json>`: answers as JSON, for `tools/lookup/against_ailsa.py`.
//!
//! Makes the list of shifts if it is missing. Times go to standard error.
#![allow(clippy::print_stdout, clippy::print_stderr)]

use lookup::{Database, Formula, Query, Signal, Tolerance, build_index};
use serde::Deserialize;
use std::path::Path;
use std::time::Instant;

#[derive(Deserialize)]
struct Asked {
    signals: Vec<Signal>,
    formula: Option<String>,
    tolerance: Option<f64>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [database, list, queries] = arguments.as_slice() else {
        return Err("usage: search <database> <list of shifts> <queries.json>".into());
    };
    let begun = Instant::now();
    let database = Database::open(Path::new(database))?;
    eprintln!("opened in {:.3} s", begun.elapsed().as_secs_f64());
    let list = Path::new(list);
    if !list.exists() {
        let begun = Instant::now();
        build_index(&database, list, &|| false, &mut |_, _| {})?;
        eprintln!("list made in {:.1} s", begun.elapsed().as_secs_f64());
        let begun = Instant::now();
        eprintln!("{:?} in {:.1} s", database.contents()?, begun.elapsed().as_secs_f64());
    }
    let mut answers = Vec::new();
    for asked in serde_json::from_slice::<Vec<Asked>>(&std::fs::read(queries)?)? {
        let formula = asked.formula.as_deref().map(|f| Formula::parse(f, 0).ok_or("not a formula")).transpose()?;
        let query = Query {
            signals: asked.signals,
            formula,
            tolerance: asked.tolerance.map_or(Tolerance::Usual, Tolerance::Fixed),
            most: 20,
        };
        let begun = Instant::now();
        let found = database.search(&query, list, &|| false)?;
        eprintln!(
            "{:6.3} s  {:7} compounds  {}",
            begun.elapsed().as_secs_f64(),
            found.compared,
            asked.formula.as_deref().unwrap_or("any formula")
        );
        answers.push(found);
    }
    println!("{}", serde_json::to_string(&answers)?);
    Ok(())
}

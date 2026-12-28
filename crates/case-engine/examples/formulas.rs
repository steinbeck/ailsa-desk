//! Lists the formulas for exact masses, for comparison with an independent enumeration (`tools/verify/check_formulas.py`).
//!
//! Reads one question per line from standard input: `<m/z> <ion> <ppm> <elements>`, for example
//! `195.0877 [M+H]+ 5 C,H,N,O,S:0-2`. Writes for each a line `# <question> <total> <impossible> <complete> <ms>`, then the
//! formulas with the calculated ratio, the deviation and the isotope pattern.

use case_engine::mass::{ElementRange, Ion, Query, formulas, isotope_pattern};
use std::io::{BufRead, Write};
use std::time::Instant;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut out = std::io::BufWriter::new(std::io::stdout());
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        let parts: Vec<&str> = line.split_whitespace().collect();
        let [mz, ion, ppm, elements] = parts.as_slice() else { return Err("four fields expected".into()) };
        let mut query = Query::new(mz.parse()?, Ion::parse(ion)?, ppm.parse()?);
        query.most = usize::MAX;
        query.elements = elements.split(',').map(range).collect::<Result<_, _>>()?;
        let start = Instant::now();
        let found = formulas(&query)?;
        let ms = start.elapsed().as_secs_f64() * 1e3;
        writeln!(out, "# {line} {} {} {} {ms:.2}", found.total, found.impossible, found.complete)?;
        for c in &found.candidates {
            write!(out, "{} {:.7} {:.5} {}", c.formula, c.mz, c.deviation_ppm, c.unsaturation)?;
            for p in isotope_pattern(&c.formula, &query.ion).iter().take(6) {
                write!(out, " {}:{:.5}:{:.6}", p.offset, p.mz, p.relative)?;
            }
            writeln!(out)?;
        }
    }
    Ok(out.flush()?)
}

/// `S:0-2`, `C:1-` or `N`.
fn range(text: &str) -> Result<ElementRange, Box<dyn std::error::Error>> {
    let (element, bounds) = text.split_once(':').unwrap_or((text, "0-"));
    let (min, max) = bounds.split_once('-').ok_or("range expected")?;
    Ok(ElementRange::new(element, min.parse()?, if max.is_empty() { None } else { Some(max.parse()?) }))
}

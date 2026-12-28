//! Reading what LSD leaves behind.

use crate::graph::Structure;
use crate::problem::{Assignment, Problem};
use std::io::BufRead;

/// What LSD said on its way.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    /// `error 250 - ...` with its explanation, if the input was rejected.
    pub error: Option<String>,
    /// The error does not mean that the input is malformed, but that nothing can satisfy it.
    pub contradiction: bool,
    /// Stopped by its own clock (MAXT) or by a stop file.
    pub stopped: bool,
    pub solutions: Option<u32>,
}

/// Errors by which LSD says that there is no solution, as observed with version 3.5.3: two correlations of the same atoms
/// ask for different lengths (258), an atom needs more neighbours than it has room for (283), odd number of sp2 atoms (390), odd sum of valences (391), too few bonds to connect all atoms
/// (392), a bond that closes a part of the molecule off (420).
const CONTRADICTIONS: [u32; 6] = [258, 283, 390, 391, 392, 420];

/// Reads the messages on stdout and stderr.
pub fn read_report(messages: &str) -> Report {
    let mut report = Report::default();
    let lines: Vec<&str> = messages.lines().map(str::trim).collect();
    for (i, line) in lines.iter().enumerate() {
        let lower = line.to_ascii_lowercase();
        if report.error.is_none() && lower.starts_with("error") && lower.chars().any(|c| c.is_ascii_digit()) {
            let more = lines[i + 1..].iter().find(|l| !l.is_empty()).copied().unwrap_or("");
            report.error = Some(format!("{line} {more}").trim().to_owned());
            let number = lower.split_whitespace().nth(1).and_then(|n| n.parse().ok());
            report.contradiction = number.is_some_and(|n| CONTRADICTIONS.contains(&n));
        }
        if lower.contains("aborted by user") || lower.contains("time limit") {
            report.stopped = true;
        }
        if lower.contains("solution") {
            let number =
                lower.split(|c: char| !c.is_ascii_digit()).find(|t| !t.is_empty()).and_then(|t| t.parse().ok());
            if number.is_some() {
                report.solutions = number;
            } else if lower.contains("no solution") {
                report.solutions = Some(0);
            }
        }
    }
    report
}

/// Reads the solutions of a `.sol` file one by one and hands each to `take`, which returns `false` to stop.
///
/// The file repeats the input, followed by a line `OUTLSD` and for each solution a header `atoms number` and one line per
/// atom: status, element, valence, hydrogens, two counts, charge, then pairs of neighbour and bond order. A single `0`
/// closes the list. Returns the number of solutions read, or a message if the file breaks off.
pub fn read_solutions(
    reader: impl BufRead,
    problem: &Problem,
    assignment: &Assignment,
    mut take: impl FnMut(Structure) -> bool,
) -> Result<u32, String> {
    let mut lines = reader.lines().map(|l| l.map_err(|e| e.to_string()));
    loop {
        match lines.next() {
            None => return Err("the file holds no list of solutions".into()),
            Some(line) => {
                if line?.trim_end() == "OUTLSD" {
                    break;
                }
            }
        }
    }
    let mut count = 0;
    loop {
        let Some(header) = lines.next() else { return Err(format!("the list breaks off after {count} solutions")) };
        let header = header?;
        let numbers: Vec<usize> = header.split_whitespace().filter_map(|t| t.parse().ok()).collect();
        let atoms = match numbers.as_slice() {
            [] => continue,
            [0] => return Ok(count),
            [atoms, _] => *atoms,
            _ => return Err(format!("unexpected line “{}”", header.trim())),
        };
        if atoms != problem.atoms.len() {
            return Err(format!("{atoms} atoms in the solution, {} in the problem", problem.atoms.len()));
        }
        let mut bonds = Vec::new();
        for i in 0..atoms {
            let Some(line) = lines.next() else { return Err(format!("the list breaks off after {count} solutions")) };
            let line = line?;
            let fields: Vec<&str> = line.split_whitespace().skip(7).collect();
            for pair in fields.chunks(2) {
                let [to, order] = pair else { continue };
                let (Ok(to), Ok(order)) = (to.parse::<usize>(), order.parse::<u8>()) else {
                    return Err(format!("unexpected line “{}”", line.trim()));
                };
                if to > atoms || order > 3 {
                    return Err(format!("unexpected line “{}”", line.trim()));
                }
                if to > i + 1 {
                    bonds.push((i, to - 1, order));
                }
            }
        }
        count += 1;
        if !take(Structure::of(problem, assignment, bonds)) {
            return Ok(count);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::problem::AtomSpec;

    fn ethanol() -> (Problem, Assignment) {
        let atom = |element: &str, h: u8| AtomSpec {
            element: element.into(),
            label: element.into(),
            shift: None,
            hydrogens: vec![h],
            hybrid: vec![3],
            charge: 0,
            valence: None,
            or_valences: Vec::new(),
            class: None,
        };
        let problem = Problem { atoms: vec![atom("C", 3), atom("C", 2), atom("O", 1)], ..Problem::default() };
        (problem, Assignment { hydrogens: vec![3, 2, 1], hybrid: vec![3, 3, 3] })
    }

    const SOL: &str = "# From file: x.lsd.\nMULT 1 C 3 3 ; OUTLSD\n#\nOUTLSD\n3 1\n 1  C 4 3 1 1  0   2 1   0 0   0 0   0 0\n 1  C 4 2 2 2  0   1 1   3 1   0 0   0 0\n 1  O 2 1 1 1  0   2 1   0 0   0 0   0 0\n0\n";

    #[test]
    fn reads_a_solution() {
        let (problem, assignment) = ethanol();
        let mut found = Vec::new();
        let count = read_solutions(SOL.as_bytes(), &problem, &assignment, |s| {
            found.push(s);
            true
        });
        assert_eq!(count, Ok(1));
        assert_eq!(found[0].bonds, [(0, 1, 1), (1, 2, 1)]);
    }

    #[test]
    fn a_list_that_breaks_off_is_an_error() {
        let (problem, assignment) = ethanol();
        for cut in [SOL.len() - 2, SOL.len() - 40, 30] {
            assert!(read_solutions(&SOL.as_bytes()[..cut], &problem, &assignment, |_| true).is_err(), "{cut}");
        }
    }

    #[test]
    fn messages_are_told_apart() {
        let error = read_report("error 250 - 12 commands read\nH-5 is not defined by an HMQC command\n");
        assert!(!error.contradiction);
        assert!(error.error.unwrap().contains("H-5 is not defined"));
        let full =
            read_report("error 283 - 63 commands read\nAttempting to bind atoms 8 and 14 but 14 has already reached\n");
        assert!(full.contradiction && full.error.is_some());
        assert_eq!(read_report("172 solutions found.").solutions, Some(172));
        assert_eq!(read_report("No solution found.\nmax stack level: 12").solutions, Some(0));
        assert!(read_report("Aborted by user (time limit) after 17 solutions.").stopped);
    }
}

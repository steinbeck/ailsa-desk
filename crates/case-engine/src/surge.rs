//! Surge by Brendan McKay, Mehmet Aziz Yirik and Christoph Steinbeck: all isomers of a molecular formula.
//!
//! Surge (<https://github.com/StructureGenerator/surge>, Apache-2.0) is driven as a separate program. The options follow
//! its manual for version 2.0. It knows formula and small rings only; it never sees a correlation, and its structures do
//! not say which carbon is which. The numbers it reports count placements of double bonds separately, as published
//! numbers of isomers do; candidates of a search do not (see [`Structure::identity`]).

use crate::engine::{Abilities, End, Engine, Input, Line, MISSING, Part, Task, Unable};
use crate::formula::{Formula, valence};
use crate::graph::{Node, Structure};
use crate::problem::{Assignment, Problem};
use crate::process;
use crate::search::Cancel;
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::ChildStdout;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
use std::time::{Duration, Instant};

/// Symbols Surge uses for an element with another valence than the usual one.
const SPECIAL: [(&str, u8, &str); 4] = [("N", 5, "Nx"), ("P", 5, "Px"), ("S", 4, "Sx"), ("S", 6, "Sy")];

/// Options that limit the number of closed paths of a size.
const CYCLES: [(u8, &str); 4] = [(3, "-t0"), (4, "-f0"), (5, "-p0"), (6, "-h0")];

/// Structures handed over at once.
const BATCH: usize = 256;

/// Surge at a place on the disk.
#[derive(Debug, Clone)]
pub struct Surge {
    program: PathBuf,
}

impl Surge {
    pub fn new(program: &Path) -> Self {
        Self { program: program.to_owned() }
    }

    /// Number of isomers of a formula with the usual valences, without listing them. Much faster than a search:
    /// 452 458 isomers of C10H16O take a fraction of a second.
    pub fn count(&self, formula: &Formula, time: Duration, cancel: &Cancel) -> Result<u64, End> {
        let failed = |e: std::io::Error| End::Failed(format!("the engine could not be started: {e}"));
        let arguments = ["-u".to_owned(), formula.to_string()];
        let mut child = process::start(&self.program, &arguments, Path::new(".")).map_err(failed)?;
        let messages = child.stderr.take().map(process::collect);
        let deadline = Instant::now() + time;
        let mut pause = 1;
        while let Ok(None) = child.try_wait() {
            if cancel.is_cancelled() || Instant::now() >= deadline {
                process::end(&mut child);
                return Err(if cancel.is_cancelled() { End::Cancelled } else { End::TimeLimit });
            }
            std::thread::sleep(Duration::from_millis(pause));
            pause = (pause * 2).min(50);
        }
        let messages = messages.and_then(|m| m.join().ok()).unwrap_or_default();
        match read_messages(&messages) {
            Messages { error: Some(error), .. } => Err(End::Refused(error)),
            Messages { total: Some(total), .. } => Ok(total),
            _ => Err(End::Failed(process::last_words(&messages))),
        }
    }
}

impl Engine for Surge {
    fn name(&self) -> &'static str {
        "Surge"
    }

    fn abilities(&self) -> Abilities {
        // Surge has filters named after Bredt's rule, but they also refuse small fused rings, such as
        // cyclopropabenzene, that the problem does not exclude.
        Abilities { assigns_atoms: false, uses: vec![Part::ForbiddenRings] }
    }

    fn unavailable(&self) -> Option<String> {
        (!self.program.is_file()).then(|| MISSING.into())
    }

    /// The command line, one argument per line.
    fn input(&self, problem: &Problem, _: &Assignment, _: u32) -> Result<Input, Unable> {
        let mut input = Input::default();
        let mut say = |text: &str, from: &str| input.lines.push(Line { text: text.to_owned(), from: from.to_owned() });
        say("-A", "");
        // Without sp atoms there are no triple bonds. Two double bonds at one atom have to be sorted out afterwards.
        if problem.atoms.iter().all(|a| !a.hybrid.contains(&1)) {
            say("-T", "");
        }
        for size in &problem.forbidden_rings {
            match CYCLES.iter().find(|(s, _)| s == size) {
                Some((_, option)) => say(option, &format!("ring:{size}")),
                None => input.weakened.push(format!("ring:{size}")),
            }
        }
        let formula = formula_of(problem)?;
        input.lines.push(Line { text: formula, from: String::new() });
        Ok(input)
    }

    fn run(&self, task: &Task<'_>, take: &mut dyn FnMut(Structure)) -> End {
        let arguments: Vec<&str> = task.input.lines.iter().map(|l| l.text.as_str()).collect();
        let mut child = match process::start(&self.program, &arguments, task.folder) {
            Ok(child) => child,
            Err(e) => return End::Failed(format!("the engine could not be started: {e}")),
        };
        let messages = child.stderr.take().map(process::collect);
        let Some(list) = child.stdout.take() else { return End::Failed("no output".into()) };
        let batches = read_in_background(list);
        let mut found = 0u32;
        let stopped = loop {
            if task.cancel.is_cancelled() {
                break Some(End::Cancelled);
            }
            if Instant::now() >= task.deadline {
                break Some(End::TimeLimit);
            }
            match batches.recv_timeout(Duration::from_millis(50)) {
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break None,
                Ok(Err(message)) => break Some(End::Failed(message)),
                Ok(Ok(batch)) => {
                    let room = (task.max_solutions - found) as usize;
                    let full = batch.len() > room;
                    batch.into_iter().take(room).for_each(|s| {
                        found += 1;
                        take(s);
                    });
                    task.found.store(found, Ordering::Relaxed);
                    if full {
                        break Some(End::SolutionLimit);
                    }
                }
            }
        };
        drop(batches);
        if let Some(end) = stopped {
            process::end(&mut child);
            return end;
        }
        let status = child.wait().map(|s| s.to_string()).unwrap_or_default();
        let messages = messages.and_then(|m| m.join().ok()).unwrap_or_default();
        match read_messages(&messages) {
            Messages { error: Some(error), .. } => End::Refused(error),
            Messages { total: Some(total), .. } if total == u64::from(found) => End::Complete,
            Messages { total: Some(total), .. } => End::Failed(format!("{total} structures announced, {found} read")),
            _ => End::Failed(format!("{status} {}", process::last_words(&messages))),
        }
    }
}

/// The molecular formula in Surge's symbols, `C2Nx1O4H4`.
fn formula_of(problem: &Problem) -> Result<String, Unable> {
    if problem.atoms.iter().any(|a| a.charge != 0) {
        return Err(Unable::Charged);
    }
    let decided = || {
        problem
            .atoms
            .iter()
            .map(|a| if let [h] = a.hydrogens[..] { Some(u32::from(h)) } else { None })
            .sum::<Option<u32>>()
    };
    let hydrogens = problem
        .hydrogens
        .or_else(decided)
        .ok_or_else(|| Unable::from("Surge needs the molecular formula".to_owned()))?;
    let mut counts: BTreeMap<&str, u32> = BTreeMap::new();
    for atom in &problem.atoms {
        let usual = valence(&atom.element).and_then(|v| u8::try_from(v).ok());
        let symbol = match atom.valence {
            Some(v) if Some(v) != usual => SPECIAL.iter().find(|(e, s, _)| *e == atom.element && *s == v).map(|s| s.2),
            _ => usual.map(|_| atom.element.as_str()),
        };
        let symbol = symbol.ok_or_else(|| format!("Surge does not know {} with this valence", atom.element))?;
        *counts.entry(symbol).or_default() += 1;
    }
    if hydrogens > 0 {
        counts.insert("H", hydrogens);
    }
    Ok(counts.iter().map(|(symbol, n)| format!("{symbol}{n}")).collect())
}

fn read_in_background(list: ChildStdout) -> Receiver<Result<Vec<Structure>, String>> {
    let (send, receive) = sync_channel(16);
    std::thread::spawn(move || {
        let mut batch = Vec::with_capacity(BATCH);
        for line in BufReader::new(list).lines() {
            match line.map_err(|e| e.to_string()).and_then(|line| read_structure(&line)) {
                Ok(structure) => batch.push(structure),
                Err(message) => {
                    let _ = send.send(Err(message));
                    return;
                }
            }
            if batch.len() == BATCH && send.send(Ok(std::mem::take(&mut batch))).is_err() {
                return;
            }
        }
        if !batch.is_empty() {
            let _ = send.send(Ok(batch));
        }
    });
    receive
}

/// Reads a line of the "alphabetic format": `10 9 C8NOH11 0=9 0-8 1-4 2#5`, atoms, bonds, formula, then the bonds with
/// atoms numbered from 0 in the order of the formula. It is the only format that keeps the valences.
fn read_structure(line: &str) -> Result<Structure, String> {
    let bad = || format!("unexpected line “{}”", line.chars().take(80).collect::<String>());
    let mut fields = line.split_whitespace();
    let mut number = || fields.next().and_then(|t| t.parse::<usize>().ok()).ok_or_else(bad);
    let (atoms, bonds) = (number()?, number()?);
    let mut kinds: Vec<(&str, u8)> = Vec::with_capacity(atoms);
    let mut hydrogens = 0usize;
    let mut rest = fields.next().ok_or_else(bad)?;
    while !rest.is_empty() {
        let name = rest.len() - rest[1..].trim_start_matches(|c: char| c.is_ascii_lowercase()).len();
        let (symbol, after) = rest.split_at(name);
        let digits = after.len() - after.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let (count, after) = after.split_at(digits);
        let count: usize = if count.is_empty() { 1 } else { count.parse().map_err(|_| bad())? };
        rest = after;
        if symbol == "H" {
            hydrogens += count;
            continue;
        }
        let kind = match SPECIAL.iter().find(|(_, _, s)| *s == symbol) {
            Some((element, valence, _)) => (*element, *valence),
            None => (symbol, valence(symbol).and_then(|v| u8::try_from(v).ok()).ok_or_else(bad)?),
        };
        if kinds.len() + count > atoms {
            return Err(bad());
        }
        kinds.extend(std::iter::repeat_n(kind, count));
    }
    let mut used = vec![0u8; kinds.len()];
    let mut list = Vec::with_capacity(bonds);
    for field in fields {
        let (at, sign) = field.char_indices().find(|(_, c)| !c.is_ascii_digit()).ok_or_else(bad)?;
        let order = match sign {
            '-' => 1,
            '=' => 2,
            '#' => 3,
            _ => return Err(bad()),
        };
        let ends = (field[..at].parse::<usize>(), field[at + 1..].parse::<usize>());
        let (Ok(a), Ok(b)) = ends else { return Err(bad()) };
        for end in [a, b] {
            *used.get_mut(end).ok_or_else(bad)? += order;
        }
        list.push((a, b, order));
    }
    if kinds.len() != atoms || list.len() != bonds {
        return Err(bad());
    }
    // Hydrogens are not in the list; they fill the valences and must add up to the formula.
    let nodes: Option<Vec<Node>> = kinds
        .iter()
        .zip(&used)
        .map(|((element, valence), used)| {
            let hydrogens = valence.checked_sub(*used)?;
            Some(Node { element: (*element).to_owned(), hydrogens, charge: 0 })
        })
        .collect();
    let nodes = nodes.ok_or_else(bad)?;
    if nodes.iter().map(|n| usize::from(n.hydrogens)).sum::<usize>() != hydrogens {
        return Err(bad());
    }
    Ok(Structure::new(nodes, list, false))
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Messages {
    error: Option<String>,
    total: Option<u64>,
}

/// `>E ...` for errors, `>Z wrote 66 -> 66 -> 217 in 0.00 sec` at the end.
fn read_messages(text: &str) -> Messages {
    let mut messages = Messages::default();
    for line in text.lines().map(str::trim) {
        if let Some(error) = line.strip_prefix(">E") {
            messages.error.get_or_insert_with(|| error.trim().to_owned());
        } else if let Some(numbers) = line.strip_prefix(">Z").and_then(|l| l.split(" in ").next()) {
            messages.total = numbers.split_whitespace().next_back().and_then(|t| t.parse().ok());
        }
    }
    messages
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_example_of_the_manual() {
        // Agrocybyne B, CCCC=CC#CC(=O)N, from the manual.
        let s = read_structure("10 9 C8NOH11 0=9 0-8 0-5 1-4 1-6 2#5 2-7 3-6 3=7").unwrap();
        assert_eq!((s.nodes.len(), s.bonds.len(), s.assigned), (10, 9, false));
        assert_eq!(s.nodes.iter().map(|n| u32::from(n.hydrogens)).sum::<u32>(), 11);
        assert_eq!((s.nodes[8].element.as_str(), s.nodes[8].hydrogens), ("N", 2));
        assert_eq!((s.nodes[4].element.as_str(), s.nodes[4].hydrogens), ("C", 3));
    }

    #[test]
    fn keeps_special_valences() {
        // Dimethyl sulfone.
        let s = read_structure("5 4 C2SyO2H6 0-2 1-2 2=3 2=4").unwrap();
        assert_eq!(s.nodes[2], Node { element: "S".into(), hydrogens: 0, charge: 0 });
    }

    #[test]
    fn broken_lines_are_errors() {
        assert!(read_structure("3 2 C2OH4 0=2 0-1").is_ok());
        for bad in ["", "x", "3 2", "3 2 C2OH4 0=2", "3 2 C2OH4 0=2 0~1", "3 2 C2OH4 0=2 0-7", "2 1 C3H8 0-1"] {
            assert!(read_structure(bad).is_err(), "{bad}");
        }
        // More bonds than the valence allows, hydrogens that do not add up.
        assert!(read_structure("2 1 O2 0#1").is_err());
        assert!(read_structure("2 1 C2H4 0#1").is_err());
    }

    #[test]
    fn messages_are_told_apart() {
        let done = "C6H6  H=6 C=6  nv=6 edges=5-9 DBE=4 maxd=4 maxc=4\n>Z wrote 66 -> 66 -> 217 in 0.00 sec\n";
        assert_eq!(read_messages(done), Messages { error: None, total: Some(217) });
        assert_eq!(read_messages(">E surge : unknown element name\n").error.unwrap(), "surge : unknown element name");
        assert_eq!(read_messages(""), Messages::default());
    }
}

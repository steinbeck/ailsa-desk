//! Known structures, their ideal correlations, and what the search makes of them.
//!
//! `tests/engines/known/known.txt` was written by a Python script with RDKit (`make_known.py`, there is also the source of the
//! structures). Each structure comes once with all correlations over two and three bonds and once in a variation: with
//! correlations of exchangeable protons, a coupling over four bonds, a tolerance, protons that may sit on either of two
//! atoms, open hydrogen counts, rules and fragments, or missing correlations.
//!
//! The structure must be a solution of its own problem, and no complete search may miss it. With `AILSA_DESK_KNOWN_OUT` the
//! solutions are written to a file, and `check_known.py` tests each one against each condition, again with RDKit only.
//!
//! Needs LSD, see `example.rs`.
#![allow(clippy::unwrap_used, clippy::panic, clippy::print_stdout)]

mod common;

use case_engine::graph::{Node, Structure};
use case_engine::insight::{Lab, Verdict, hypothesis};
use case_engine::lsd::Lsd;
use case_engine::problem::{
    AtomSet, AtomSpec, Count, FragmentAtom, FragmentSpec, LinkKind, LinkSpec, Problem, RuleSpec,
};
use case_engine::search::{Cancel, Limits, Outcome, search_with};
use common::{atom, drawn, program};
use std::fmt::Write as _;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

struct Known {
    name: String,
    problem: Problem,
    truth: Structure,
}

fn numbers<T: std::str::FromStr>(text: &str) -> Vec<T> {
    text.split(',').map(|n| n.parse().ok().unwrap()).collect()
}

fn read(text: &str) -> Vec<Known> {
    let mut list: Vec<Known> = Vec::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split(' ').collect();
        let maybe = |k: usize| (fields[k] != "-").then(|| fields[k].parse::<u8>().unwrap());
        if fields[0] == "case" {
            let problem = Problem { long_range_reach: 4, ..Problem::default() };
            let name = format!("{} ({})", fields[1], fields[2]);
            list.push(Known { name, problem, truth: Structure::new(vec![], [], true) });
            continue;
        }
        let Some(Known { problem: p, truth, .. }) = list.last_mut() else { continue };
        let id = format!("{}-{}", fields[0], p.links.len() + p.rules.len() + p.fragments.len());
        match fields[0] {
            "atom" => p.atoms.push(AtomSpec {
                element: fields[1].into(),
                label: format!("{}{}", fields[1], p.atoms.len() + 1),
                valence: maybe(2),
                charge: fields[3].parse().unwrap(),
                hybrid: numbers(fields[4]),
                hydrogens: numbers(fields[5]),
                shift: maybe(6).map(f64::from),
                or_valences: Vec::new(),
                class: maybe(7).map(u32::from),
            }),
            "hydrogens" => p.hydrogens = Some(fields[1].parse().unwrap()),
            "hmbc" | "cosy" => p.links.push(LinkSpec {
                id,
                kind: if fields[0] == "hmbc" { LinkKind::Hmbc } else { LinkKind::Cosy },
                a: numbers(fields[1]),
                b: numbers(fields[2]),
                used: true,
                reach: (fields.len() > 3).then(|| (maybe(3).unwrap(), maybe(4).unwrap())),
            }),
            "tolerance" => (p.long_range, p.long_range_reach) = (maybe(1).unwrap(), maybe(2).unwrap()),
            "ring" => p.forbidden_rings.push(maybe(1).unwrap()),
            "rule" => p.rules.push(RuleSpec {
                id,
                count: match fields[1] {
                    "exactly" => Count::Exactly,
                    "atleast" => Count::AtLeast,
                    _ => Count::AtMost,
                },
                n: maybe(2).unwrap(),
                atoms: numbers(fields[3]),
                of: match fields[4] {
                    "element" => AtomSet::Element(fields[5].into()),
                    "hybrid" => AtomSet::Hybrid(maybe(5).unwrap()),
                    _ => AtomSet::CarbonWithHydrogens(maybe(5).unwrap()),
                },
            }),
            "fragment" => {
                let (bonds, atoms): (Vec<&str>, Vec<&str>) = fields[2..].iter().partition(|f| f.contains("0-1"));
                let any = |text: &str| if text == "-" { vec![] } else { numbers(text) };
                let atoms = atoms.iter().map(|a| {
                    let [element, hybrid, hydrogens] = a.split(':').collect::<Vec<_>>()[..] else { panic!("{line}") };
                    FragmentAtom {
                        element: Some(element.into()),
                        hybrid: any(hybrid),
                        hydrogens: any(hydrogens),
                        is: None,
                    }
                });
                p.fragments.push(FragmentSpec {
                    id,
                    name: String::new(),
                    required: fields[1] == "required",
                    atoms: atoms.collect(),
                    bonds: vec![(0, 1, bonds[0].split(':').nth(1).unwrap().parse().unwrap())],
                });
            }
            "truth" => {
                let hydrogens: Vec<u8> = numbers(fields[1]);
                let nodes = p.atoms.iter().zip(hydrogens);
                let nodes =
                    nodes.map(|(a, hydrogens)| Node { element: a.element.clone(), hydrogens, charge: a.charge });
                let bonds = fields[2..].iter().map(|b| {
                    let (pair, order) = b.split_once(':').unwrap();
                    let (x, y) = pair.split_once('-').unwrap();
                    (x.parse().unwrap(), y.parse().unwrap(), order.parse().unwrap())
                });
                *truth = Structure::new(nodes.collect(), bonds, true);
            }
            other => panic!("unknown line {other}"),
        }
    }
    list
}

/// What LSD or the model does not know is refused by name, not calculated wrongly.
#[test]
fn unknown_atoms_are_refused_by_name() {
    let engine = Lsd::new("no program needed".as_ref());
    let folder = tempfile::tempdir().unwrap();
    let ask = |atoms: Vec<AtomSpec>, hydrogens| {
        let p = Problem { atoms, hydrogens: Some(hydrogens), ..Problem::default() };
        let limits = Limits { time: Duration::from_secs(1), solutions: 10, combinations: 10, parallel: 1 };
        let found = search_with(&engine, &p, folder.path(), limits, &Cancel::default(), &|_| {});
        // The missing program is only noticed after the atoms were accepted.
        (found.outcome, found.message.unwrap())
    };
    let methyl = || atom("C", "C1", None, &[3], &[3]);
    let with = |element: &str, valence: Option<u8>| AtomSpec { valence, ..atom(element, "X1", None, &[0], &[3]) };
    assert_eq!(ask(vec![methyl(), with("Cl", None)], 3).0, Outcome::NotRun);
    for (element, valence) in [("Se", None), ("I", Some(3)), ("Cl", Some(7)), ("N", Some(4)), ("Xx", None)] {
        let atoms = vec![with(element, valence), methyl(), methyl(), methyl()];
        let (outcome, message) = ask(atoms, 9);
        assert_eq!(outcome, Outcome::Refused, "{element} {valence:?}");
        assert!(message.contains(element) && valence.is_none_or(|v| message.contains(&v.to_string())), "{message}");
    }
    let mut chain = vec![atom("C", "C", None, &[2], &[3]); 100];
    chain[0].hydrogens = vec![3];
    chain[99].hydrogens = vec![3];
    let (outcome, message) = ask(chain, 202);
    assert!(outcome == Outcome::Refused && message.contains("99"), "{message}");
}

#[test]
fn known_structures_are_among_their_own_solutions() {
    let Some(lsd) = program("AILSA_DESK_LSD") else { return };
    let engine = Lsd::new(&lsd);
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/engines/known/known.txt");
    let cases = read(&std::fs::read_to_string(path).unwrap());
    assert!(cases.len() >= 300);
    let folder = tempfile::tempdir().unwrap();
    let cancel = Cancel::default();
    let limits = Limits { time: Duration::from_secs(8), solutions: 5_000, combinations: 24, parallel: 1 };
    let next = AtomicUsize::new(0);
    let (wrong, open, out) = (Mutex::new(Vec::new()), Mutex::new(Vec::new()), Mutex::new(String::new()));
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get().min(16));
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(case) = cases.get(i) else { return };
                    let own = folder.path().join(i.to_string());
                    std::fs::create_dir_all(own.join("ask")).unwrap();
                    let ask = own.join("ask");
                    let say = |what: String| wrong.lock().unwrap().push(format!("{i} {}: {what}", case.name));
                    // With all bonds given: is anything in the input at odds with the structure?
                    let lab = Lab { engine: &engine, folder: &ask, limits, cancel: &cancel };
                    let asked = hypothesis(&lab, &case.problem, &drawn(&case.truth, i)).unwrap();
                    if (asked.verdict, asked.confirmed) != (Verdict::Fits, Some(true)) {
                        say(format!("{:?} {:?} {:?}", asked.verdict, asked.confirmed, asked.objections.first()));
                    }
                    // Without them: is it among the solutions?
                    let found = search_with(&engine, &case.problem, &own, limits, &cancel, &|_| {});
                    let there = found.candidates.iter().any(|c| c.identity == case.truth.identity());
                    match found.outcome {
                        Outcome::Solutions if there => {}
                        Outcome::SolutionLimit | Outcome::TimeLimit | Outcome::CombinationLimit => {
                            open.lock().unwrap().push(format!("{i} {}: {:?}", case.name, found.outcome));
                        }
                        other => say(format!("{other:?} {:?}, found: {there}", found.message)),
                    }
                    let mut text = format!("ended {i} {:?}\n", found.outcome);
                    for (k, c) in found.candidates.iter().enumerate() {
                        for s in c.assignments.iter().take(20) {
                            let hydrogens: Vec<String> = s.nodes.iter().map(|n| n.hydrogens.to_string()).collect();
                            let bonds: Vec<String> = s.bonds.iter().map(|(a, b, o)| format!("{a}-{b}:{o}")).collect();
                            writeln!(text, "{i} {k} {} {}", hydrogens.join(","), bonds.join(" ")).unwrap();
                        }
                    }
                    out.lock().unwrap().push_str(&text);
                }
            });
        }
    });
    if let Some(path) = std::env::var_os("AILSA_DESK_KNOWN_OUT") {
        std::fs::write(path, out.into_inner().unwrap()).unwrap();
    }
    let (wrong, open) = (wrong.into_inner().unwrap(), open.into_inner().unwrap());
    println!("{} problems, {} not searched to the end:\n{}", cases.len(), open.len(), open.join("\n"));
    assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
}

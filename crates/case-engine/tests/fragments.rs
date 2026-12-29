//! Which structure contains which fragment, compared with RDKit.
//!
//! `tests/engines/known/fragments.txt` was written by `make_fragments.py`. Structures with alternating double bonds stand there in
//! every way to draw them, and the answer has to be the same for each.
#![allow(clippy::unwrap_used, clippy::panic)]

use case_engine::graph::{Node, Structure};
use case_engine::problem::{FragmentAtom, FragmentSpec};

fn bonds(words: &[&str]) -> Vec<(usize, usize, u8)> {
    let bond = |word: &&str| {
        let (pair, order) = word.split_once(':').unwrap();
        let (a, b) = pair.split_once('-').unwrap();
        (a.parse().unwrap(), b.parse().unwrap(), order.parse().unwrap())
    };
    words.iter().map(bond).collect()
}

#[test]
fn a_fragment_is_there_if_one_drawing_contains_it_as_a_whole() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/engines/known/fragments.txt");
    let text = std::fs::read_to_string(path).unwrap();
    let mut fragments: Vec<(String, FragmentSpec)> = Vec::new();
    let mut structure: Option<(String, Structure)> = None;
    let (mut wrong, mut asked) = (Vec::new(), 0);
    for line in text.lines() {
        let words: Vec<&str> = line.split(' ').collect();
        match words[0] {
            "fragment" => {
                let end = words.iter().position(|w| *w == "#").unwrap();
                let atoms = words[1].split(',').map(|element| FragmentAtom {
                    element: Some(element.into()),
                    hybrid: vec![],
                    hydrogens: vec![],
                    is: None,
                });
                let name = words[end + 1].to_owned();
                let fragment = FragmentSpec {
                    id: name.clone(),
                    name: String::new(),
                    required: true,
                    atoms: atoms.collect(),
                    bonds: bonds(&words[2..end]),
                };
                fragments.push((name, fragment));
            }
            "structure" => {
                let nodes = words[2].split(',').map(|text| {
                    let (element, hydrogens) = text.split_at(text.len() - 1);
                    Node { element: element.into(), hydrogens: hydrogens.parse().unwrap(), charge: 0 }
                });
                structure = Some((words[1].into(), Structure::new(nodes.collect(), bonds(&words[3..]), false)));
            }
            "contains" => {
                let (name, s) = structure.as_ref().unwrap();
                for ((fragment, spec), answer) in fragments.iter().zip(words[1].chars()) {
                    asked += 1;
                    if s.contains(spec) != (answer == '1') {
                        wrong.push(format!("{name} and {fragment}: RDKit says {answer}"));
                    }
                }
            }
            _ => assert!(line.starts_with('#'), "{line}"),
        }
    }
    assert!(asked > 5000, "{asked}");
    wrong.dedup();
    assert!(wrong.is_empty(), "{} of {asked}:\n{}", wrong.len(), wrong.join("\n"));
}

/// Nitro groups, N-oxides, sulfoxides and their like: typed with charges or without, in structures with charges or without.
#[test]
fn charges_are_a_matter_of_writing() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/engines/known/charged.txt");
    let text = std::fs::read_to_string(path).unwrap();
    let mut fragments: Vec<(String, FragmentSpec)> = Vec::new();
    let mut structure: Option<(String, Structure)> = None;
    let (mut wrong, mut asked, mut there) = (Vec::new(), 0, 0);
    for line in text.lines() {
        let words: Vec<&str> = line.split(' ').collect();
        match words[0] {
            "fragment" => {
                let read = case_engine::pattern::read(words[1]).unwrap();
                let (id, name) = (words[1].to_owned(), String::new());
                let spec = FragmentSpec { id, name, required: true, atoms: read.atoms, bonds: read.bonds };
                fragments.push((words[1].into(), spec));
            }
            "structure" => {
                let nodes = words[2].split(',').zip(words[3].split(',')).map(|(text, charge)| {
                    let (element, hydrogens) = text.split_at(text.len() - 1);
                    let (hydrogens, charge) = (hydrogens.parse().unwrap(), charge.parse().unwrap());
                    Node { element: element.into(), hydrogens, charge }
                });
                let name = format!("{} {}", words[1], words[3]);
                structure = Some((name, Structure::new(nodes.collect(), bonds(&words[4..]), false)));
            }
            "contains" => {
                let (name, s) = structure.as_ref().unwrap();
                assert_eq!(fragments.len(), words[1].len());
                for ((fragment, spec), answer) in fragments.iter().zip(words[1].chars()) {
                    asked += 1;
                    there += usize::from(answer == '1');
                    if s.contains(spec) != (answer == '1') {
                        wrong.push(format!("{name} and {fragment}: RDKit says {answer}"));
                    }
                }
            }
            _ => assert!(line.starts_with('#'), "{line}"),
        }
    }
    assert!(asked > 3000 && there > 700, "{there} of {asked}");
    assert!(wrong.is_empty(), "{} of {asked}:\n{}", wrong.len(), wrong.join("\n"));
}

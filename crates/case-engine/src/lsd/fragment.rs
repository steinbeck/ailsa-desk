//! Reading substructure files of LSD, such as the rings and skeletons that come with it.

use crate::pattern::Pattern;
use crate::problem::FragmentAtom;

/// Atoms and bonds of a file with `SSTR` and `LINK` commands. `None` if it holds anything else or makes no sense.
pub fn read_fragment(text: &str) -> Option<Pattern> {
    let mut atoms: Vec<FragmentAtom> = Vec::new();
    let mut bonds = Vec::new();
    for line in text.lines() {
        let line = line.split(';').next().unwrap_or("").replace(['(', ')'], " ( ");
        let mut words = line.split_whitespace();
        let Some(command) = words.next() else { continue };
        let number = |word: Option<&str>| word?.strip_prefix('S')?.parse::<usize>().ok()?.checked_sub(1);
        match command {
            "SSTR" => {
                if number(words.next())? != atoms.len() {
                    return None;
                }
                let element = words.next()?.to_owned();
                if element != "A" && !crate::formula::is_known_element(&element) {
                    return None;
                }
                let hybrid = set(&mut words)?;
                let hydrogens = set(&mut words)?;
                // Every possible value is the same as none stated.
                let open = |list: Vec<u8>, all: &[u8]| if all.iter().all(|n| list.contains(n)) { vec![] } else { list };
                atoms.push(FragmentAtom {
                    element: (element != "A").then_some(element),
                    hybrid: open(hybrid, &[1, 2, 3]),
                    hydrogens: open(hydrogens, &[0, 1, 2, 3]),
                    is: None,
                });
            }
            "LINK" => {
                let (a, b) = (number(words.next())?, number(words.next())?);
                bonds.push((a.min(b), a.max(b), 0));
            }
            "EXIT" => break,
            _ => return None,
        }
    }
    let known = |i: usize| i < atoms.len();
    (!atoms.is_empty() && bonds.iter().all(|(a, b, _)| a != b && known(*b))).then_some(Pattern {
        atoms,
        bonds,
        rewritten: false,
        ignored: vec![],
    })
}

/// `2` or `( 2 3 (`.
fn set<'a>(words: &mut impl Iterator<Item = &'a str>) -> Option<Vec<u8>> {
    let first = words.next()?;
    if first != "(" {
        return Some(vec![first.parse().ok()?]);
    }
    words.take_while(|w| *w != "(").map(|w| w.parse().ok()).collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_ring_and_a_chain() {
        let text = "; three\nSSTR S1 A (2 3) (0 1 2)\nSSTR S2 C 3 (0 1 2 3)\r\nSSTR S3 O (1 2 3) 0\n\nLINK S1 S2\nLINK S3 S2\n";
        let Pattern { atoms, bonds, .. } = read_fragment(text).unwrap();
        assert_eq!(atoms[0].element, None);
        assert_eq!((&atoms[0].hybrid[..], &atoms[0].hydrogens[..]), (&[2, 3][..], &[0, 1, 2][..]));
        assert_eq!((&atoms[1].hybrid[..], atoms[1].hydrogens.is_empty()), (&[3][..], true));
        assert_eq!((atoms[2].hybrid.is_empty(), &atoms[2].hydrogens[..]), (true, &[0][..]));
        assert_eq!(bonds, [(0, 1, 0), (1, 2, 0)]);
    }

    #[test]
    fn other_files_are_refused() {
        for text in ["", "MULT 1 C 3 3\n", "SSTR S1 C 3 3\nLINK S1 S2\n", "SSTR S2 C 3 3\n", "SSTR S1 Q 3 3\n"] {
            assert!(read_fragment(text).is_none(), "{text}");
        }
    }
}

//! Splitting a problem into several that LSD can be told exactly.
//!
//! LSD has no words for "a proton on 9 or 10", for a tolerance that covers COSY correlations, and none for a tolerance that
//! leaves a link with a reach of its own alone. It gets a weaker statement then. Each of the weaker statements stands for a
//! choice, and with the choice made LSD has the words:
//!
//! - the proton is on this atom, or on that one;
//! - these COSY links are the long ones, the others are not; the rest of the tolerance is left for HMBC;
//! - beside a tolerance, a link with a longer reach is within the usual one, or beyond it.

use super::input::{MOST_IN_SET, beyond};
use crate::problem::{Assignment, LinkKind, LinkSpec, Problem};

/// More runs than this are not worth it.
const MOST_PARTS: usize = 64;

/// The parts, or `None` if the problem needs no splitting, cannot be split, or falls into too many parts. A solution may
/// belong to several of them.
pub(super) fn split(problem: &Problem, assignment: &Assignment) -> Option<Vec<Problem>> {
    let mut parts = vec![problem.clone()];
    for (i, link) in problem.links.iter().enumerate().filter(|(_, l)| l.used && l.kind != LinkKind::OneBond) {
        let choices = choices(problem, assignment, link);
        if choices.len() * parts.len() > MOST_PARTS {
            return None;
        }
        if choices.len() > 1 {
            parts = parts.iter().flat_map(|p| choices.iter().map(move |choice| with(p, i, choice.clone()))).collect();
        }
    }
    if problem.long_range > 0 {
        let reach = problem.long_range_reach;
        let cosy = |l: &LinkSpec| l.used && l.kind == LinkKind::Cosy && l.reach.is_none();
        let loose: Vec<usize> = (0..problem.links.len()).filter(|i| cosy(&problem.links[*i])).collect();
        let (_, usual) = LinkKind::Cosy.usual_reach();
        if reach > usual && !loose.is_empty() {
            let mut next = Vec::new();
            for long in subsets(&loose, usize::from(problem.long_range)) {
                for part in &parts {
                    let mut p = part.clone();
                    // A link counts once, even if equivalent protons make several lines of it.
                    p.long_range -= u8::try_from(long.len()).unwrap_or(p.long_range);
                    for i in &loose {
                        let range = if long.contains(i) { (usual + 1, reach) } else { LinkKind::Cosy.usual_reach() };
                        p.links[*i].reach = Some(range);
                    }
                    next.push(p);
                    if next.len() > MOST_PARTS {
                        return None;
                    }
                }
            }
            parts = next;
        }
    }
    (parts.len() > 1).then_some(parts)
}

fn with(problem: &Problem, i: usize, link: LinkSpec) -> Problem {
    let mut p = problem.clone();
    p.links[i] = link;
    p
}

/// The ways to read one link; just one if LSD can be told as it is.
fn choices(problem: &Problem, assignment: &Assignment, link: &LinkSpec) -> Vec<LinkSpec> {
    let carries = |i: &usize| assignment.hydrogens.get(*i).is_some_and(|h| *h > 0);
    let class = |side: &[usize]| {
        let class = side.first().and_then(|i| problem.atoms.get(*i)).and_then(|a| a.class);
        class.is_some() && problem.atoms.iter().enumerate().all(|(i, a)| (a.class == class) == side.contains(&i))
    };
    let b: Vec<usize> = link.b.iter().copied().filter(carries).collect();
    let a: Vec<usize> = link.a.iter().copied().filter(|i| link.kind != LinkKind::Cosy || carries(i)).collect();
    let one_side = b.len() <= 1 || (link.kind == LinkKind::Cosy && a.len() == 1);
    let equivalent = class(&link.b) && (link.a.len() == 1 || class(&link.a));
    let mut list = vec![link.clone()];
    if !one_side && !equivalent {
        list = b.iter().map(|b| LinkSpec { b: vec![*b], ..link.clone() }).collect();
    }
    // Sets hold four atoms.
    let quarters = |l: &LinkSpec| -> Vec<LinkSpec> {
        let long = |side: &[usize]| side.len() > MOST_IN_SET;
        match (long(&l.a), long(&l.b)) {
            (true, false) if l.b.len() == 1 => {
                l.a.chunks(MOST_IN_SET).map(|a| LinkSpec { a: a.to_vec(), ..l.clone() }).collect()
            }
            (false, true) if l.a.len() == 1 && l.kind == LinkKind::Cosy => {
                l.b.chunks(MOST_IN_SET).map(|b| LinkSpec { b: b.to_vec(), ..l.clone() }).collect()
            }
            _ => vec![l.clone()],
        }
    };
    list = list.iter().flat_map(quarters).collect();
    if let (Some(to), Some((from, _))) = (beyond(link), link.reach)
        && problem.long_range > 0
    {
        // A COSY link up to four bonds is no exception to LSD, one beyond that is.
        let usual = if link.kind == LinkKind::Cosy { 4 } else { link.kind.usual_reach().1 };
        let ranges = [(from, usual), (from.max(usual + 1), to)];
        let within = |l: &LinkSpec| ranges.map(|r| LinkSpec { reach: Some(r), ..l.clone() });
        list = list.iter().flat_map(within).filter(|l| l.reach.is_some_and(|(a, b)| a <= b)).collect();
    }
    list
}

/// All sets of up to `most` of the items, the smallest first.
fn subsets(items: &[usize], most: usize) -> Vec<Vec<usize>> {
    let mut all: Vec<Vec<usize>> = vec![Vec::new()];
    let mut from = 0;
    for _ in 0..most {
        let to = all.len();
        for k in from..to {
            let after = all[k].last().and_then(|last| items.iter().position(|i| i == last)).map_or(0, |p| p + 1);
            for item in &items[after..] {
                all.push([&all[k][..], &[*item]].concat());
            }
            if all.len() > MOST_PARTS {
                return all;
            }
        }
        from = to;
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subsets_are_complete() {
        assert_eq!(subsets(&[3, 5, 8], 0), [Vec::<usize>::new()]);
        assert_eq!(subsets(&[3, 5, 8], 2), [vec![], vec![3], vec![5], vec![8], vec![3, 5], vec![3, 8], vec![5, 8]]);
        assert_eq!(subsets(&[1, 2, 3, 4], 4).len(), 16);
    }
}

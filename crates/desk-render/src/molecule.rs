//! Structures from coordinates, with a number at each atom: the shift, and how far the prediction is off.

use crate::font;
use crate::palette::Palette;
use crate::svg::{Anchor, Pen, Svg, Type, number};
use crate::{Drawing, Remark};
use std::fmt::Write;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Atom {
    pub element: String,
    pub hydrogens: u8,
    pub charge: i8,
    /// Coordinates with y pointing upwards, in any unit.
    pub x: f64,
    pub y: f64,
    /// Written beside the atom, such as its shift.
    pub name: Option<String>,
    /// Written after the name, such as the deviation.
    pub deviation: Option<String>,
    /// The atom does not fit: a ring of dots, readable without colour.
    pub outside: bool,
    pub chosen: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bond {
    pub a: usize,
    pub b: usize,
    /// 1, 2 or 3.
    pub order: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Molecule {
    /// For readers who do not see the picture, such as the SMILES.
    pub title: String,
    pub atoms: Vec<Atom>,
    pub bonds: Vec<Bond>,
    pub palette: Palette,
    /// Length of a bond in the drawing; text is 12 high.
    pub bond: f64,
}

const TEXT: f64 = 12.5;
const NAME: f64 = 9.5;
const MARGIN: f64 = 8.0;

type Point = (f64, f64);
type Box4 = [f64; 4];

fn length(a: Point, b: Point) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// Element symbol with hydrogens and charge, in the order in which it is read towards the bond.
struct Symbol {
    text: String,
    anchor: Anchor,
    dx: f64,
}

fn symbol(atom: &Atom, degree: usize, leans_left: bool) -> Option<Symbol> {
    if atom.element == "C" && atom.charge == 0 && degree > 0 {
        return None;
    }
    let low = |n: u8| char::from_u32(0x2080 + u32::from(n.min(9))).unwrap_or(' ').to_string();
    let h = match atom.hydrogens {
        0 => String::new(),
        1 => "H".to_owned(),
        n => format!("H{}", low(n)),
    };
    let sign = if atom.charge < 0 { '⁻' } else { '⁺' };
    let charge = match atom.charge.unsigned_abs() {
        0 => String::new(),
        1 => sign.to_string(),
        2 => format!("²{sign}"),
        _ => format!("³{sign}"),
    };
    let half = font::width(&atom.element, TEXT) / 2.0;
    Some(match (h.is_empty(), leans_left) {
        (true, _) if charge.is_empty() => Symbol { text: atom.element.clone(), anchor: Anchor::Middle, dx: 0.0 },
        (false, true) => {
            let after = font::width(&charge, TEXT);
            Symbol { text: format!("{h}{}{charge}", atom.element), anchor: Anchor::End, dx: half + after }
        }
        _ => Symbol { text: format!("{}{h}{charge}", atom.element), anchor: Anchor::Start, dx: -half },
    })
}

impl Symbol {
    fn area(&self, at: Point) -> Box4 {
        let width = font::width(&self.text, TEXT);
        let left = at.0 + self.dx
            - match self.anchor {
                Anchor::Start => 0.0,
                Anchor::Middle => width / 2.0,
                Anchor::End => width,
            };
        [left, at.1 - TEXT * 0.42, left + width, at.1 + TEXT * 0.42]
    }
}

/// How much of a line lies inside a box, sampled.
fn inside(b: &Box4, (p, q): (Point, Point)) -> f64 {
    let hits = (0..=16).filter(|k| {
        let t = f64::from(*k) / 16.0;
        let (x, y) = (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t);
        x > b[0] && x < b[2] && y > b[1] && y < b[3]
    });
    hits.count() as f64
}

fn shared(a: &Box4, b: &Box4) -> f64 {
    let w = a[2].min(b[2]) - a[0].max(b[0]);
    let h = a[3].min(b[3]) - a[1].max(b[1]);
    if w > 0.0 && h > 0.0 { w * h } else { 0.0 }
}

/// Draws a structure. Bonds to atoms that do not exist are left out.
pub fn draw(m: &Molecule) -> Drawing {
    let p = &m.palette;
    let n = m.atoms.len();
    let bonds: Vec<Bond> = m.bonds.iter().copied().filter(|b| b.a < n && b.b < n && b.a != b.b).collect();
    let finite = |v: f64| if v.is_finite() { v } else { 0.0 };
    let raw: Vec<Point> = m.atoms.iter().map(|a| (finite(a.x), -finite(a.y))).collect();
    let mut lengths: Vec<f64> = bonds.iter().map(|b| length(raw[b.a], raw[b.b])).filter(|l| *l > 1e-6).collect();
    lengths.sort_by(f64::total_cmp);
    let unit = m.bond / lengths.get(lengths.len() / 2).copied().unwrap_or(1.0);
    let points: Vec<Point> = raw.iter().map(|q| (q.0 * unit, q.1 * unit)).collect();
    let mut near: Vec<Vec<usize>> = vec![Vec::new(); n];
    for b in &bonds {
        near[b.a].push(b.b);
        near[b.b].push(b.a);
    }
    let symbols: Vec<Option<Symbol>> = m
        .atoms
        .iter()
        .enumerate()
        .map(|(i, atom)| {
            let lean: f64 = near[i].iter().map(|j| points[*j].0 - points[i].0).sum();
            symbol(atom, near[i].len(), lean > m.bond * 0.35)
        })
        .collect();

    // Names: where they hide the least, the most crowded atoms first.
    let mut taken: Vec<Box4> = symbols.iter().zip(&points).filter_map(|(s, q)| Some(s.as_ref()?.area(*q))).collect();
    let mut lines: Vec<(Point, Point)> = Vec::new();
    for b in &bonds {
        let (p, q) = (points[b.a], points[b.b]);
        lines.push((p, q));
        // The second line of a double bond hides names as well.
        let whole = length(p, q).max(1e-6);
        let sides: &[f64] = match (b.order, ring_side(b, &points, &near)) {
            (2, 0.0) => &[1.9, -1.9],
            (2, side) if side > 0.0 => &[3.9],
            (2, _) => &[-3.9],
            _ => &[],
        };
        for side in sides {
            let (dx, dy) = (-(q.1 - p.1) / whole * side, (q.0 - p.0) / whole * side);
            lines.push(((p.0 + dx, p.1 + dy), (q.0 + dx, q.1 + dy)));
        }
    }
    let crowd = |i: usize| points.iter().filter(|q| length(**q, points[i]) < m.bond * 1.9).count();
    let mut order: Vec<usize> =
        (0..n).filter(|i| m.atoms[*i].name.is_some() || m.atoms[*i].deviation.is_some()).collect();
    order.sort_by_key(|i| std::cmp::Reverse(crowd(*i)));
    let mut names: Vec<(usize, Box4)> = Vec::new();
    for i in order {
        let atom = &m.atoms[i];
        let width = |t: &Option<String>| t.as_deref().map_or(0.0, |t| font::width(t, NAME));
        let gap = if atom.name.is_some() && atom.deviation.is_some() { 3.0 } else { 0.0 };
        let (w, h) = (width(&atom.name) + gap + width(&atom.deviation) + 1.0, NAME * 0.86);
        let mut best: Option<(f64, Box4)> = None;
        for ring in 0..4 {
            for k in 0..24 {
                let angle = f64::from(k) * std::f64::consts::PI / 12.0;
                let (dx, dy) = (angle.cos(), angle.sin());
                let free = if atom.outside || symbols[i].is_some() { 10.0 } else { 4.0 } + f64::from(ring) * 3.5;
                // The box touches a circle around the atom with the side that faces it.
                let (cx, cy) = (points[i].0 + dx * (free + w / 2.0), points[i].1 + dy * (free + h / 2.0));
                let b = [cx - w / 2.0, cy - h / 2.0, cx + w / 2.0, cy + h / 2.0];
                let wide = [b[0] - 1.0, b[1] - 1.0, b[2] + 1.0, b[3] + 1.0];
                let mut cost = f64::from(ring) * 1.5;
                cost += lines.iter().map(|l| inside(&wide, *l)).sum::<f64>() * 6.0;
                cost += taken.iter().map(|t| shared(&wide, t)).sum::<f64>() * 1.2;
                // Nearer to another atom than to its own is misleading.
                let own = length((cx, cy), points[i]);
                let rival = |j: usize, q: &Point| j != i && length((cx, cy), *q) < own;
                cost += points.iter().enumerate().filter(|(j, q)| rival(*j, q)).count() as f64 * 14.0;
                if best.as_ref().is_none_or(|(c, _)| cost < *c - 1e-9) {
                    best = Some((cost, b));
                }
            }
        }
        if let Some((_, b)) = best {
            taken.push(b);
            names.push((i, b));
        }
    }

    let mut frame: Box4 = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let around = points.iter().map(|q| [q.0 - 10.0, q.1 - 10.0, q.0 + 10.0, q.1 + 10.0]);
    for b in around.chain(taken.iter().copied()) {
        frame = [frame[0].min(b[0]), frame[1].min(b[1]), frame[2].max(b[2]), frame[3].max(b[3])];
    }
    if n == 0 {
        frame = [0.0; 4];
    }
    let (left, top) = (frame[0] - MARGIN, frame[1] - MARGIN);
    let (width, height) = (frame[2] - frame[0] + 2.0 * MARGIN, frame[3] - frame[1] + 2.0 * MARGIN);
    let at = |q: Point| (q.0 - left, q.1 - top);

    let mut svg = Svg::new(width, height, p.paper, &m.title);
    svg.open("atoms");
    for (atom, q) in m.atoms.iter().zip(&points) {
        let (x, y) = at(*q);
        let circle = |r: f64| {
            format!("M{} {}m-{r} 0a{r} {r} 0 1 0 {d} 0a{r} {r} 0 1 0 -{d} 0z", number(x, 2), number(y, 2), d = 2.0 * r)
        };
        if atom.outside {
            svg.shape(&circle(9.0), Some(p.beach), Some(Pen::new(p.sand, 1.2).dashed("2.4 1.8")));
        }
        if atom.chosen {
            svg.line(&circle(9.0), Pen::new(p.mark, 1.4));
        }
    }
    svg.close();
    svg.open("bonds");
    for b in &bonds {
        svg.line(&bond_path(b, &points, &near, &symbols, at), Pen::new(p.ink, 1.3));
    }
    svg.close();
    svg.open("symbols");
    for (symbol, q) in symbols.iter().zip(&points) {
        let Some(symbol) = symbol else { continue };
        let (x, y) = at(*q);
        svg.text(x + symbol.dx, y + TEXT * 0.34, &symbol.text, Type::new(TEXT, p.ink).anchor(symbol.anchor));
    }
    svg.close();
    svg.open("names");
    let mut hidden = 0;
    for (i, b) in &names {
        let atom = &m.atoms[*i];
        let (x, y) = at((b[0] + 0.5, b[3] - NAME * 0.1));
        let name = atom.name.as_deref().unwrap_or_default();
        svg.text(x, y, name, Type::new(NAME, p.sea).halo(p.paper));
        if let Some(deviation) = &atom.deviation {
            let from = x + if name.is_empty() { 0.0 } else { font::width(name, NAME) + 3.0 };
            let look = Type::new(NAME, if atom.outside { p.sand } else { p.ink_soft }).halo(p.paper);
            svg.text(from, y, deviation, if atom.outside { look.bold() } else { look });
        }
        hidden += usize::from(names.iter().any(|(j, o)| j != i && shared(b, o) > 2.0));
    }
    svg.close();
    let remarks = if hidden > 0 { vec![Remark::LabelsLeftOut(hidden)] } else { Vec::new() };
    Drawing { svg: svg.finish(), width, height, remarks }
}

/// Side of the second line of a double bond, 1 or -1: where the neighbours are, inside a ring. 0 if it stands in the
/// middle, at the end of a chain and where both sides are alike.
fn ring_side(bond: &Bond, points: &[Point], near: &[Vec<usize>]) -> f64 {
    let (p, q) = (points[bond.a], points[bond.b]);
    if near[bond.a].len() == 1 || near[bond.b].len() == 1 {
        return 0.0;
    }
    let mut side = 0.0;
    for (centre, other) in [(bond.a, bond.b), (bond.b, bond.a)] {
        for j in near[centre].iter().filter(|j| **j != other) {
            side += ((points[*j].1 - p.1) * (q.0 - p.0) - (points[*j].0 - p.0) * (q.1 - p.1)).signum();
        }
    }
    if side == 0.0 { 0.0 } else { side.signum() }
}

fn bond_path(
    bond: &Bond,
    points: &[Point],
    near: &[Vec<usize>],
    symbols: &[Option<Symbol>],
    at: impl Fn(Point) -> Point,
) -> String {
    let (p, q) = (points[bond.a], points[bond.b]);
    let whole = length(p, q).max(1e-6);
    let (ux, uy) = ((q.0 - p.0) / whole, (q.1 - p.1) / whole);
    let gap = |i: usize| if symbols[i].is_some() { 8.5 } else { 0.0 };
    let mut d = String::new();
    let mut line = |side: f64, trim: f64| {
        let (s, e) = (gap(bond.a) + trim, whole - gap(bond.b) - trim);
        let (a, b) = (
            at((p.0 + ux * s - uy * side, p.1 + uy * s + ux * side)),
            at((p.0 + ux * e - uy * side, p.1 + uy * e + ux * side)),
        );
        let _ = write!(d, "M{} {}L{} {}", number(a.0, 2), number(a.1, 2), number(b.0, 2), number(b.1, 2));
    };
    match bond.order {
        3 => [0.0, 3.2, -3.2].into_iter().for_each(|side| line(side, 0.0)),
        2 => {
            let side = ring_side(bond, points, near);
            if side == 0.0 {
                line(1.9, 0.0);
                line(-1.9, 0.0);
            } else {
                line(0.0, 0.0);
                line(side * 3.9, 3.4);
            }
        }
        _ => line(0.0, 0.0),
    }
    d
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn atom(element: &str, hydrogens: u8, x: f64, y: f64) -> Atom {
        Atom { element: element.into(), hydrogens, x, y, name: Some("123.45".into()), ..Atom::default() }
    }

    fn ring(n: usize) -> Molecule {
        let of = |i: usize| {
            let angle = i as f64 * std::f64::consts::TAU / n as f64;
            atom("C", 1, 1.5 * angle.cos(), 1.5 * angle.sin())
        };
        Molecule {
            title: "ring".into(),
            atoms: (0..n).map(of).collect(),
            bonds: (0..n).map(|i| Bond { a: i, b: (i + 1) % n, order: if i % 2 == 0 { 2 } else { 1 } }).collect(),
            palette: Palette::CHART,
            bond: 34.0,
        }
    }

    #[test]
    fn hydrogens_stand_away_from_the_bond() {
        assert_eq!(symbol(&atom("O", 1, 0.0, 0.0), 1, true).unwrap().text, "HO");
        assert_eq!(symbol(&atom("N", 2, 0.0, 0.0), 1, false).unwrap().text, "NH₂");
        assert_eq!(symbol(&Atom { charge: -1, ..atom("O", 0, 0.0, 0.0) }, 1, false).unwrap().text, "O⁻");
        assert!(symbol(&atom("C", 3, 0.0, 0.0), 1, false).is_none());
        assert_eq!(symbol(&atom("C", 4, 0.0, 0.0), 0, false).unwrap().text, "CH₄");
    }

    #[test]
    fn names_of_a_ring_do_not_hide_each_other() {
        let drawing = draw(&ring(6));
        assert!(drawing.remarks.is_empty(), "{:?}", drawing.remarks);
        // Each name is written twice: rim and text.
        assert_eq!(drawing.svg.matches(">123.45<").count(), 12);
        assert!(crate::png(&drawing, 2.0).is_ok());
    }

    #[test]
    fn nonsense_does_not_break_it() {
        let mut m = ring(5);
        m.atoms[0].x = f64::NAN;
        m.bonds.push(Bond { a: 0, b: 99, order: 1 });
        m.bonds.push(Bond { a: 2, b: 2, order: 7 });
        assert!(!draw(&m).svg.contains("NaN"));
        let same = Molecule { atoms: vec![atom("C", 0, 1.0, 1.0); 3], ..ring(3) };
        assert!(!draw(&same).svg.contains("NaN"));
        let empty = Molecule { atoms: vec![], bonds: vec![], ..ring(3) };
        assert!(crate::png(&draw(&empty), 1.0).is_ok());
    }
}

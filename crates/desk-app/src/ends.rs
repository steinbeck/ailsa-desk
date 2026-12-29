//! Which signals a correlation speaks of. The only place that ties the two sides of a correlation to the axes of its peak.
//!
//! In HMBC and HSQC side `a` is the atom of the indirect axis and side `b` the one with the proton. A COSY shows two protons,
//! and which of them was called `a` says nothing about the axes: the peak that was kept is the stronger of two mirror images.
//! Whoever wants to name a proton of a CH2 has to ask here.

use desk_core::model::{Atom, Id, Link, LinkKind, Peak};
use desk_core::state::State;

/// An atom on one side of a correlation with the shift the correlation speaks of.
#[derive(Debug, Clone, PartialEq)]
pub struct End {
    pub atom: Id,
    /// Shift of the atom itself, or of its protons if the correlation is one of its protons. One value, unless the correlation has
    /// no peak: then nothing tells two protons of an atom apart. None if the atom has no signal.
    pub shifts: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ends {
    pub a: Vec<End>,
    pub b: Vec<End>,
    /// The peak, read in the order of the sides.
    pub at: Option<[f64; 2]>,
}

fn nearest(shifts: &[f64], to: f64) -> Option<f64> {
    shifts.iter().copied().min_by(|x, y| (x - to).abs().total_cmp(&(y - to).abs()))
}

pub fn ends(state: &State, link: &Link) -> Ends {
    let atoms = |ids: &[Id]| -> Vec<&Atom> { ids.iter().filter_map(|id| state.get::<Atom>(id)).collect() };
    let (a, b) = (atoms(&link.a), atoms(&link.b));
    let peak = link.peak.as_ref().and_then(|p| state.get::<Peak>(p));
    let at = peak.and_then(|p| Some([*p.at.first()?, *p.at.get(1)?]));
    // How far the protons of a side lie from a place, on average.
    let away = |side: &[&Atom], to: f64| {
        let all: Vec<f64> = side.iter().filter_map(|a| Some((nearest(&a.proton_shifts, to)? - to).abs())).collect();
        if all.is_empty() { 0.0 } else { all.iter().sum::<f64>() / all.len() as f64 }
    };
    let at = match at {
        Some([y, x]) if link.kind == LinkKind::Cosy && away(&a, y) + away(&b, x) > away(&a, x) + away(&b, y) => {
            Some([x, y])
        }
        other => other,
    };
    let side = |side: &[&Atom], proton: bool, at: Option<f64>| {
        let shifts = |a: &Atom| match at {
            _ if !proton => a.shift.into_iter().collect(),
            Some(at) => nearest(&a.proton_shifts, at).into_iter().collect(),
            None => a.proton_shifts.clone(),
        };
        side.iter().map(|a| End { atom: a.id.clone(), shifts: shifts(a) }).collect()
    };
    Ends { a: side(&a, link.kind == LinkKind::Cosy, at.map(|at| at[0])), b: side(&b, true, at.map(|at| at[1])), at }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use desk_core::model::{Choice, Entity, LinkStatus, Origin, PeakRole};
    use desk_core::state::Change;
    use desk_core::text::Text;
    use std::sync::Arc;

    fn atom(id: &str, shift: f64, protons: &[f64]) -> Atom {
        let origin = || Origin::computed("test", "");
        Atom {
            id: id.into(),
            element: "C".into(),
            label: id.to_uppercase(),
            shift: Some(shift),
            peak: None,
            proton_shifts: protons.to_vec(),
            hydrogens: Choice { allowed: vec![2], basis: Text::default(), origin: origin() },
            hybrid: Choice { allowed: vec![], basis: Text::default(), origin: origin() },
            charge: 0,
            valence: None,
            equivalent: None,
            named: false,
            origin: origin(),
        }
    }

    fn named(kind: LinkKind, at: Option<[f64; 2]>) -> (Vec<f64>, Vec<f64>, Option<[f64; 2]>) {
        let link = Link {
            id: "l1".into(),
            kind,
            peak: at.map(|_| "p1".into()),
            a: vec!["a1".into()],
            b: vec!["a2".into()],
            status: LinkStatus::Used,
            reach: None,
            basis: Text::default(),
            measured: Text::default(),
            origin: Origin::computed("test", ""),
        };
        let peak = |at: [f64; 2]| Peak {
            id: "p1".into(),
            spectrum: "s1".into(),
            at: at.to_vec(),
            height: 1.0,
            snr: None,
            width_hz: None,
            role: PeakRole::Signal,
            hint: None,
            origin: Origin::Measured,
        };
        let mut all: Vec<Entity> =
            vec![atom("a1", 28.54, &[1.76, 1.22]).into(), atom("a2", 29.43, &[2.85, 2.67]).into()];
        all.extend(at.map(|at| peak(at).into()));
        let put = |e: Entity| Change { id: e.id().clone(), before: None, after: Some(Arc::new(e)) };
        let state = State::default().imagined(&all.into_iter().map(put).collect::<Vec<_>>()).unwrap();
        let found = ends(&state, &link);
        (found.a[0].shifts.clone(), found.b[0].shifts.clone(), found.at)
    }

    #[test]
    fn the_axes_of_a_cosy_say_nothing_about_the_sides() {
        // The same pair of protons, seen on either side of the diagonal.
        let cosy = |at| named(LinkKind::Cosy, Some(at));
        assert_eq!(cosy([1.25, 2.84]), (vec![1.22], vec![2.85], Some([1.25, 2.84])));
        assert_eq!(cosy([2.84, 1.25]), (vec![1.22], vec![2.85], Some([1.25, 2.84])));
        assert_eq!(cosy([2.66, 1.75]), (vec![1.76], vec![2.67], Some([1.75, 2.66])));
    }

    #[test]
    fn an_hmbc_has_its_carbon_on_the_first_axis() {
        let found = named(LinkKind::Hmbc, Some([28.5, 2.66]));
        assert_eq!(found, (vec![28.54], vec![2.67], Some([28.5, 2.66])));
    }

    #[test]
    fn without_a_peak_nothing_tells_two_protons_apart() {
        assert_eq!(named(LinkKind::Hmbc, None), (vec![28.54], vec![2.85, 2.67], None));
    }
}

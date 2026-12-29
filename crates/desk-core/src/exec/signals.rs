//! What signals of 1D spectra stand for: how many protons an area means, and which atom a signal belongs to.

use super::{Context, Done, Refusal, Result, find};
use crate::model::{Atom, Id, Origin, Peak, Range, Spectrum};
use crate::state::Transaction;
use crate::text;
use crate::text::{Text, ppm};

/// Sets the scale of the integrals of a spectrum: this one stands for so many protons, the others follow by their area.
pub fn calibrate(tx: &mut Transaction<'_>, cx: &Context<'_>, id: &Id, protons: f64) -> Result {
    let chosen = find::<Range>(tx, id)?;
    if !(protons.is_finite() && protons > 0.0) {
        return Err(Refusal::invalid(text!(
            "The number of protons must be greater than 0.",
            "Die Zahl der Protonen muss größer als 0 sein."
        )));
    }
    if chosen.area <= 0.0 {
        return Err(Refusal::invalid(text!(
            "This stretch has no positive area to measure the others by.",
            "Dieser Bereich hat keine positive Fläche, an der sich die anderen messen ließen."
        )));
    }
    let per_area = protons / chosen.area;
    let mut count = 0;
    for mut range in
        tx.all::<Range>().into_iter().filter(|r| r.spectrum == chosen.spectrum).cloned().collect::<Vec<_>>()
    {
        range.protons = (range.area > 0.0).then(|| rounded(range.area * per_area));
        if range.id == chosen.id {
            range.protons = Some(protons);
            range.origin = cx.origin();
        }
        count += 1;
        tx.put(range);
    }
    Ok(Done::new(text!(
        "{} ⟨integral|integrals⟩ scaled so that {} ppm stands for {} H",
        "{} ⟨Integral|Integrale⟩ so eingestellt, dass {} ppm für {} H steht";
        count, ppm((chosen.from + chosen.to) / 2.0), protons
    )))
}

fn rounded(protons: f64) -> f64 {
    (protons * 100.0).round() / 100.0
}

/// Says which atoms a signal of a 1D spectrum belongs to; none releases it.
pub fn assign(tx: &mut Transaction<'_>, cx: &Context<'_>, signal: &Id, ids: &[Id]) -> Result {
    let atoms: Vec<Atom> = ids.iter().map(|id| find::<Atom>(tx, id)).collect::<Result<_>>()?;
    let range = tx.get::<Range>(signal).cloned();
    let (spectrum, place, limits) = match &range {
        Some(r) => {
            let middle = (r.from + r.to) / 2.0;
            (r.spectrum.clone(), r.multiplet.as_ref().map_or(middle, |m| m.shift), (r.to.min(r.from), r.to.max(r.from)))
        }
        None => {
            let peak = find::<Peak>(tx, signal)?;
            let at = peak.at.first().copied().unwrap_or(0.0);
            (peak.spectrum, at, (at - 0.03, at + 0.03))
        }
    };
    let spectrum = find::<Spectrum>(tx, &spectrum)?;
    let [axis] = spectrum.axes.as_slice() else {
        return Err(Refusal::invalid(text!(
            "A cross-peak belongs to two atoms: assign it as a correlation.",
            "Ein Kreuzsignal gehört zu zwei Atomen: Bitte als Korrelation zuordnen."
        )));
    };
    let nucleus = axis.nucleus.clone().unwrap_or_default();
    let element = nucleus.trim_start_matches(|c: char| c.is_ascii_digit()).to_owned();
    if element == "H" {
        protons(tx, cx, range, &atoms, place, limits)?;
    } else {
        if let Some(other) = atoms.iter().find(|a| a.element != element) {
            return Err(Refusal::invalid(text!(
                "{} is no {}, so it cannot have a signal in {}.",
                "{} ist kein {} und kann deshalb kein Signal in {} haben.";
                other.label, element, spectrum.label
            )));
        }
        for mut atom in tx.all::<Atom>().into_iter().cloned().collect::<Vec<_>>() {
            let wanted = atoms.iter().any(|a| a.id == atom.id);
            if wanted {
                atom.peak = Some(signal.clone());
                atom.shift = Some(place);
            } else if atom.peak.as_ref() == Some(signal) {
                atom.peak = None;
            } else {
                continue;
            }
            atom.origin = cx.origin();
            tx.put(atom);
        }
    }
    let names = super::list(&atoms.iter().map(|a| a.label.clone()).collect::<Vec<_>>());
    Ok(Done::new(if atoms.is_empty() {
        text!("The signal at {} ppm belongs to no atom", "Das Signal bei {} ppm gehört zu keinem Atom"; ppm(place))
    } else {
        Text::new(
            format!("The signal at {} ppm belongs to {}", ppm(place), names.en),
            format!("Das Signal bei {} ppm gehört zu {}", ppm(place), names.de),
        )
    }))
}

/// A 1H signal: the atoms get its shift for one of their protons, a stretch remembers its atoms.
fn protons(
    tx: &mut Transaction<'_>,
    cx: &Context<'_>,
    range: Option<Range>,
    atoms: &[Atom],
    place: f64,
    (low, high): (f64, f64),
) -> Result<()> {
    for atom in atoms {
        if atom.hydrogens.allowed == [0] {
            return Err(Refusal::invalid(text!(
                "{} carries no hydrogen, so it has no 1H signal.",
                "{} trägt keinen Wasserstoff und hat deshalb kein 1H-Signal.";
                atom.label
            )));
        }
        let mut atom = atom.clone();
        let shifts = &mut atom.proton_shifts;
        if !shifts.iter().any(|s| (low..=high).contains(s)) {
            // Only the two protons of a CH2 can lie apart.
            let most = if atom.hydrogens.allowed.contains(&2) { 2 } else { 1 };
            if shifts.len() >= most {
                let nearest = (0..shifts.len()).min_by(|a, b| {
                    let far = |i: &usize| shifts.get(*i).map_or(f64::MAX, |s| (s - place).abs());
                    far(a).total_cmp(&far(b))
                });
                if let Some(i) = nearest {
                    shifts.remove(i);
                }
            }
            shifts.push((place * 1000.0).round() / 1000.0);
            shifts.sort_by(|a, b| b.total_cmp(a));
            atom.origin = cx.origin();
            tx.put(atom);
        }
    }
    if let Some(mut range) = range {
        range.atoms = atoms.iter().map(|a| a.id.clone()).collect();
        range.origin = Origin::of(cx.actor);
        tx.put(range);
    }
    Ok(())
}

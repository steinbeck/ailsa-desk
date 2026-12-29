//! Proposals for correlations: HMBC and COSY.
//!
//! A used correlation is imposed on every candidate, so one that spans a bond too many excludes the right structure. A correlation
//! that is held back costs nothing but time. Hence everything that may well be longer is held back, with the reason.

use super::first;
use crate::app::App;
use crate::checks::{SAME_CARBON, STRONG};
use crate::measure::cross_hint_text;
use crate::propose::{evidence, indirect_resolution, put_peak};
use crate::spectra::Loaded;
use desk_core::command::Command;
use desk_core::desk::Receipt;
use desk_core::exec::{Done, Refusal};
use desk_core::model::{
    Actor, Atom, Hybrid, Id, Kind, Link, LinkKind, LinkStatus, Origin, Peak, PeakRole, Spectrum, SpectrumKind,
};
use desk_core::state::State;
use desk_core::text;
use desk_core::text::{Text, ppm};
use spectro_dsp::cross_peaks::{CrossHint, CrossOptions, CrossPeak, Guide, GuidedPeaks, Known, PairProposal, Side};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// A correlation weaker than this part of the strongest one of the same proton is held back at first: it may well span
/// four bonds. The strength of a correlation depends on the coupling, not on the distance, so this is a hint to look,
/// not a rule of chemistry. A methyl group turns freely, so its couplings over two and three bonds are all alike and a weak one is
/// suspicious. In aromatic rings couplings over two and over four bonds are both small beside the one over three. At other saturated
/// carbons the couplings follow the angles and vary most.
fn weak(p: &Proton) -> f64 {
    match (p.hybrid, p.hydrogens) {
        (_, Some(3)) => 0.4,
        (Some(Hybrid::Sp3), _) => 0.25,
        _ => 0.3,
    }
}

/// One proton signal: the atoms it may belong to and where it lies.
struct Proton {
    atom: Id,
    ppm: f64,
    /// What is known about the carbon: hydrogens and hybridisation if decided.
    hydrogens: Option<u8>,
    hybrid: Option<Hybrid>,
    /// Stands for all atoms that share the signal.
    group: String,
}

pub fn links(
    app: &Arc<App>,
    actor: &Actor,
    why: Option<String>,
    id: &Id,
    tolerance_indirect: f64,
    tolerance_proton: f64,
) -> Result<Receipt, Refusal> {
    let state = app.state()?;
    let (spectrum, loaded) = app.loaded(id)?;
    let given = |t: f64| (t.is_finite() && t > 0.0).then_some(t);
    let protons: Vec<Proton> = state
        .all::<Atom>()
        .flat_map(|a| {
            a.proton_shifts.iter().map(|s| Proton {
                atom: a.id.clone(),
                ppm: *s,
                hydrogens: a.hydrogens.decided(),
                hybrid: a.hybrid.decided(),
                group: a.equivalent.clone().unwrap_or_else(|| a.id.to_string()),
            })
        })
        .collect();
    if protons.is_empty() {
        return Err(first(text!(
            "No atom has a proton shift yet. Propose the atoms first, with an HSQC spectrum.",
            "Noch hat kein Atom eine Protonenverschiebung. Bitte zuerst die Atome vorschlagen lassen, mit einem HSQC-Spektrum."
        )));
    }
    let (proposals, unexplained) = match spectrum.kind {
        SpectrumKind::Hmbc => {
            hmbc(&state, &spectrum, &loaded, &protons, given(tolerance_indirect), given(tolerance_proton))?
        }
        SpectrumKind::Cosy => {
            let resolution = indirect_resolution(app, &spectrum);
            let one = evidence::best(app, &state, &[SpectrumKind::Proton]);
            let all: Vec<f64> = protons.iter().map(|p| p.ppm).collect();
            let away = one.as_ref().map_or(0.0, |s| evidence::proton_offset(&s.loaded, &all));
            let shape = |ppm: f64| one.as_ref().and_then(|s| is_singlet(&s.loaded, ppm + away));
            let (f1, f2) = (given(tolerance_indirect), given(tolerance_proton));
            (cosy(&spectrum, &loaded, &protons, f1, f2, resolution, &shape)?, vec![])
        }
        _ => {
            return Err(Refusal::invalid(text!(
                "Correlations can be proposed from HMBC and COSY spectra. {} is neither.",
                "Korrelationen lassen sich aus HMBC- und COSY-Spektren vorschlagen. {} ist keines von beiden.";
                spectrum.label
            )));
        }
    };
    let command = Command::LinksPropose { spectrum: id.clone(), tolerance_indirect, tolerance_proton };
    app.change(|desk| {
        desk.record(actor, command, why, |tx| {
            // Earlier proposals from this spectrum that nobody has judged give way.
            let old: Vec<Link> = tx.all::<Link>().into_iter().cloned().collect();
            let mut judged: Vec<Link> = Vec::new();
            for link in old {
                let from_here =
                    link.peak.as_ref().and_then(|p| tx.get::<Peak>(p)).is_some_and(|p| p.spectrum == spectrum.id);
                if from_here && !link.origin.is_decision() {
                    let peak = link.peak.clone();
                    tx.remove(&link.id);
                    if let Some(peak) = peak.filter(|p| tx.get::<Peak>(p).is_some_and(|p| !p.origin.is_decision())) {
                        tx.remove(&peak);
                    }
                } else {
                    judged.push(link);
                }
            }
            // So do cross-peaks the last proposal found no carbon for.
            let linked: BTreeSet<Id> = judged.iter().filter_map(|l| l.peak.clone()).collect();
            let own = |o: &Origin| matches!(o, Origin::Computed { by, .. } if by == "proposal");
            let loose: Vec<Id> = tx
                .all::<Peak>()
                .into_iter()
                .filter(|p| p.spectrum == spectrum.id && own(&p.origin) && !linked.contains(&p.id))
                .map(|p| p.id.clone())
                .collect();
            for id in &loose {
                tx.remove(id);
            }
            let mut created = Vec::new();
            let mut used = 0;
            for p in proposals {
                let same = |l: &Link| {
                    l.kind == p.kind
                        && ((l.a == p.a && l.b == p.b) || (p.kind == LinkKind::Cosy && l.a == p.b && l.b == p.a))
                };
                if judged.iter().any(same) {
                    continue;
                }
                let role = if p.status == LinkStatus::Rejected { PeakRole::Artefact } else { PeakRole::Signal };
                let peak = put_peak(tx, &spectrum, &p.peak, role);
                let id = tx.new_id(Kind::Link);
                used += usize::from(p.status == LinkStatus::Used);
                tx.put(Link {
                    id: id.clone(),
                    kind: p.kind,
                    peak: Some(peak),
                    a: p.a,
                    b: p.b,
                    status: p.status,
                    reach: None,
                    basis: p.basis,
                    measured: Text::default(),
                    origin: Origin::computed("proposal", spectrum.label.clone()),
                });
                created.push(id);
            }
            for peak in &unexplained {
                put_peak(tx, &spectrum, peak, PeakRole::Signal);
            }
            let (n, held, more) = (created.len(), created.len() - used, unexplained.len());
            let mut said = text!(
                "{}: {} ⟨correlation|correlations⟩ proposed, {} of them not used at first", "{}: {} ⟨Korrelation|Korrelationen⟩ vorgeschlagen, {} davon zunächst nicht verwendet";
                spectrum.label, n, held
            );
            if more > 0 {
                let rest = text!(
                    "; {} ⟨strong cross-peak fits|strong cross-peaks fit⟩ no carbon of the list", "; {} ⟨starkes Kreuzsignal passt|starke Kreuzsignale passen⟩ zu keinem Kohlenstoff der Liste";
                    more
                );
                said = Text::new(said.en + &rest.en, said.de + &rest.de);
            }
            Ok(Done::with(said, created))
        })
    })
}

struct Proposed {
    kind: LinkKind,
    a: Vec<Id>,
    b: Vec<Id>,
    status: LinkStatus,
    basis: Text,
    peak: CrossPeak,
}

fn sorted(mut ids: Vec<Id>) -> Vec<Id> {
    ids.sort();
    ids.dedup();
    ids
}

fn hmbc(
    state: &State,
    spectrum: &Spectrum,
    loaded: &Loaded,
    protons: &[Proton],
    tolerance_indirect: Option<f64>,
    tolerance_proton: Option<f64>,
) -> Result<(Vec<Proposed>, Vec<CrossPeak>), Refusal> {
    let carbons: Vec<(&Id, f64)> =
        state.all::<Atom>().filter(|a| a.element == "C").filter_map(|a| Some((&a.id, a.shift?))).collect();
    let (hidden, crowded) = overlaid(state);
    let [away1, away2] = away(loaded, &carbons.iter().map(|c| c.1).collect::<Vec<_>>(), protons);
    let mhz = loaded.data.axes.get(1).and_then(|a| a.reference_mhz).unwrap_or(400.0);
    let guide = Guide {
        f1: carbons
            .iter()
            .map(|(_, s)| Known { ppm: *s - away1, half_width: 0.0, tolerance: tolerance_indirect })
            .collect(),
        f2: protons
            .iter()
            .map(|p| Known { ppm: p.ppm - away2, half_width: half_width(p) / mhz, tolerance: tolerance_proton })
            .collect(),
        one_bond: carbons
            .iter()
            .enumerate()
            .flat_map(|(i, (id, _))| {
                protons.iter().enumerate().filter(move |(_, p)| p.atom == **id).map(move |(j, _)| (i, j))
            })
            .collect(),
    };
    let options = CrossOptions { min_snr: 10.0, ..CrossOptions::default() };
    let found = spectro_dsp::cross_peaks::guided(&loaded.data, &guide, &options)
        .map_err(|e| Refusal { code: "not_possible".into(), text: text!("{}: {}.", "{}: {}."; spectrum.label, e) })?;
    // Strongest correlation of each proton signal, artefacts aside.
    let mut strongest: BTreeMap<usize, f64> = BTreeMap::new();
    for p in found.proposals.iter().filter(|p| p.peak.hints.is_empty()) {
        let most = strongest.entry(p.f2).or_default();
        *most = most.max(p.peak.snr);
    }
    let rows: Vec<([f64; 2], f64)> = found
        .proposals
        .iter()
        .map(|p| &p.peak)
        .chain(&found.strongest_elsewhere)
        .flat_map(|p| p.lines.iter().map(|l| (l.at, l.height)))
        .collect();
    let unexplained = without_carbon(&found, &guide, protons, &strongest, &rows, mhz);
    let mut list: Vec<Proposed> = Vec::new();
    for p in found.proposals {
        let crossings: Vec<(usize, usize)> =
            std::iter::once((p.f1, p.f2)).chain(p.alternatives.iter().copied()).collect();
        // Not the carbon that carries the proton itself.
        let real: Vec<(&Id, &Id)> = crossings
            .iter()
            .filter_map(|(i, j)| Some((carbons.get(*i)?.0, &protons.get(*j)?.atom)))
            .filter(|(c, h)| c != h)
            .collect();
        if real.is_empty() {
            continue;
        }
        let mut a = sorted(real.iter().map(|(c, _)| (*c).clone()).collect());
        // The correlation may be one of a carbon without a signal of its own that lies under this one.
        if a.iter().any(|c| crowded.contains(c)) {
            a.extend(hidden.iter().cloned());
        }
        let mut b = sorted(real.iter().map(|(_, h)| (*h).clone()).collect());
        // Two carbons at one place may each have one of the protons.
        let open = |id: &Id| state.get::<Atom>(id).is_some_and(|a| a.hydrogens.is_open() && a.proton_shifts.len() == 2);
        if b.iter().any(|h| crowded.contains(h) && open(h)) {
            b.extend(hidden.iter().cloned());
        }
        // Whichever of the possible protons it is, it has to be strong for that one.
        let most = crossings.iter().filter_map(|(_, j)| strongest.get(j)).copied().fold(0.0, f64::max);
        let share = p.peak.snr / if most > 0.0 { most } else { p.peak.snr.max(1e-9) };
        let snr = p.peak.snr;
        let on_foot = on_foot(&p.peak, &rows, mhz);
        let (status, basis) = match p.peak.hints.first() {
            Some(hint @ CrossHint::Satellite { .. }) => (LinkStatus::Rejected, cross_hint_text(hint)),
            Some(hint) => (LinkStatus::Held, cross_hint_text(hint)),
            None if on_foot => (
                LinkStatus::Held,
                text!(
                    "beside a much stronger peak of the same carbon",
                    "neben einem viel stärkeren Signal desselben Kohlenstoffs"
                ),
            ),
            None if share < protons.get(p.f2).map_or(0.4, weak) => (
                LinkStatus::Held,
                text!(
                    "{:.0} × noise, {:.0} % of the strongest correlation of this proton: may span four bonds",
                    "{:.0} × Rauschen, {:.0} % der stärksten Korrelation dieses Protons: kann über vier Bindungen gehen";
                    snr, share * 100.0
                ),
            ),
            None => (LinkStatus::Used, text!("{:.0} × noise", "{:.0} × Rauschen"; snr)),
        };
        // Two lines of the same pair (a CH2 with two shifts) are one statement; the stronger one speaks.
        if let Some(known) = list.iter_mut().find(|k| k.a == a && k.b == b) {
            if status == LinkStatus::Used && known.status != LinkStatus::Used {
                *known = Proposed { kind: LinkKind::Hmbc, a, b, status, basis, peak: p.peak };
            }
            continue;
        }
        list.push(Proposed { kind: LinkKind::Hmbc, a, b, status, basis, peak: p.peak });
    }
    Ok((list, unexplained))
}

/// A maximum on the foot of a much stronger peak in the same row belongs to that one.
fn on_foot(peak: &CrossPeak, rows: &[([f64; 2], f64)], mhz: f64) -> bool {
    rows.iter().any(|(at, height)| {
        let away = (at[1] - peak.at[1]).abs();
        (at[0] - peak.at[0]).abs() < SAME_CARBON
            && away > 0.012
            && away < 60.0 / mhz
            && height.abs() > 5.0 * peak.height.abs()
    })
}

/// Strong cross-peaks of a known proton where no carbon is known, one for each proton and place. A carbon that is too weak in the 13C
/// spectrum, or was taken for an impurity, leaves no other trace. Nothing is concluded from them; they are only not passed over.
fn without_carbon(
    found: &GuidedPeaks,
    guide: &Guide,
    protons: &[Proton],
    strongest: &BTreeMap<usize, f64>,
    rows: &[([f64; 2], f64)],
    mhz: f64,
) -> Vec<CrossPeak> {
    // Weaker ones would be held back if the carbon were known, so they are no reason to miss one.
    let counts = |proton: usize, p: &CrossPeak| {
        let most = strongest.get(&proton).copied().unwrap_or_default();
        p.snr >= STRONG && p.snr >= protons.get(proton).map_or(0.4, weak) * most
    };
    let mut list: Vec<(usize, CrossPeak)> = Vec::new();
    // Strongest first, so the weaker lines of a multiplet join the strongest one.
    for spot in &found.clear_elsewhere {
        let nearest = guide
            .f2
            .iter()
            .enumerate()
            .map(|(j, k)| (j, (k.ppm - spot.at[1]).abs() - k.half_width))
            .filter(|(j, away)| *away <= guide.f2[*j].tolerance.unwrap_or(found.tolerance[1]))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((proton, _)) = nearest else { continue };
        let near = |p: &CrossPeak| (p.at[0] - spot.at[0]).abs() < SAME_CARBON;
        if let Some((_, peak)) = list.iter_mut().find(|(j, p)| *j == proton && near(p)) {
            peak.lines.extend(spot.lines.iter().copied());
        } else if counts(proton, spot) && !on_foot(spot, rows, mhz) {
            list.push((proton, spot.clone()));
        }
    }
    list.into_iter().map(|(_, p)| centred(p)).collect()
}

/// Puts a peak into the middle of its lines; low ones are noise beside it.
fn centred(mut peak: CrossPeak) -> CrossPeak {
    let high = |height: f64| height.abs() >= 0.25 * peak.height.abs();
    let (mut sum, mut weight) = ([0.0; 2], 0.0);
    for line in peak.lines.iter().filter(|l| high(l.height)) {
        let w = line.height.abs();
        sum = [sum[0] + w * line.at[0], sum[1] + w * line.at[1]];
        weight += w;
    }
    if weight > 0.0 {
        peak.at = [sum[0] / weight, sum[1] / weight];
    }
    peak
}

/// What to add to the axes of an HMBC to match the carbon signals and the proton shifts.
fn away(loaded: &Loaded, carbons: &[f64], protons: &[Proton]) -> [f64; 2] {
    let options = CrossOptions { min_snr: 15.0, limit: 80, ..CrossOptions::default() };
    let Ok(found) = spectro_dsp::cross_peaks::pick(&loaded.data, &options) else { return [0.0; 2] };
    let clear: Vec<[f64; 2]> = found.peaks.iter().filter(|p| p.hints.is_empty()).map(|p| p.at).collect();
    let shifts: Vec<f64> = protons.iter().map(|p| p.ppm).collect();
    let step = loaded.data.axes.first().map_or(0.2, |a| a.step.abs());
    [
        evidence::offset(carbons, &clear.iter().map(|a| a[0]).collect::<Vec<_>>(), (1.5 * step).clamp(0.15, 0.5), 3.0),
        evidence::offset(&shifts, &clear.iter().map(|a| a[1]).collect::<Vec<_>>(), 0.02, 0.08),
    ]
}

/// Half the width of the multiplet in Hz: up to three neighbours at a methyl or an sp2 CH, more at others.
fn half_width(p: &Proton) -> f64 {
    match (p.hybrid, p.hydrogens) {
        (_, Some(3)) | (Some(Hybrid::Sp2), Some(1)) => 9.0,
        _ => 18.0,
    }
}

/// Carbons without a signal of their own, and the signals high enough to hide one.
fn overlaid(state: &State) -> (Vec<Id>, Vec<Id>) {
    let carbons: Vec<&Atom> = state.all::<Atom>().filter(|a| a.element == "C").collect();
    let hidden: Vec<Id> = carbons.iter().filter(|a| a.shift.is_none()).map(|a| a.id.clone()).collect();
    if hidden.is_empty() {
        return (hidden, Vec::new());
    }
    // height for one carbon
    let height = |a: &Atom| -> Option<f64> {
        let sharing = carbons.iter().filter(|b| a.equivalent.is_some() && b.equivalent == a.equivalent).count().max(1);
        Some(state.get::<Peak>(a.peak.as_ref()?)?.height.abs() / sharing as f64)
    };
    let carries = |a: &Atom| !a.hydrogens.allowed.contains(&0);
    let usual = |with: bool| {
        let mut h: Vec<f64> = carbons.iter().filter(|a| carries(a) == with).filter_map(|a| height(a)).collect();
        h.sort_by(f64::total_cmp);
        h.get(h.len() / 2).copied()
    };
    let (with, without) = (usual(true), usual(false));
    let crowded = carbons
        .iter()
        .filter(|a| {
            let usual = if carries(a) { with } else { without };
            height(a).zip(usual).is_some_and(|(h, u)| h > 1.15 * u)
        })
        .map(|a| a.id.clone())
        .collect();
    (hidden, crowded)
}

/// Whether the line at a shift of the 1H spectrum is a single one: no other line of comparable height within the reach of a
/// vicinal coupling. None if there is no clear line.
fn is_singlet(loaded: &Loaded, ppm: f64) -> Option<bool> {
    let axis = loaded.data.axes.first()?;
    let mhz = axis.reference_mhz?;
    let index = |p: f64| axis.index(p).round().clamp(0.0, axis.size.saturating_sub(1) as f64) as usize;
    let part = |half: f64| {
        let (a, b) = (index(ppm + half / mhz), index(ppm - half / mhz));
        (a.min(b), a.max(b))
    };
    let values = &loaded.data.block.re;
    let (from, to) = part((0.015 * mhz).max(8.0));
    let (top, height) = (from..=to).filter_map(|i| Some((i, *values.get(i)?))).max_by(|a, b| a.1.total_cmp(&b.1))?;
    if loaded.noise.ratio(height) < 30.0 {
        return None;
    }
    let hertz = axis.step.abs() * mhz;
    // down to a third of the height on both sides, then no second rise until 9 Hz away
    let side = |up: bool| -> bool {
        let mut fallen = false;
        for k in 1..=(9.0 / hertz) as usize {
            let i = if up { top.checked_add(k) } else { top.checked_sub(k) };
            let Some(v) = i.and_then(|i| values.get(i)) else { return true };
            if *v < height / 3.0 {
                fallen = true;
            } else if fallen || k as f64 * hertz > 5.0 {
                return false;
            }
        }
        true
    };
    Some(side(true) && side(false))
}

/// Two protons that couple, read from both sides of the diagonal.
struct Pair {
    a: Vec<usize>,
    b: Vec<usize>,
    snr: f64,
    both: bool,
    missing: bool,
    foot: bool,
    peak: CrossPeak,
}

fn as_pair(p: PairProposal, protons: &[Proton]) -> Option<Pair> {
    let mut a = vec![p.protons.0];
    let mut b = vec![p.protons.1];
    for (x, y) in &p.alternatives {
        // two protons of one carbon say nothing about neighbours, and if that is a possible reading, nothing is sure
        if protons[*x].group == protons[*y].group {
            return None;
        }
        a.push(*x);
        b.push(*y);
    }
    let both = p.on_both_sides();
    let missing = p.sides.iter().any(|s| matches!(s, Side::Missing));
    let seen: Vec<CrossPeak> =
        p.sides.into_iter().filter_map(|s| if let Side::Seen { peak } = s { Some(peak) } else { None }).collect();
    let foot = seen.iter().all(|p| p.hints.iter().any(|h| matches!(h, CrossHint::Foot { .. } | CrossHint::Streak)));
    let peak = seen.into_iter().max_by(|x, y| x.snr.total_cmp(&y.snr))?;
    (protons[a[0]].group != protons[b[0]].group).then_some(Pair { a, b, snr: p.snr, both, missing, foot, peak })
}

/// Why two protons cannot sit on neighbouring atoms, whatever the spectrum shows between them.
fn never_neighbours(x: &Proton, y: &Proton) -> Option<Text> {
    let methylene = |p: &Proton| p.hydrogens == Some(2) && p.hybrid == Some(Hybrid::Sp2);
    let saturated = |p: &Proton| p.hybrid == Some(Hybrid::Sp3);
    if x.hydrogens == Some(3) && y.hydrogens == Some(3) {
        return Some(text!(
            "two methyl groups are never neighbours: coupling over more bonds",
            "zwei Methylgruppen sind nie benachbart: Kopplung über mehr Bindungen"
        ));
    }
    // CH3-CH2 lies below 1.5 ppm; a methyl group above is bound to a carbon without hydrogen, to a double bond or to CH-X.
    let low_field = |p: &Proton| p.hydrogens == Some(3) && p.ppm > 1.55;
    let ethyl = |p: &Proton| p.hydrogens == Some(2) && saturated(p);
    if (low_field(x) && ethyl(y)) || (low_field(y) && ethyl(x)) {
        return Some(text!(
            "a methyl group beside a CH2 would lie below 1.5 ppm: coupling over more bonds",
            "eine Methylgruppe neben einem CH2 läge unter 1,5 ppm: Kopplung über mehr Bindungen"
        ));
    }
    if (methylene(x) && saturated(y)) || (methylene(y) && saturated(x)) {
        return Some(text!(
            "the only neighbour of =CH2 is an sp2 carbon: allylic coupling over four bonds",
            "der einzige Nachbar von =CH2 ist ein sp2-Kohlenstoff: allylische Kopplung über vier Bindungen"
        ));
    }
    None
}

/// A methyl group or a CH at a double bond with a neighbouring proton is split by several hertz.
fn unsplit(p: &Proton, is_singlet: &dyn Fn(f64) -> Option<bool>) -> Option<Text> {
    let would_show = p.hydrogens == Some(3) || (p.hydrogens == Some(1) && p.hybrid == Some(Hybrid::Sp2));
    (would_show && is_singlet(p.ppm) == Some(true)).then(|| {
        text!(
            "the signal at {} is not split by a neighbouring proton: coupling over more bonds",
            "das Signal bei {} ist nicht durch ein Nachbarproton aufgespalten: Kopplung über mehr Bindungen"; ppm(p.ppm)
        )
    })
}

/// How many neighbours with hydrogen of a kind an atom can have at most.
fn room(p: &Proton, partner: &Proton) -> usize {
    match (p.hybrid, p.hydrogens) {
        (_, Some(3)) => 1,
        // one of the two neighbours of =CH- holds the double bond
        // it has a proton signal, so if the number is open it is at least one
        (Some(Hybrid::Sp2), Some(1) | None) => {
            if partner.hybrid == Some(Hybrid::Sp3) {
                1
            } else {
                2
            }
        }
        (Some(Hybrid::Sp2), Some(2)) => 1,
        (Some(Hybrid::Sp3), Some(h)) => usize::from(4 - h.min(3)),
        _ => 3,
    }
}

fn cosy(
    spectrum: &Spectrum,
    loaded: &Loaded,
    protons: &[Proton],
    tolerance_indirect: Option<f64>,
    tolerance_direct: Option<f64>,
    resolution: Option<f64>,
    is_singlet: &dyn Fn(f64) -> Option<bool>,
) -> Result<Vec<Proposed>, Refusal> {
    let mhz = loaded.data.axes.get(1).and_then(|a| a.reference_mhz).unwrap_or(400.0);
    let step = loaded.data.axes.get(1).map_or(0.01, |a| a.step.abs());
    // Lines of a multiplet lie up to half its width from the shift read off the HSQC.
    let known: Vec<Known> = protons
        .iter()
        .map(|p| Known { ppm: p.ppm, half_width: 9.0 / mhz, tolerance: tolerance_direct.or(tolerance_indirect) })
        .collect();
    let options = CrossOptions {
        min_snr: 10.0,
        limit: 600,
        resolution: resolution.map(|r| [r.clamp(0.02, 0.12), (2.0 * step).max(0.01)]),
        ..CrossOptions::default()
    };
    let found = spectro_dsp::cross_peaks::guided_pairs(&loaded.data, &known, &options)
        .map_err(|e| Refusal { code: "not_possible".into(), text: text!("{}: {}.", "{}: {}."; spectrum.label, e) })?;
    let symmetrised = found.symmetrised;
    // Equivalent atoms and the two protons of a CH2 share their correlations: one statement each, the strongest speaks.
    let mut pairs: BTreeMap<(Vec<String>, Vec<String>), Pair> = BTreeMap::new();
    let groups = |list: &[usize]| {
        let mut g: Vec<String> = list.iter().map(|i| protons[*i].group.clone()).collect();
        g.sort();
        g.dedup();
        g
    };
    for pair in found.proposals.into_iter().filter_map(|p| as_pair(p, protons)) {
        let (a, b) = (groups(&pair.a), groups(&pair.b));
        let key = if a <= b { (a, b) } else { (b, a) };
        match pairs.get_mut(&key) {
            Some(known) if known.snr >= pair.snr => known.both |= pair.both,
            Some(known) => {
                let both = known.both || pair.both;
                *known = Pair { both, ..pair };
            }
            None => {
                pairs.insert(key, pair);
            }
        }
    }
    let pairs: Vec<Pair> = pairs.into_values().collect();
    // Height per proton pair, so that methyl groups do not outshine everything.
    let weight = |p: &Pair| {
        let n = |i: usize| f64::from(protons[i].hydrogens.unwrap_or(1).max(1));
        p.snr / (n(p.a[0]) * n(p.b[0]))
    };
    let sp3 = |list: &[usize]| list.iter().all(|i| protons[*i].hybrid == Some(Hybrid::Sp3));
    // Impossible whichever of the possible protons it is.
    let impossible: Vec<Option<Text>> = pairs
        .iter()
        .map(|p| {
            let why = |(x, y): (&usize, &usize)| {
                let (x, y) = (&protons[*x], &protons[*y]);
                never_neighbours(x, y).or_else(|| [x, y].into_iter().find_map(|q| unsplit(q, is_singlet)))
            };
            let mut reasons: Vec<Option<Text>> = p.a.iter().zip(&p.b).map(why).collect();
            let every = reasons.iter().all(Option::is_some);
            reasons.swap_remove(0).filter(|_| every)
        })
        .collect();
    let possible = || pairs.iter().zip(&impossible).filter(|(_, why)| why.is_none()).map(|(p, _)| p);
    let strongest = possible().map(weight).fold(0.0, f64::max);
    // Whether it is the strongest coupling one of the two sides has.
    let leads = |p: &Pair| {
        [groups(&p.a), groups(&p.b)].iter().any(|g| {
            let of_side = possible().filter(|r| groups(&r.a) == *g || groups(&r.b) == *g);
            of_side.map(weight).fold(0.0, f64::max) <= weight(p)
        })
    };
    // The other side of a pair, if one of its sides is this signal and no other.
    let other = |r: &Pair, group: &[String]| -> Option<Vec<usize>> {
        if groups(&r.a) == group {
            Some(r.b.clone())
        } else if groups(&r.b) == group {
            Some(r.a.clone())
        } else {
            None
        }
    };
    let reason = |k: usize, p: &Pair| -> Option<Text> {
        if let Some(why) = &impossible[k] {
            return Some(why.clone());
        }
        let stronger = || {
            pairs
                .iter()
                .enumerate()
                .filter(|(i, r)| *i != k && impossible[*i].is_none() && weight(r) > weight(p))
                .map(|r| r.1)
        };
        let (a, b) = (groups(&p.a), groups(&p.b));
        // More partners than the atom has room for: the weakest ones couple over more bonds.
        for (own, group, partner) in [(&p.a, &a, &p.b), (&p.b, &b, &p.a)] {
            let q = &protons[own[0]];
            // several carbons with the same proton shift have room for as many more
            let space: usize = group
                .iter()
                .filter_map(|g| own.iter().find(|i| protons[**i].group == *g))
                .map(|i| room(&protons[*i], &protons[partner[0]]))
                .sum();
            let only_saturated = q.hybrid == Some(Hybrid::Sp2) && sp3(partner);
            // a pair of one of these carbons alone takes a place as well
            let part = |list: &[usize]| groups(list).iter().all(|g| group.contains(g));
            let opposite = |r: &Pair| {
                if part(&r.a) {
                    Some(r.b.clone())
                } else if part(&r.b) {
                    Some(r.a.clone())
                } else {
                    None
                }
            };
            let rivals = stronger().filter_map(opposite).filter(|o| !only_saturated || sp3(o)).count();
            // Across a double bond with a CH3 or CH2 on its other end the coupling over four bonds can be as strong as that over
            // three. With more partners of like strength than places none of them is sure.
            if only_saturated && rivals < space {
                let alike = possible().filter(|r| !std::ptr::eq(*r, p) && weight(r) > 0.33 * weight(p));
                if alike.filter_map(opposite).filter(|o| sp3(o)).count() >= space {
                    return Some(text!(
                        "the carbon with the proton at {} has several partners of like strength but room for fewer: one couples over four bonds",
                        "der Kohlenstoff mit dem Proton bei {} hat mehrere ähnlich starke Partner, aber weniger Plätze: Einer koppelt über vier Bindungen"; ppm(q.ppm)
                    ));
                }
            }
            if rivals >= space {
                return Some(text!(
                    "the carbon with the proton at {} already has as many stronger partners as it has room for",
                    "der Kohlenstoff mit dem Proton bei {} hat schon so viele stärkere Partner, wie Platz haben"; ppm(q.ppm)
                ));
            }
        }
        // A methyl group on a double bond couples allylically; only a clear doublet shows a proton beside it.
        let allylic = |x: usize, y: usize| {
            let (m, v) = (&protons[x], &protons[y]);
            let kind = m.hydrogens == Some(3) && (1.5..2.6).contains(&m.ppm) && v.hybrid == Some(Hybrid::Sp2);
            kind && (p.a.len() > 1 || is_singlet(m.ppm) != Some(false))
        };
        if allylic(p.a[0], p.b[0]) || allylic(p.b[0], p.a[0]) {
            return Some(text!(
                "a methyl group on a double bond: may be allylic coupling",
                "eine Methylgruppe an einer Doppelbindung: kann eine allylische Kopplung sein"
            ));
        }
        // Three protons are all neighbours of each other only in a three-membered ring.
        if a.len() == 1 && b.len() == 1 {
            let of_a: Vec<Vec<String>> = stronger().filter_map(|r| other(r, &a)).map(|o| groups(&o)).collect();
            if stronger().filter_map(|r| other(r, &b)).any(|o| of_a.contains(&groups(&o))) {
                return Some(text!(
                    "both protons couple more strongly with a third one between them: coupling over more bonds",
                    "beide Protonen koppeln stärker mit einem dritten dazwischen: Kopplung über mehr Bindungen"
                ));
            }
        }
        if p.foot {
            return Some(text!("beside a much stronger peak", "neben einem viel stärkeren Signal"));
        }
        if !p.both {
            return Some(if p.missing {
                text!("only on one side of the diagonal", "nur auf einer Seite der Diagonale")
            } else {
                text!(
                    "the other side of the diagonal is buried in noise",
                    "die andere Seite der Diagonale liegt im Rauschen"
                )
            });
        }
        // Between two CH at double bonds or in a ring the coupling over four bonds reaches a third of that over three.
        let unsaturated = |list: &[usize]| list.iter().all(|i| protons[*i].hybrid == Some(Hybrid::Sp2));
        if unsaturated(&p.a) && unsaturated(&p.b) {
            let of_side = |g: &[String]| possible().filter(|r| other(r, g).is_some()).map(weight).fold(0.0, f64::max);
            if weight(p) < 0.4 * of_side(&a).max(of_side(&b)) {
                return Some(text!(
                    "much weaker than another coupling of these protons: may be one over four bonds",
                    "viel schwächer als eine andere Kopplung dieser Protonen: kann eine über vier Bindungen sein"
                ));
            }
        }
        if weight(p) < if leads(p) { 0.08 } else { 0.12 } * strongest {
            return Some(text!(
                "much weaker than others: may be a coupling over four bonds",
                "viel schwächer als andere: kann eine Kopplung über vier Bindungen sein"
            ));
        }
        None
    };
    let list = pairs
        .iter()
        .enumerate()
        .map(|(k, p)| {
            let atoms = |list: &[usize]| {
                // all atoms that share these signals
                let g = groups(list);
                sorted(protons.iter().filter(|q| g.contains(&q.group)).map(|q| q.atom.clone()).collect())
            };
            // Of the peak that is kept. The other side of the diagonal may be higher where it lies in a streak of noise.
            let snr = p.peak.snr;
            let (status, basis) = match reason(k, p) {
                Some(why) => (
                    LinkStatus::Held,
                    Text::new(format!("{snr:.0} × noise; {}", why.en), format!("{snr:.0} × Rauschen; {}", why.de)),
                ),
                None if symmetrised => (
                    LinkStatus::Used,
                    text!("{:.0} × noise; the spectrum was symmetrised", "{:.0} × Rauschen; das Spektrum wurde symmetrisiert"; snr),
                ),
                None => (
                    LinkStatus::Used,
                    text!("{:.0} × noise, on both sides of the diagonal", "{:.0} × Rauschen, auf beiden Seiten der Diagonale"; snr),
                ),
            };
            Proposed { kind: LinkKind::Cosy, a: atoms(&p.a), b: atoms(&p.b), status, basis, peak: p.peak.clone() }
        })
        .filter(|p| p.a != p.b)
        .collect();
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proton(ppm: f64, hydrogens: u8, hybrid: Hybrid) -> Proton {
        Proton {
            atom: Id::new(Kind::Atom, (ppm * 100.0) as u64),
            ppm,
            hydrogens: Some(hydrogens),
            hybrid: Some(hybrid),
            group: format!("{ppm}"),
        }
    }

    #[test]
    fn some_protons_are_never_neighbours() {
        let methyl = |ppm| proton(ppm, 3, Hybrid::Sp3);
        let (ch2, vinyl) = (proton(2.1, 2, Hybrid::Sp3), proton(5.1, 1, Hybrid::Sp2));
        assert!(never_neighbours(&methyl(0.9), &methyl(1.1)).is_some());
        assert!(never_neighbours(&proton(4.8, 2, Hybrid::Sp2), &ch2).is_some());
        // CH3-C(=C)-CH2 but not CH3-CH2
        assert!(never_neighbours(&methyl(1.65), &ch2).is_some());
        assert!(never_neighbours(&methyl(0.95), &ch2).is_none());
        assert!(never_neighbours(&vinyl, &ch2).is_none());
        assert!(never_neighbours(&proton(4.8, 2, Hybrid::Sp2), &vinyl).is_none());
    }

    #[test]
    fn an_atom_has_room_for_so_many_neighbours() {
        let (vinyl, ch2) = (proton(5.1, 1, Hybrid::Sp2), proton(2.1, 2, Hybrid::Sp3));
        assert_eq!(room(&proton(0.9, 3, Hybrid::Sp3), &ch2), 1);
        assert_eq!((room(&ch2, &vinyl), room(&vinyl, &ch2), room(&vinyl, &vinyl)), (2, 1, 2));
        assert_eq!(room(&proton(3.5, 1, Hybrid::Sp3), &ch2), 3);
        // CH or C, but it has a proton signal
        assert_eq!(room(&Proton { hydrogens: None, ..proton(5.2, 1, Hybrid::Sp2) }, &ch2), 1);
    }

    #[test]
    fn a_singlet_with_neighbours_couples_over_more_bonds() {
        let methyl = proton(1.65, 3, Hybrid::Sp3);
        assert!(unsplit(&methyl, &|_| Some(true)).is_some());
        assert!(unsplit(&methyl, &|_| Some(false)).is_none());
        // nothing can be said where the line is not clear, and a saturated CH may couple weakly with each neighbour
        assert!(unsplit(&methyl, &|_| None).is_none());
        assert!(unsplit(&proton(3.5, 1, Hybrid::Sp3), &|_| Some(true)).is_none());
    }
}

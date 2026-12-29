//! What an AI wants to change of a person's decisions, in words that person can answer: the thing by its shifts, what it
//! is now and what it would be. Ids and labels are for tables and programs.

use crate::output::signals::reach;
use crate::scale::in_words;
use desk_core::exec::kind_name;
use desk_core::model::{
    Altered, Atom, Choice, ConclusionKind, Entity, FragmentUse, Hybrid, Id, Link, LinkKind, LinkStatus, PeakRole,
    Sample, SearchSettings, Spectrum, Verdict,
};
use desk_core::state::{Change, State};
use desk_core::text;
use desk_core::text::Text;

/// More than this nobody reads before pressing a button; the rest is counted.
pub const MOST: usize = 6;

/// The atom as the list of atoms names it: by its shift, or by its label if it has none.
fn atom(state: &State, id: &Id) -> String {
    state.get::<Atom>(id).map_or_else(|| "?".into(), |a| a.shift.map_or_else(|| a.label.clone(), |s| format!("{s:.2}")))
}

/// The protons of an atom by their shifts, or the atom itself.
fn protons(state: &State, id: &Id) -> String {
    let shifts = state.get::<Atom>(id).map(|a| a.proton_shifts.clone()).unwrap_or_default();
    if shifts.is_empty() {
        return atom(state, id);
    }
    shifts.iter().map(|s| format!("{s:.2}")).collect::<Vec<_>>().join(", ")
}

fn ends(state: &State, link: &Link) -> String {
    let all = |ids: &[Id], name: fn(&State, &Id) -> String| {
        ids.iter().map(|id| name(state, id)).collect::<Vec<_>>().join(" | ")
    };
    let first = if link.kind == LinkKind::Cosy { protons } else { atom };
    format!("{} / {}", all(&link.a, first), all(&link.b, protons))
}

fn what(state: &State, entity: &Entity) -> Text {
    match entity {
        Entity::Link(l) => {
            let kind = match l.kind {
                LinkKind::OneBond => "HSQC",
                LinkKind::Hmbc => "HMBC",
                LinkKind::Cosy => "COSY",
            };
            Text::same(format!("{kind} {}", ends(state, l)))
        }
        Entity::Atom(a) => match a.shift {
            Some(shift) => text!("{} at {shift:.2} ppm", "{} bei {shift:.2} ppm"; a.element),
            None => Text::same(a.label.clone()),
        },
        Entity::Bond(b) => {
            let (one, other) = (atom(state, &b.a), atom(state, &b.b));
            text!("bond {one} – {other}", "Bindung {one} – {other}")
        }
        Entity::Peak(p) => {
            let of = state.get::<Spectrum>(&p.spectrum);
            let spectrum = of.map_or("", |s| kind_name(s.kind));
            let at = in_words(of.map_or(&[], |s| &s.axes), &p.at);
            text!("signal at {at}, {spectrum}", "Signal bei {at}, {spectrum}")
        }
        Entity::Range(r) => text!("integral {:.2}–{:.2} ppm", "Integral {:.2}–{:.2} ppm"; r.from, r.to),
        Entity::Rule(r) => {
            let atoms = r.atoms.iter().map(|id| atom(state, id)).collect::<Vec<_>>().join(", ");
            text!("rule about the neighbours of {atoms}", "Regel zu den Nachbarn von {atoms}")
        }
        Entity::Fragment(f) => text!("fragment “{}”", "Fragment „{}“"; f.name),
        Entity::Outcome(_) => text!("conclusion", "Schluss"),
        Entity::Judgement(j) => text!("candidate {}", "Kandidat {}"; j.smiles),
        Entity::Spectrum(s) => text!("spectrum {}", "Spektrum {}"; s.label),
        Entity::Note(n) => {
            let words: String = n.text.chars().take(60).collect();
            text!("note “{words}”", "Notiz „{words}“")
        }
        _ => text!("an entry", "ein Eintrag"),
    }
}

/// `CH2`, or `CH or CH2` while it is open.
fn hydrogens(element: &str, choice: &Choice<u8>) -> Text {
    let names: Vec<String> = choice
        .allowed
        .iter()
        .map(|h| match h {
            0 => element.to_owned(),
            1 => format!("{element}H"),
            n => format!("{element}H{n}"),
        })
        .collect();
    Text::new(names.join(" or "), names.join(" oder "))
}

fn hybrid(choice: &Choice<Hybrid>) -> Text {
    let names: Vec<&str> = choice
        .allowed
        .iter()
        .map(|h| match h {
            Hybrid::Sp => "sp",
            Hybrid::Sp2 => "sp2",
            Hybrid::Sp3 => "sp3",
        })
        .collect();
    Text::new(names.join(" or "), names.join(" oder "))
}

/// What an entry says at present.
fn says(entity: &Entity) -> Text {
    match entity {
        Entity::Link(l) => {
            let status = match l.status {
                LinkStatus::Used => text!("used", "verwendet"),
                LinkStatus::Held => text!("held back", "zurückgehalten"),
                LinkStatus::Rejected => text!("rejected", "verworfen"),
            };
            match l.reach {
                Some(_) => {
                    let [_, most] = reach(l);
                    let (en, de) = (status.en, status.de);
                    text!("{en}, up to {most} bonds", "{de}, bis zu {most} Bindungen")
                }
                None => status,
            }
        }
        Entity::Atom(a) => {
            let (h, s) = (hydrogens(&a.element, &a.hydrogens), hybrid(&a.hybrid));
            Text::new(format!("{}, {}", h.en, s.en), format!("{}, {}", h.de, s.de))
        }
        Entity::Bond(_) => text!("fixed", "festgelegt"),
        Entity::Peak(p) => match p.role {
            PeakRole::Signal => text!("signal of the substance", "Signal der Substanz"),
            PeakRole::Solvent => text!("solvent", "Lösungsmittel"),
            PeakRole::Impurity => text!("impurity", "Verunreinigung"),
            PeakRole::Artefact => text!("artefact", "Artefakt"),
            PeakRole::Unsure => text!("unsure", "unsicher"),
        },
        Entity::Range(r) => r.protons.map_or_else(
            || text!("without a number of protons", "ohne Protonenzahl"),
            |n| Text::same(format!("{n} H")),
        ),
        Entity::Rule(_) => text!("demanded", "verlangt"),
        Entity::Fragment(f) => match f.mode {
            FragmentUse::Required => text!("has to be contained", "muss enthalten sein"),
            FragmentUse::Forbidden => text!("must not be contained", "darf nicht enthalten sein"),
            FragmentUse::Off => text!("drawn only", "nur gezeichnet"),
        },
        Entity::Outcome(c) if c.withdrawn => text!("withdrawn", "zurückgezogen"),
        Entity::Outcome(c) => match (c.kind, &c.smiles) {
            (ConclusionKind::Proposal, Some(smiles)) => text!("proposes {smiles}", "schlägt {smiles} vor"),
            (ConclusionKind::Undecided, _) => text!("undecided", "unentschieden"),
            _ => text!("stands", "gilt"),
        },
        Entity::Judgement(j) => match j.verdict {
            Verdict::Favoured => text!("favoured", "bevorzugt"),
            Verdict::Rejected => text!("rejected", "verworfen"),
        },
        Entity::Spectrum(s) => Text::same(kind_name(s.kind)),
        _ => text!("as you left it", "wie Du es gesetzt hast"),
    }
}

fn altered(what: Text, before: Text, after: Text) -> Altered {
    Altered { what, before, after }
}

fn in_atom(state: &State, before: &Atom, after: &Atom) -> Vec<Altered> {
    let what = || what(state, &Entity::Atom(before.clone()));
    let mut list = Vec::new();
    if before.hydrogens.allowed != after.hydrogens.allowed {
        let (old, new) = (hydrogens(&before.element, &before.hydrogens), hydrogens(&after.element, &after.hydrogens));
        list.push(altered(what(), old, new));
    }
    if before.hybrid.allowed != after.hybrid.allowed {
        list.push(altered(what(), hybrid(&before.hybrid), hybrid(&after.hybrid)));
    }
    let shift = |s: Option<f64>| {
        s.map_or_else(|| text!("no shift", "keine Verschiebung"), |s| Text::same(format!("{s:.2} ppm")))
    };
    if before.shift != after.shift {
        list.push(altered(what(), shift(before.shift), shift(after.shift)));
    }
    if before.charge != after.charge {
        let charge = |c: i8| text!("charge {c:+}", "Ladung {c:+}");
        list.push(altered(what(), charge(before.charge), charge(after.charge)));
    }
    list
}

fn in_sample(before: &Sample, after: &Sample) -> Vec<Altered> {
    let or_unknown = |s: &str| if s.is_empty() { text!("unknown", "unbekannt") } else { Text::same(s) };
    let mut list = Vec::new();
    if before.formula != after.formula {
        let what = text!("molecular formula", "Summenformel");
        list.push(altered(what, or_unknown(&before.formula), or_unknown(&after.formula)));
    }
    if before.charge != after.charge {
        let what = text!("charge", "Ladung");
        list.push(altered(what, Text::same(format!("{:+}", before.charge)), Text::same(format!("{:+}", after.charge))));
    }
    if before.solvent != after.solvent {
        let name = |s: &Option<String>| or_unknown(s.as_deref().unwrap_or(""));
        list.push(altered(text!("solvent", "Lösungsmittel"), name(&before.solvent), name(&after.solvent)));
    }
    if before.exact_mass != after.exact_mass {
        let mass = |m: &Option<desk_core::model::ExactMass>| {
            or_unknown(&m.as_ref().map(|m| format!("{} {:.4}", m.ion, m.mz)).unwrap_or_default())
        };
        list.push(altered(text!("exact mass", "exakte Masse"), mass(&before.exact_mass), mass(&after.exact_mass)));
    }
    list
}

fn in_search(before: &SearchSettings, after: &SearchSettings) -> Vec<Altered> {
    let number = |n: u32| Text::same(n.to_string());
    let rings = |list: &[u8]| {
        if list.is_empty() {
            text!("none", "keine")
        } else {
            Text::same(list.iter().map(u8::to_string).collect::<Vec<_>>().join(", "))
        }
    };
    let on = |on: bool| if on { text!("on", "an") } else { text!("off", "aus") };
    let all = [
        (
            before.long_range != after.long_range,
            text!("correlations that may reach further", "Korrelationen, die weiter reichen dürfen"),
            number(before.long_range.into()),
            number(after.long_range.into()),
        ),
        (
            before.forbidden_rings != after.forbidden_rings,
            text!("forbidden ring sizes", "verbotene Ringgrößen"),
            rings(&before.forbidden_rings),
            rings(&after.forbidden_rings),
        ),
        (
            before.bredt != after.bredt,
            text!("no double bonds at bridgeheads", "keine Doppelbindungen an Brückenköpfen"),
            on(before.bredt),
            on(after.bredt),
        ),
        (
            before.time_limit_s != after.time_limit_s,
            text!("time limit in seconds", "Zeitgrenze in Sekunden"),
            number(before.time_limit_s),
            number(after.time_limit_s),
        ),
        (
            before.max_solutions != after.max_solutions,
            text!("most solutions", "Höchstzahl der Lösungen"),
            number(before.max_solutions),
            number(after.max_solutions),
        ),
        (
            before.engine != after.engine,
            text!("engine", "Engine"),
            Text::same(before.engine.clone()),
            Text::same(after.engine.clone()),
        ),
    ];
    all.into_iter().filter(|(differs, ..)| *differs).map(|(_, what, old, new)| altered(what, old, new)).collect()
}

/// The entry that already speaks about the same two atoms, if somebody wants to add another one beside it.
fn present<'a>(state: &'a State, new: &Link) -> Option<&'a Link> {
    let same = |a: &[Id], b: &[Id]| a.iter().any(|id| b.contains(id));
    state.all::<Link>().find(|l| l.id != new.id && l.kind == new.kind && same(&l.a, &new.a) && same(&l.b, &new.b))
}

/// Something else than what is told in detail, such as the protons of an atom or a line of the input.
fn or_changed(list: Vec<Altered>, differs: bool, what: impl FnOnce() -> Text) -> Vec<Altered> {
    if !list.is_empty() || !differs {
        return list;
    }
    let as_left = text!("as you left it", "wie Du es gesetzt hast");
    vec![altered(what(), as_left, text!("changed", "geändert"))]
}

fn one(state: &State, change: &Change) -> Vec<Altered> {
    match (change.before.as_deref(), change.after.as_deref()) {
        (Some(before), None) => vec![altered(what(state, before), says(before), text!("removed", "gelöscht"))],
        (None, Some(after)) => {
            let before = match after {
                Entity::Link(l) => present(state, l).map(|l| says(&Entity::Link(l.clone()))),
                _ => None,
            };
            let before = before.unwrap_or_else(|| text!("not there", "nicht vorhanden"));
            vec![altered(what(state, after), before, says(after))]
        }
        (Some(old @ Entity::Atom(before)), Some(Entity::Atom(after))) => {
            // Numbers and origin follow from other changes; nobody decided them.
            let same = Atom { label: before.label.clone(), origin: before.origin.clone(), ..after.clone() };
            or_changed(in_atom(state, before, after), same != *before, || what(state, old))
        }
        (Some(Entity::Sample(before)), Some(Entity::Sample(after))) => in_sample(before, after),
        (Some(Entity::Search(before)), Some(Entity::Search(after))) => {
            or_changed(in_search(before, after), before != after, || {
                text!("settings of the search", "Einstellungen der Suche")
            })
        }
        (Some(before @ Entity::Link(old)), Some(after @ Entity::Link(new))) => {
            let mut now = says(after);
            if (&old.a, &old.b) != (&new.a, &new.b) {
                let ends = ends(state, new);
                now = Text::new(format!("{}, {ends}", now.en), format!("{}, {ends}", now.de));
            }
            vec![altered(what(state, before), says(before), now)]
        }
        (Some(before), Some(after)) => {
            let (old, new) = (says(before), says(after));
            let told = if old == new { Vec::new() } else { vec![altered(what(state, before), old, new)] };
            or_changed(told, true, || what(state, before))
        }
        (None, None) => Vec::new(),
    }
}

/// The changes in words, and how many more there are.
pub fn changes(state: &State, refused: &[Change]) -> (Vec<Altered>, u32) {
    let mut all: Vec<Altered> = refused.iter().flat_map(|c| one(state, c)).collect();
    let more = all.len().saturating_sub(MOST);
    all.truncate(MOST);
    (all, u32::try_from(more).unwrap_or(u32::MAX))
}

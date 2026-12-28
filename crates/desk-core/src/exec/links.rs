//! Correlations between atoms.

use super::{Context, Done, Refusal, Result, find};
use crate::model::{Atom, Id, Kind, Link, LinkKind, LinkStatus};
use crate::state::Transaction;
use crate::text;
use crate::text::Text;

fn check(tx: &Transaction<'_>, kind: LinkKind, a: &[Id], b: &[Id], reach: Option<[u8; 2]>) -> Result<()> {
    if a.is_empty() || b.is_empty() {
        return Err(Refusal::invalid(text!(
            "A correlation needs at least one atom on each side.",
            "Eine Korrelation braucht auf jeder Seite mindestens ein Atom."
        )));
    }
    for id in a {
        find::<Atom>(tx, id)?;
    }
    let carriers: &[&[Id]] = if kind == LinkKind::Cosy { &[a, b] } else { &[b] };
    for id in carriers.iter().copied().flatten() {
        let atom = find::<Atom>(tx, id)?;
        if atom.hydrogens.allowed == [0] {
            return Err(Refusal::invalid(text!(
                "{} has no hydrogen, so no proton of it can take part in a correlation.",
                "{} trägt keinen Wasserstoff, also kann kein Proton davon an einer Korrelation beteiligt sein.";
                atom.label
            )));
        }
    }
    if a.len() == 1 && a == b && kind != LinkKind::OneBond {
        return Err(Refusal::invalid(text!(
            "A correlation between an atom and its own proton says nothing about the neighbours.",
            "Eine Korrelation eines Atoms mit seinem eigenen Proton sagt nichts über die Nachbarn."
        )));
    }
    if let Some([from, to]) = reach {
        let least = if kind == LinkKind::Cosy { 3 } else { 2 };
        if kind == LinkKind::OneBond || from < least || to < from || to > 9 {
            return Err(Refusal::invalid(text!(
                "{} to {} bonds is not possible for this kind of correlation (at least {}).",
                "{} bis {} Bindungen sind für diese Art Korrelation nicht möglich (mindestens {}).";
                from, to, least
            )));
        }
    }
    Ok(())
}

pub fn kind_name(kind: LinkKind) -> &'static str {
    match kind {
        LinkKind::OneBond => "HSQC",
        LinkKind::Hmbc => "HMBC",
        LinkKind::Cosy => "COSY",
    }
}

pub fn status_name(status: LinkStatus) -> Text {
    match status {
        LinkStatus::Used => text!("used", "verwendet"),
        LinkStatus::Held => text!("held back", "zurückgehalten"),
        LinkStatus::Rejected => text!("rejected", "verworfen"),
    }
}

/// `HMBC C5 – H-C7`
pub fn describe(tx: &Transaction<'_>, link: &Link) -> Text {
    let side = |ids: &[Id], proton: bool| {
        let names: Vec<String> = ids
            .iter()
            .map(|id| tx.get::<Atom>(id).map_or_else(|| id.to_string(), |a| a.label.clone()))
            .map(|l| if proton { format!("H-{l}") } else { l })
            .collect();
        names.join("/")
    };
    let line =
        format!("{} {} – {}", kind_name(link.kind), side(&link.a, link.kind == LinkKind::Cosy), side(&link.b, true));
    Text::new(line.clone(), line)
}

pub fn add(
    tx: &mut Transaction<'_>,
    cx: &Context<'_>,
    kind: LinkKind,
    a: &[Id],
    b: &[Id],
    status: LinkStatus,
    reach: Option<[u8; 2]>,
) -> Result {
    check(tx, kind, a, b, reach)?;
    let link = Link {
        id: tx.new_id(Kind::Link),
        kind,
        peak: None,
        a: a.to_vec(),
        b: b.to_vec(),
        status,
        reach: reach.filter(|r| *r != kind.usual_reach()),
        basis: Text::same(cx.why.trim()),
        origin: cx.origin(),
    };
    let id = link.id.clone();
    let line = describe(tx, &link).en;
    let status = status_name(status);
    tx.put(link);
    Ok(Done::with(
        Text::new(format!("Added {line}, {}", status.en), format!("{line} hinzugefügt, {}", status.de)),
        vec![id],
    ))
}

pub fn set(
    tx: &mut Transaction<'_>,
    cx: &Context<'_>,
    ids: &[Id],
    status: Option<LinkStatus>,
    a: &Option<Vec<Id>>,
    b: &Option<Vec<Id>>,
    reach: Option<[u8; 2]>,
) -> Result {
    if ids.is_empty() {
        return Err(Refusal::invalid(text!("No correlation was named.", "Es wurde keine Korrelation genannt.")));
    }
    if ids.len() > 1 && (a.is_some() || b.is_some()) {
        return Err(Refusal::invalid(text!(
            "The atoms of a correlation can only be changed one at a time.",
            "Die Atome lassen sich nur für eine Korrelation auf einmal ändern."
        )));
    }
    let mut lines = Vec::new();
    for id in ids {
        let mut link = find::<Link>(tx, id)?;
        if let Some(a) = a {
            link.a.clone_from(a);
        }
        if let Some(b) = b {
            link.b.clone_from(b);
        }
        if let Some(wanted) = reach {
            link.reach = (wanted != link.kind.usual_reach()).then_some(wanted);
        }
        check(tx, link.kind, &link.a, &link.b, link.reach)?;
        if let Some(status) = status {
            link.status = status;
        }
        link.basis = Text::same(cx.why.trim());
        link.origin = cx.origin();
        lines.push(describe(tx, &link).en);
        tx.put(link);
    }
    let what = super::list(&lines);
    Ok(Done::new(match status {
        Some(status) => {
            let s = status_name(status);
            Text::new(format!("{}: {}", what.en, s.en), format!("{}: {}", what.de, s.de))
        }
        None => Text::new(format!("Changed {}", what.en), format!("{} geändert", what.de)),
    }))
}

/// The link after an entity it mentions was removed, or `None` if nothing sensible is left.
pub fn without(tx: &Transaction<'_>, link: &Id, gone: &Id) -> Option<Link> {
    let mut link = tx.get::<Link>(link)?.clone();
    if link.peak.as_ref() == Some(gone) {
        return None;
    }
    link.a.retain(|i| i != gone);
    link.b.retain(|i| i != gone);
    (!link.a.is_empty() && !link.b.is_empty()).then_some(link)
}

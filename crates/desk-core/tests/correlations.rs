//! Changing a correlation: what the record says, and what becomes of the reason.
#![allow(clippy::unwrap_used)]

use desk_core::command::Command;
use desk_core::desk::Desk;
use desk_core::exec::Done;
use desk_core::model::{Actor, Hybrid, Id, Kind, Link, LinkKind, LinkStatus, Origin};
use desk_core::store::Store;
use desk_core::text::Text;

/// Two carbons and a correlation the app proposed and held back.
fn proposed() -> (Desk, Id) {
    let mut desk = Desk::new(Store::in_memory().unwrap(), Box::new(|| "2026-12-28T12:00:00Z".into())).unwrap();
    let mut atom = |hydrogens| {
        let add = Command::AtomsAdd {
            element: "C".into(),
            shift: None,
            hydrogens: vec![hydrogens],
            hybrid: vec![Hybrid::Sp3],
            proton_shifts: vec![],
            peak: None,
        };
        desk.run(&Actor::Human, add, None).unwrap().created.remove(0)
    };
    let (a, b) = (atom(0), atom(3));
    let record = Command::AppRecord { what: "proposal".into() };
    let link = desk
        .record(&Actor::App, record, None, |tx| {
            let id = tx.new_id(Kind::Link);
            tx.put(Link {
                id: id.clone(),
                kind: LinkKind::Hmbc,
                peak: None,
                a: vec![a],
                b: vec![b],
                status: LinkStatus::Held,
                reach: None,
                basis: Text::new("269 × noise, 27 %: may span four bonds", "269 × Rauschen, 27 %: kann weiter reichen"),
                origin: Origin::computed("proposal", "HMBC"),
            });
            Ok(Done::with(Text::same("proposed"), vec![id]))
        })
        .unwrap()
        .created
        .remove(0);
    (desk, link)
}

fn set(desk: &mut Desk, link: &Id, status: Option<LinkStatus>, reach: Option<[u8; 2]>, why: &str) -> (Text, Text) {
    let command = Command::LinksSet { links: vec![link.clone()], status, a: None, b: None, reach };
    let said = desk.run(&Actor::Human, command, (!why.is_empty()).then(|| why.into())).unwrap().text;
    (said, desk.state().get::<Link>(link).unwrap().basis.clone())
}

#[test]
fn what_was_measured_stays_until_somebody_gives_another_reason() {
    let (mut desk, link) = proposed();
    let (_, basis) = set(&mut desk, &link, Some(LinkStatus::Used), None, "");
    assert_eq!(basis.en, "269 × noise, 27 %: may span four bonds");
    let (_, basis) = set(&mut desk, &link, Some(LinkStatus::Rejected), None, "noise");
    assert_eq!(basis, Text::same("noise"));
    // A longer reach leaves the reason for the status; the opposite status has lost it.
    let (_, basis) = set(&mut desk, &link, None, Some([2, 4]), "");
    assert_eq!(basis, Text::same("noise"));
    let (_, basis) = set(&mut desk, &link, Some(LinkStatus::Used), None, "");
    assert!(basis.is_empty(), "{basis:?}");
}

#[test]
fn the_record_says_what_was_changed() {
    let (mut desk, link) = proposed();
    let (said, _) = set(&mut desk, &link, Some(LinkStatus::Used), None, "");
    assert_eq!((said.en.as_str(), said.de.as_str()), ("HMBC C1 – H-C2: used", "HMBC C1 – H-C2: verwendet"));
    let (said, _) = set(&mut desk, &link, None, Some([2, 4]), "");
    assert_eq!(said.en, "HMBC C1 – H-C2: may span 2 to 4 bonds");
    let (said, _) = set(&mut desk, &link, Some(LinkStatus::Held), Some([4, 4]), "");
    assert_eq!(said.de, "HMBC C1 – H-C2: zurückgehalten, geht über 4 Bindungen");
}

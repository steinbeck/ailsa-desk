//! The record is read by people: one is written as one.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desk_core::command::Command;
use desk_core::desk::Desk;
use desk_core::model::Actor;
use desk_core::store::Store;

#[test]
fn one_correlation_is_not_written_like_several() {
    let mut desk = Desk::new(Store::in_memory().unwrap(), Box::new(|| "2026-01-01T00:00:00Z".into())).unwrap();
    let mut said = |n: u8| {
        let command = Command::SearchSet {
            engine: None,
            time_limit_s: None,
            max_solutions: None,
            long_range: Some(n),
            forbidden_rings: None,
            bredt: None,
            max_combinations: None,
            extra_lsd: None,
        };
        let text = desk.run(&Actor::Human, command, None).unwrap().text;
        (text.en, text.de)
    };
    let (one, two) = (said(1), said(2));
    assert!(one.0.contains("1 correlation may"), "{one:?}");
    assert!(one.1.contains("1 Korrelation darf"), "{one:?}");
    assert!(two.0.contains("2 correlations may"), "{two:?}");
    assert!(two.1.contains("2 Korrelationen dürfen"), "{two:?}");
}

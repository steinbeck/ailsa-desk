//! Which entities point to which others.

use crate::model::{AtomSet, Entity, Id};

/// All ids an entity mentions, except its own.
pub fn references(entity: &Entity) -> Vec<&Id> {
    match entity {
        Entity::Project(_)
        | Entity::Sample(_)
        | Entity::Source(_)
        | Entity::Search(_)
        | Entity::Run(_)
        | Entity::Judgement(_)
        | Entity::AiRun(_)
        | Entity::Consent(_) => Vec::new(),
        Entity::Spectrum(s) => vec![&s.source],
        Entity::Peak(p) => vec![&p.spectrum],
        Entity::Range(r) => std::iter::once(&r.spectrum).chain(&r.atoms).collect(),
        Entity::Atom(a) => a.peak.iter().collect(),
        Entity::Link(l) => l.peak.iter().chain(&l.a).chain(&l.b).collect(),
        Entity::Bond(b) => vec![&b.a, &b.b],
        Entity::Rule(r) => {
            let mut ids: Vec<&Id> = r.atoms.iter().collect();
            if let AtomSet::Atoms { ids: of } = &r.of {
                ids.extend(of);
            }
            ids
        }
        Entity::Fragment(f) => f.atoms.iter().filter_map(|a| a.is.as_ref()).collect(),
        Entity::Ranking(k) => vec![&k.run],
        Entity::Outcome(o) => o.ranking.iter().chain(o.support.iter().chain(&o.open).flat_map(|s| &s.refs)).collect(),
        Entity::Review(v) => std::iter::once(&v.of).chain(v.findings.iter().flat_map(|s| &s.refs)).collect(),
        Entity::Note(n) => n.about.iter().collect(),
        Entity::Lookup(q) => q.conclusion.iter().collect(),
    }
}

/// True if removing `id` would leave a dangling pointer in `entity`.
///
/// Conclusions, reviews and lookups are statements about a moment; their references may point to things removed since.
pub fn refers_to(entity: &Entity, id: &Id) -> bool {
    !matches!(entity, Entity::Outcome(_) | Entity::Review(_) | Entity::Ranking(_) | Entity::Lookup(_))
        && references(entity).contains(&id)
}

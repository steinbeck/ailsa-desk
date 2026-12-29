//! Why nothing can be searched or found, in the words of a chemist. What an engine writes itself stays in the record of the run.

use crate::insight::{Culprit, culprit};
use case_engine::engine::Unable;
use case_engine::insight::{Obstacle, obstacles};
use case_engine::problem::{LinkKind, Statement};
use desk_core::model::{Atom, Id};
use desk_core::problem_of::Posed;
use desk_core::state::State;
use desk_core::text;
use desk_core::text::Text;

/// Why an engine cannot work on the problem at all.
pub fn unable(why: &Unable) -> Text {
    match why {
        Unable::TooManyAtoms { most, has } => text!(
            "This molecule is too large for the search: {has} atoms without the hydrogens, and it takes {most} at most.",
            "Dieses Molekül ist für die Suche zu groß: {has} Atome ohne die Wasserstoffe, und sie nimmt höchstens {most}."
        ),
        Unable::TooManyStatements { most, has } => text!(
            "These are more entries than LSD takes: they make {has} commands, and {most} are possible.",
            "Das sind mehr Einträge, als LSD annimmt: Sie ergeben {has} Befehle, möglich sind {most}."
        ),
        Unable::UnknownElement { element, bonds: None, label } => text!(
            "The search does not know the element {element} ({label}).",
            "Die Suche kennt das Element {element} nicht ({label})."
        ),
        Unable::UnknownElement { element, bonds: Some(n), label } => text!(
            "The search does not know {element} with {n} bonds ({label}).",
            "Die Suche kennt {element} mit {n} Bindungen nicht ({label})."
        ),
        Unable::WithoutDoubleBonds { bonds, label, .. } => text!(
            "{label} with {bonds} bonds can be searched only if it has double bonds, as in a sulfone or a nitro group. The reading with single bonds alone was left out.",
            "{label} mit {bonds} Bindungen lässt sich nur durchsuchen, wenn es Doppelbindungen hat, wie in einem Sulfon oder einer Nitrogruppe. Die Lesart mit lauter Einfachbindungen blieb weg."
        ),
        Unable::EqualAtoms { label } => text!(
            "An entry is about {label} and not about the other atoms of its kind. The search can keep them apart only if some atom carries a hydrogen.",
            "Ein Eintrag gilt für {label} und nicht für die anderen Atome seiner Art. Die Suche kann sie nur auseinanderhalten, wenn irgendein Atom einen Wasserstoff trägt."
        ),
        Unable::Charged => text!("Surge knows no charged atoms.", "Surge kennt keine geladenen Atome."),
        Unable::Other { text } => Text::same(text),
    }
}

/// What makes every structure impossible, as far as it shows without a search. Atoms and entries to look at come with it.
pub fn impossible(state: &State, posed: &Posed) -> Vec<(Text, Vec<Id>)> {
    let label = |i: usize| {
        let atom = posed.atoms.get(i).and_then(|id| state.get::<Atom>(id));
        atom.map_or_else(|| format!("#{}", i + 1), |a| a.label.clone())
    };
    let id = |i: usize| posed.atoms.get(i).cloned();
    let named = |s: &Statement| culprit(state, posed, s);
    let joined = |list: &[Culprit], of: fn(&Text) -> &String| {
        list.iter().map(|c| of(&c.text).as_str()).collect::<Vec<_>>().join(", ")
    };
    let mut list = Vec::new();
    for obstacle in obstacles(&posed.problem) {
        let (text, refs): (Text, Vec<Id>) = match &obstacle {
            // The app takes entries about an atom away together with it.
            Obstacle::UnknownAtom { .. } => continue,
            Obstacle::Valence { atom } => {
                let name = label(*atom);
                let text = text!(
                    "{name}: these hydrogens, this hybridisation and its number of bonds do not go together.",
                    "{name}: Diese Wasserstoffzahl, diese Hybridisierung und seine Bindungszahl passen nicht zusammen."
                );
                (text, id(*atom).into_iter().collect())
            }
            Obstacle::HydrogenBalance { least, most, needed } => {
                let (en, de) = if least == most {
                    (format!("The atoms carry {least} hydrogens"), format!("Die Atome tragen {least} Wasserstoffe"))
                } else {
                    (
                        format!("The atoms can carry {least} to {most} hydrogens"),
                        format!("Die Atome können {least} bis {most} Wasserstoffe tragen"),
                    )
                };
                let text = text!("{en}, the formula has {needed}.", "{de}, die Summenformel hat {needed}.");
                (text, vec![])
            }
            Obstacle::OddSp2 { atoms } => {
                let n = atoms.len();
                let text = text!(
                    "The number of sp² atoms is odd: {n}. Each double bond takes two of them.",
                    "Die Zahl der sp²-Atome ist ungerade: {n}. Jede Doppelbindung braucht zwei davon."
                );
                (text, atoms.iter().filter_map(|i| id(*i)).collect())
            }
            Obstacle::OddValences { .. } => {
                let text = text!(
                    "The bonds do not work out: one end is left over. An atom has a hydrogen too many or too few, or a wrong hybridisation.",
                    "Die Bindungen gehen nicht auf: Ein Ende bleibt übrig. Ein Atom hat einen Wasserstoff zu viel oder zu wenig, oder eine Hybridisierung stimmt nicht."
                );
                (text, vec![])
            }
            Obstacle::NotConnected { .. } => {
                let text = text!(
                    "The atoms have too few bonds for each other to hang together as one molecule. There are too many hydrogens or too many end groups.",
                    "Die Atome haben zu wenige Bindungen füreinander, um als ein Molekül zusammenzuhängen. Es sind zu viele Wasserstoffe oder zu viele Endgruppen."
                );
                (text, vec![])
            }
            Obstacle::TooManyNeighbours { atom, room, statements } => {
                let who: Vec<Culprit> = statements.iter().map(named).collect();
                let (name, en, de) = (label(*atom), joined(&who, |t| &t.en), joined(&who, |t| &t.de));
                let text = if *room == 1 {
                    text!(
                        "{name} has room for one neighbour, and these ask for more: {en}.",
                        "{name} hat Platz für einen Nachbarn, und diese verlangen mehr: {de}."
                    )
                } else {
                    text!(
                        "{name} has room for {room} neighbours, and these ask for more: {en}.",
                        "{name} hat Platz für {room} Nachbarn, und diese verlangen mehr: {de}."
                    )
                };
                (text, id(*atom).into_iter().chain(who.into_iter().filter_map(|c| c.id)).collect())
            }
            Obstacle::NoProton { link, atoms } => {
                let link = named(&Statement::Link { id: link.clone() });
                let names = atoms.iter().map(|i| label(*i)).collect::<Vec<_>>();
                let (en, de) = (names.join(" or "), names.join(" oder "));
                let (en_link, de_link) = (&link.text.en, &link.text.de);
                let text = text!(
                    "{en_link} is a correlation of a proton on {en}, and none is there.",
                    "{de_link} ist eine Korrelation eines Protons an {de}, und dort ist keines."
                );
                (text, link.id.into_iter().chain(atoms.iter().filter_map(|i| id(*i))).collect())
            }
            Obstacle::TooManyPartners { atom, kind, most, partners, links } => {
                let (name, n) = (label(*atom), partners.len());
                let kind = if *kind == LinkKind::Cosy { "COSY" } else { "HMBC" };
                let more = u32::try_from(n).unwrap_or(u32::MAX).saturating_sub(*most);
                let text = text!(
                    "{name} has {n} partners in {kind}; within the usual number of bonds there can be {most}. At least {more} of these correlations must reach further or be something else.",
                    "{name} hat {n} Partner im {kind}; in der üblichen Zahl von Bindungen kann es {most} geben. Mindestens {more} dieser Korrelationen reichen weiter oder sind etwas anderes."
                );
                (text, id(*atom).into_iter().chain(links.iter().map(|l| Id::from(l.as_str()))).collect())
            }
            Obstacle::NoCombination => {
                let text = text!(
                    "Among the open hydrogens and hybridisations there is no choice with which these atoms can be joined and every correlation has its proton.",
                    "Unter den offenen Wasserstoffzahlen und Hybridisierungen gibt es keine Wahl, mit der sich diese Atome verbinden lassen und jede Korrelation ihr Proton hat."
                );
                (text, vec![])
            }
        };
        list.push((text, refs));
    }
    list
}

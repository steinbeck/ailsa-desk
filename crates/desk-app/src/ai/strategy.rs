//! The instructions for the AI, as they are in `strategy/`.

use desk_core::text::Language;

const SOLVER: &str = include_str!("../../../../strategy/solver.md");
const REVIEWER: &str = include_str!("../../../../strategy/reviewer.md");

/// Instructions with the version that a run records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Strategy {
    pub version: String,
    pub text: String,
}

fn made(text: &str, language: Language) -> Strategy {
    let name = match language {
        Language::En => "English",
        Language::De => "German (address the user as \"Du\")",
    };
    let hash = desk_core::store::sha256_hex(text.as_bytes());
    Strategy { version: hash.chars().take(12).collect(), text: text.replace("{language}", name) }
}

pub fn solver(language: Language) -> Strategy {
    made(SOLVER, language)
}

pub fn reviewer(language: Language) -> Strategy {
    made(REVIEWER, language)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::tools::questions;
    use desk_core::command::Command;

    /// Words in back quotes that look like tools have to be tools.
    #[test]
    fn the_instructions_name_only_tools_that_exist() {
        let known =
            |name: &str| questions().any(|q| q == name) || Command::ALL.iter().any(|(n, _, s)| *n == name && s.ai);
        for text in [SOLVER, REVIEWER] {
            for word in text.split('`').skip(1).step_by(2).filter(|w| w.contains('.') || w.contains('_')) {
                let name = word.split([' ', ':']).next().unwrap_or(word);
                // Fields of a command stand in back quotes as well.
                assert!(known(name) || ["long_range", "forbidden_rings"].contains(&name), "{name}");
            }
            assert!(text.contains("{language}"));
        }
    }
}

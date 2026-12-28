//! Sentences the core writes itself, in the languages of the app.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    En,
    De,
}

/// A number with so many digits, rounded as by hand: a five goes up, whatever its binary form. 1.085 is 1.09 everywhere.
pub fn fixed(value: f64, digits: usize) -> String {
    let nudge = 1e-7f64.copysign(value);
    format!("{:.digits$}", value + nudge)
}

/// A shift as people write it: two digits, as in the literature.
pub fn ppm(value: f64) -> String {
    fixed(value, 2)
}

/// The same sentence in every language.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema, TS)]
pub struct Text {
    pub en: String,
    pub de: String,
}

impl Text {
    pub fn new(en: impl Into<String>, de: impl Into<String>) -> Self {
        Self { en: en.into(), de: de.into() }
    }

    /// What somebody wrote; it stays in the language it was written in.
    pub fn same(words: impl Into<String>) -> Self {
        let words = words.into();
        Self { en: words.clone(), de: words }
    }

    /// Somebody wrote it, as opposed to the sentences of the app, which differ between the languages.
    pub fn is_written(&self) -> bool {
        !self.en.is_empty() && self.en == self.de
    }

    pub fn is_empty(&self) -> bool {
        self.en.is_empty() && self.de.is_empty()
    }

    pub fn get(&self, language: Language) -> &str {
        match language {
            Language::En => &self.en,
            Language::De => &self.de,
        }
    }
}

/// Chooses the words that go with the number before them: `1 ⟨structure fits|structures fit⟩` reads "1 structure fits".
///
/// The group stands right behind the number, one space between them. Anything else in such brackets stays as it is.
pub fn agree(text: String) -> String {
    if !text.contains('⟨') {
        return text;
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some((before, after)) = rest.split_once('⟨') {
        out.push_str(before);
        // Thousands are set apart by narrow spaces: the 1 of `2 001` is not the whole number.
        let number = before.strip_suffix(' ').map(|b| {
            let start = b.trim_end_matches(|c: char| c.is_ascii_digit() || matches!(c, '.' | ',' | '\u{202f}'));
            b.strip_prefix(start).unwrap_or_default()
        });
        let words = after.split_once('⟩').and_then(|(group, tail)| Some((group.split_once('|')?, tail)));
        match (number, words) {
            (Some(n), Some(((one, more), tail))) if n.ends_with(|c: char| c.is_ascii_digit()) => {
                out.push_str(if n == "1" { one } else { more });
                rest = tail;
            }
            _ => {
                out.push('⟨');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// `text!("{} ⟨peak|peaks⟩", "{} ⟨Signal|Signale⟩"; n)`: both sentences with the same arguments; see [`agree`].
#[macro_export]
macro_rules! text {
    ($en:literal, $de:literal $(; $($arg:expr),* $(,)?)?) => {
        $crate::text::Text::new(
            $crate::text::agree(format!($en $(, $($arg),*)?)),
            $crate::text::agree(format!($de $(, $($arg),*)?)),
        )
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_five_goes_up() {
        assert_eq!((ppm(1.085).as_str(), ppm(2.675).as_str(), ppm(-0.005).as_str()), ("1.09", "2.68", "-0.01"));
        assert_eq!((ppm(1.0849).as_str(), ppm(163.11).as_str(), fixed(29.65, 1).as_str()), ("1.08", "163.11", "29.7"));
    }

    #[test]
    fn words_go_with_the_number_before_them() {
        let said = |n: &str| agree(format!("Search finished: {n} ⟨structure fits|structures fit⟩."));
        assert_eq!(said("1"), "Search finished: 1 structure fits.");
        for n in ["0", "2", "11", "21", "2\u{202f}001", "1.0", "1,1"] {
            assert_eq!(said(n), format!("Search finished: {n} structures fit."));
        }
    }

    #[test]
    fn each_group_looks_at_its_own_number() {
        let said = |a: u8, b: u8| agree(format!("{a} ⟨atom|atoms⟩ and {b} ⟨correlation|correlations⟩"));
        assert_eq!(said(1, 2), "1 atom and 2 correlations");
        assert_eq!(said(3, 1), "3 atoms and 1 correlation");
    }

    #[test]
    fn what_is_no_such_group_stays() {
        for text in ["⟨a|b⟩", "sample ⟨a|b⟩", "1 ⟨a⟩", "1 ⟨a|b", "1⟨a|b⟩", "a | b ⟩ ⟨", ""] {
            assert_eq!(agree(text.into()), text);
        }
    }
}

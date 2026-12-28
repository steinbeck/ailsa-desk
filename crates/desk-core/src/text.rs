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

/// `text!("{} peaks", "{} Signale"; n)`: both sentences with the same arguments.
#[macro_export]
macro_rules! text {
    ($en:literal, $de:literal $(; $($arg:expr),* $(,)?)?) => {
        $crate::text::Text::new(format!($en $(, $($arg),*)?), format!($de $(, $($arg),*)?))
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
}

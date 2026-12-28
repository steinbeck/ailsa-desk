//! Sentences the core writes itself, in the languages of the app.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    En,
    De,
}

/// The same sentence in every language.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Text {
    pub en: String,
    pub de: String,
}

impl Text {
    pub fn new(en: impl Into<String>, de: impl Into<String>) -> Self {
        Self { en: en.into(), de: de.into() }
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

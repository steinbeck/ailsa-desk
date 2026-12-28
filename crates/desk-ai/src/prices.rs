//! What a request costs, from the public prices in `data/prices.json`. A model that is not listed has no price.

use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

/// US dollars per million tokens.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Price {
    pub input: f64,
    pub cache_write_5m: f64,
    pub cache_write_1h: f64,
    pub cache_read: f64,
    pub output: f64,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct LongPrompt {
    /// Prompt tokens, cached ones included.
    pub above: u64,
    pub price: Price,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Model {
    pub id: String,
    pub name: String,
    pub price: Price,
    #[serde(default)]
    pub long_prompt: Option<LongPrompt>,
    pub context: u64,
    pub max_output: u64,
    pub efforts: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PriceList {
    /// The day the prices were read.
    pub as_of: String,
    pub sources: Vec<String>,
    pub models: Vec<Model>,
}

/// Tokens of one request, each counted once.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tokens {
    pub input: u64,
    pub cache_write_5m: u64,
    pub cache_write_1h: u64,
    pub cache_read: u64,
    pub output: u64,
}

impl Tokens {
    pub fn prompt(&self) -> u64 {
        self.input + self.cache_write_5m + self.cache_write_1h + self.cache_read
    }
}

static LIST: LazyLock<PriceList> = LazyLock::new(|| {
    // A test makes sure that the file can be read; without it no model has a price.
    serde_json::from_str(include_str!("../data/prices.json")).unwrap_or(PriceList {
        as_of: String::new(),
        sources: Vec::new(),
        models: Vec::new(),
    })
});

impl PriceList {
    pub fn shipped() -> &'static Self {
        &LIST
    }
    pub fn model(&self, id: &str) -> Option<&Model> {
        self.models.iter().find(|m| m.id == id)
    }
}

impl Price {
    #[allow(clippy::cast_precision_loss)]
    pub fn cost(&self, t: &Tokens) -> f64 {
        (t.input as f64 * self.input
            + t.cache_write_5m as f64 * self.cache_write_5m
            + t.cache_write_1h as f64 * self.cache_write_1h
            + t.cache_read as f64 * self.cache_read
            + t.output as f64 * self.output)
            / 1e6
    }
}

impl Model {
    pub fn price_for(&self, prompt: u64) -> &Price {
        match &self.long_prompt {
            Some(long) if prompt > long.above => &long.price,
            _ => &self.price,
        }
    }
    pub fn cost(&self, t: &Tokens) -> f64 {
        self.price_for(t.prompt()).cost(t)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_list_can_be_read_and_is_dated() {
        let list = PriceList::shipped();
        assert!(list.models.len() >= 6);
        assert!(list.as_of.parse::<jiff::civil::Date>().is_ok());
        for m in &list.models {
            assert!(m.price.output > m.price.input && m.price.input > m.price.cache_read, "{}", m.id);
        }
    }

    #[test]
    fn costs_agree_with_a_bill_seen_in_practice() {
        // Claude Code reported 0.00043223 USD for 4 input, 1866 one-hour cache writes, 1463 cache reads, 88 output.
        let haiku = PriceList::shipped().model("claude-haiku-5-5").unwrap();
        let t = Tokens { input: 4, cache_write_1h: 1866, cache_read: 1463, output: 88, ..Tokens::default() };
        assert!((haiku.cost(&t) - 0.000_432_23).abs() < 1e-9, "{}", haiku.cost(&t));
    }

    #[test]
    fn long_prompts_cost_more_where_they_do() {
        let haiku = PriceList::shipped().model("claude-haiku-5-5").unwrap();
        let t = Tokens { input: 100_001, ..Tokens::default() };
        assert!((haiku.cost(&t) - 0.050_000_5).abs() < 1e-9);
    }
}

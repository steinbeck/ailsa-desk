//! The connections to AI services a person has set up, as they are kept in the settings. Keys are not part of them.

use super::Ai;
use crate::app::App;
use desk_ai::mcp::{Client, Decision, Front, Reception};
use desk_ai::prices::Price;
use desk_ai::provider::anthropic::{self, Anthropic};
use desk_ai::provider::claude_code::{self, ClaudeCode};
use desk_ai::provider::openai::{self, OpenAi, Profile};
use desk_ai::provider::{address_of, is_loopback};
use desk_ai::{Call, Provider, ToolOutput, ToolSpec, Tools};
use desk_core::exec::Refusal;
use desk_core::text;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use ts_rs::TS;

/// US dollars per million tokens, as entered by a person.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct OwnPrice {
    pub input: f64,
    pub output: f64,
}

/// How a service is reached.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "by", rename_all = "snake_case", deny_unknown_fields)]
pub enum Way {
    /// The Claude Code a person has installed, with the account they use there.
    ClaudeCode {
        /// Where the program is, if it is not found by itself.
        #[serde(default)]
        #[ts(type = "string | null")]
        program: Option<PathBuf>,
    },
    ClaudeApi {
        /// Another address than that of Anthropic, such as the gateway of a company.
        #[serde(default)]
        address: Option<String>,
    },
    /// The interface of OpenAI, which many services and programs on one's own computer offer.
    OpenAi {
        #[ts(type = "\"open_ai\" | \"open_router\" | \"ollama\" | \"lm_studio\" | \"vllm\" | \"other\"")]
        profile: Profile,
        /// Up to and including `/v1`; none for the usual address of the profile.
        #[serde(default)]
        address: Option<String>,
        /// For services that do not say what an answer costs.
        #[serde(default)]
        price: Option<OwnPrice>,
        /// The model understands pictures.
        #[serde(default = "yes")]
        images: bool,
    },
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct Service {
    pub name: String,
    pub way: Way,
    /// Taken if nothing else is chosen.
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub effort: Option<String>,
}

/// Limits of a run; none means no limit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, deny_unknown_fields)]
pub struct Limits {
    pub usd: Option<f64>,
    /// Tokens the model has to process anew; repeated reading from the cache is not counted.
    #[ts(type = "number | null")]
    pub tokens: Option<u64>,
}

impl Limits {
    pub fn check(&self) -> Result<(), Refusal> {
        if self.usd.is_some_and(|usd| !usd.is_finite() || usd <= 0.0) || self.tokens == Some(0) {
            return Err(Refusal::invalid(text!(
                "A limit has to be more than nothing.",
                "Eine Grenze muss größer als null sein."
            )));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, deny_unknown_fields)]
pub struct AiSettings {
    /// By an id that stays the same if the name changes.
    pub services: BTreeMap<String, Service>,
    /// The service offered first.
    pub usual: String,
    /// Limits a run starts with. The one on money is used where the price is known.
    pub limits: Limits,
}

impl Default for AiSettings {
    fn default() -> Self {
        let claude = |name: &str, way| Service {
            name: name.into(),
            way,
            model: "claude-opus-5-6".into(),
            effort: Some("high".into()),
        };
        Self {
            services: BTreeMap::from([
                ("claude_code".into(), claude("Claude Code", Way::ClaudeCode { program: None })),
                ("claude_api".into(), claude("Claude API", Way::ClaudeApi { address: None })),
            ]),
            usual: "claude_code".into(),
            limits: Limits { usd: Some(5.0), tokens: None },
        }
    }
}

impl AiSettings {
    pub(crate) fn check(&self) -> Result<(), Refusal> {
        self.limits.check()?;
        for service in self.services.values() {
            if service.name.trim().is_empty() {
                return Err(Refusal::invalid(text!(
                    "A connection needs a name.",
                    "Eine Verbindung braucht einen Namen."
                )));
            }
            let address = match &service.way {
                Way::ClaudeCode { .. } => continue,
                Way::ClaudeApi { address } => address.clone(),
                Way::OpenAi { profile, address, .. } => {
                    Some(address.clone().or_else(|| profile.address().map(str::to_owned)).unwrap_or_default())
                }
            };
            let Some(address) = address else { continue };
            // A key must not end up in a readable file as part of an address.
            let fits = ["http://", "https://"].iter().any(|s| address.starts_with(s))
                && !address_of(&address).is_empty()
                && !address.contains(['@', '?', '#', ' ']);
            if !fits {
                return Err(Refusal::invalid(text!(
                    "The address has to look like https://name.org/v1, without a key.",
                    "Die Adresse muss aussehen wie https://name.org/v1, ohne Schlüssel."
                )));
            }
        }
        Ok(())
    }
}

/// Whom data go to and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Destination {
    pub recipient: String,
    pub address: String,
    /// The service runs on this computer.
    pub here: bool,
}

const ANTHROPIC: &str = "https://api.anthropic.com";

impl Service {
    pub fn destination(&self) -> Destination {
        match &self.way {
            // Which address Claude Code uses is up to the account and the settings there.
            Way::ClaudeCode { .. } => {
                Destination { recipient: "Anthropic".into(), address: "Claude Code".into(), here: false }
            }
            Way::ClaudeApi { address } => {
                let base = address.as_deref().unwrap_or(ANTHROPIC);
                let recipient = if address.is_none() { "Anthropic".into() } else { self.name.clone() };
                Destination { recipient, address: address_of(base), here: is_loopback(base) }
            }
            Way::OpenAi { profile, address, .. } => {
                let base = address.as_deref().or_else(|| profile.address()).unwrap_or_default();
                let recipient = match (profile, address) {
                    (Profile::OpenAi, None) => "OpenAI".into(),
                    (Profile::OpenRouter, None) => "OpenRouter".into(),
                    _ => self.name.clone(),
                };
                Destination { recipient, address: address_of(base), here: is_loopback(base) }
            }
        }
    }
}

pub(crate) fn cannot(what: &dyn std::fmt::Display) -> Refusal {
    Refusal {
        code: "ai".into(),
        text: text!("The AI cannot be started: {}.", "Die KI lässt sich nicht starten: {}."; what),
    }
}

/// The service with this id.
pub fn find(app: &App, id: &str) -> Result<Service, Refusal> {
    app.settings.now().ai.services.remove(id).ok_or_else(|| {
        Refusal::invalid(text!(
            "This connection to an AI is not set up any more. Please choose another one.",
            "Diese Verbindung zu einer KI ist nicht mehr eingerichtet. Bitte eine andere wählen."
        ))
    })
}

/// A connection as `desk-ai` needs it, with the key from the key store.
pub fn provider(app: &App, id: &str, service: &Service) -> Result<Arc<dyn Provider>, Refusal> {
    let key = || {
        app.ai.equipment.keys.get(id).map_err(|e| Refusal {
            code: "key_store".into(),
            text: text!(
                "The key store of the system did not give out the key ({}).",
                "Der Schlüsselspeicher des Systems hat den Schlüssel nicht herausgegeben ({}).";
                e
            ),
        })
    };
    Ok(match &service.way {
        Way::ClaudeCode { program } => {
            let equipment = &app.ai.equipment;
            let settings = claude_code::Settings {
                program: program.clone(),
                bridge: equipment.bridge.clone(),
                extra: equipment.extra.clone(),
            };
            Arc::new(ClaudeCode::new(settings, app.ai.front(app)?))
        }
        Way::ClaudeApi { address } => {
            let mut settings = anthropic::Settings::claude(key()?.unwrap_or_else(|| desk_ai::Secret::new("")));
            settings.name.clone_from(&service.name);
            if let Some(address) = address {
                settings.base = address.trim_end_matches('/').to_owned();
            }
            Arc::new(Anthropic::new(settings))
        }
        Way::OpenAi { profile, address, price, images } => {
            let address = address.as_ref().map(|a| a.trim_end_matches('/').to_owned());
            let mut settings = openai::Settings::new(*profile, address, key()?);
            settings.name.clone_from(&service.name);
            settings.images = *images;
            settings.price = price.map(|p| Price {
                input: p.input,
                cache_write_5m: p.input,
                cache_write_1h: p.input,
                cache_read: p.input,
                output: p.output,
            });
            Arc::new(OpenAi::new(settings))
        }
    })
}

/// Programs from outside are not let in yet.
struct Closed;

impl Tools for Closed {
    fn list(&self) -> Vec<ToolSpec> {
        Vec::new()
    }
    fn call(&self, _: &str, _: Value, _: &Call) -> ToolOutput {
        ToolOutput::error("Ailsa-Desk does not accept calls from outside.")
    }
}

impl Reception for Closed {
    fn tools(&self, _: &Client) -> Arc<dyn Tools> {
        Arc::new(Self)
    }
    fn admit(&self, _: &Client, decision: Decision) {
        decision.deny();
    }
}

impl Ai {
    /// The door through which Claude Code reaches the tools; opened when it is first needed.
    fn front(&self, app: &App) -> Result<Arc<Front>, Refusal> {
        let engine = self.engine()?;
        let mut front = crate::app::lock(&self.front);
        if let Some(front) = &*front {
            return Ok(Arc::clone(front));
        }
        let open = Front::open(&engine, &app.places.data, Arc::new(Closed)).map_err(|e| cannot(&e))?;
        *front = Some(Arc::clone(&open));
        Ok(open)
    }
}

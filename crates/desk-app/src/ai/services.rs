//! The connections to AI services a person has set up, as they are kept in the settings. Keys are not part of them.

use super::Ai;
use crate::app::App;
use desk_ai::mcp::{Client, Decision, Front, Reception};
use desk_ai::prices::Price;
use desk_ai::provider::anthropic::{self, Anthropic};
use desk_ai::provider::claude_code::{self, ClaudeCode};
use desk_ai::provider::openai::{self, OpenAi, Profile};
use desk_ai::provider::{address_of, is_loopback};
use desk_ai::secret::KeyStoreError;
use desk_ai::{Call, Provider, Secret, ToolOutput, ToolSpec, Tools};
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
    /// The key store holds a key that was entered for this address. For another address it is not used.
    #[serde(default)]
    pub key_for: Option<String>,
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
            key_for: None,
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
    /// Others on the way can read what is sent.
    pub open: bool,
}

const ANTHROPIC: &str = "https://api.anthropic.com";

impl Service {
    pub fn has_key(&self) -> bool {
        self.key_for.as_ref() == Some(&self.destination().address)
    }

    /// Without one the service does not answer.
    pub fn needs_key(&self) -> bool {
        match &self.way {
            Way::ClaudeCode { .. } => false,
            Way::ClaudeApi { .. } => true,
            Way::OpenAi { profile, .. } => matches!(profile, Profile::OpenAi | Profile::OpenRouter),
        }
    }

    pub fn destination(&self) -> Destination {
        let open = |base: &str| base.starts_with("http://") && !is_loopback(base);
        match &self.way {
            // Which address Claude Code uses is up to the account and the settings there.
            Way::ClaudeCode { .. } => {
                Destination { recipient: "Anthropic".into(), address: "Claude Code".into(), here: false, open: false }
            }
            Way::ClaudeApi { address } => {
                let base = address.as_deref().unwrap_or(ANTHROPIC);
                let recipient = if address.is_none() { "Anthropic".into() } else { self.name.clone() };
                Destination { recipient, address: address_of(base), here: is_loopback(base), open: open(base) }
            }
            Way::OpenAi { profile, address, .. } => {
                let base = address.as_deref().or_else(|| profile.address()).unwrap_or_default();
                let recipient = match (profile, address) {
                    (Profile::OpenAi, None) => "OpenAI".into(),
                    (Profile::OpenRouter, None) => "OpenRouter".into(),
                    _ => self.name.clone(),
                };
                Destination { recipient, address: address_of(base), here: is_loopback(base), open: open(base) }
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
    app.settings.now().ai.services.remove(id).ok_or_else(gone)
}

pub(crate) fn gone() -> Refusal {
    Refusal::invalid(text!(
        "This connection to an AI is not set up any more. Please choose another one.",
        "Diese Verbindung zu einer KI ist nicht mehr eingerichtet. Bitte eine andere wählen."
    ))
}

pub(crate) fn key_trouble(e: &KeyStoreError) -> Refusal {
    Refusal {
        code: "key_store".into(),
        text: text!(
            "The key store of the system does not work at the moment ({}).",
            "Der Schlüsselspeicher des Systems funktioniert gerade nicht ({}).";
            e
        ),
    }
}

fn key(app: &App, id: &str, service: &Service) -> Result<Option<Secret>, Refusal> {
    if !service.has_key() {
        return Ok(None);
    }
    app.ai.equipment.keys.get(id).map_err(|e| key_trouble(&e))
}

/// A connection with the interface of OpenAI; none if the service has another one.
pub fn open_ai(app: &App, id: &str, service: &Service) -> Result<Option<OpenAi>, Refusal> {
    let Way::OpenAi { profile, address, price, images } = &service.way else { return Ok(None) };
    let address = address.as_ref().map(|a| a.trim_end_matches('/').to_owned());
    let mut settings = openai::Settings::new(*profile, address, key(app, id, service)?);
    settings.name.clone_from(&service.name);
    settings.images = *images;
    settings.price = price.map(|p| Price {
        input: p.input,
        cache_write_5m: p.input,
        cache_write_1h: p.input,
        cache_read: p.input,
        output: p.output,
    });
    Ok(Some(OpenAi::new(settings)))
}

/// A connection as `desk-ai` needs it, with the key from the key store.
pub fn provider(app: &App, id: &str, service: &Service) -> Result<Arc<dyn Provider>, Refusal> {
    if let Some(connection) = open_ai(app, id, service)? {
        return Ok(Arc::new(connection));
    }
    if let Way::ClaudeCode { program } = &service.way {
        let equipment = &app.ai.equipment;
        let settings = claude_code::Settings {
            program: program.clone(),
            bridge: equipment.bridge.clone(),
            extra: equipment.extra.clone(),
        };
        return Ok(Arc::new(ClaudeCode::new(settings, app.ai.front(app)?)));
    }
    let mut settings = anthropic::Settings::claude(key(app, id, service)?.unwrap_or_else(|| Secret::new("")));
    settings.name.clone_from(&service.name);
    if let Way::ClaudeApi { address: Some(address) } = &service.way {
        settings.base = address.trim_end_matches('/').to_owned();
    }
    Ok(Arc::new(Anthropic::new(settings)))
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

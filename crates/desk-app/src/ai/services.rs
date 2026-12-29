//! The connections to AI services a person has set up, as they are kept in the settings. Keys are not part of them.

use crate::app::App;
use crate::why::because;
use desk_ai::prices::{Price, PriceList};
use desk_ai::provider::anthropic::{self, Anthropic};
use desk_ai::provider::claude_code::{self, ClaudeCode};
use desk_ai::provider::openai::{self, OpenAi, Profile, is_passed_on};
use desk_ai::provider::{address_of, is_loopback};
use desk_ai::secret::KeyStoreError;
use desk_ai::{Provider, Secret};
use desk_core::exec::Refusal;
use desk_core::text;
use desk_core::text::Text;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use ts_rs::TS;

/// Stands for the address where the data go through the program of the user.
pub(crate) const CLAUDE_CODE: &str = "Claude Code";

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

/// Where nobody knows what an answer costs, a run stops after so many tokens unless somebody says otherwise. A whole case
/// has taken about 200,000.
const WITHOUT_PRICE: u64 = 1_000_000;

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
    /// Programs from outside may ask to use the tools.
    pub visitors: bool,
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
            visitors: false,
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

/// What is known of the way of the data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// The model runs on this computer; nothing leaves it.
    Here,
    /// A program on this computer takes the data. Whether it passes them on is not known here.
    Unknown,
    Away,
    /// Away, and others on the way can read what is sent.
    Open,
}

/// Whom data go to and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Destination {
    pub recipient: String,
    pub address: String,
    pub reach: Reach,
}

const ANTHROPIC: &str = "https://api.anthropic.com";

impl Service {
    /// Address as entered, or the usual one; none for Claude Code, which decides that itself.
    fn base(&self) -> Option<&str> {
        match &self.way {
            Way::ClaudeCode { .. } => None,
            Way::ClaudeApi { address } => Some(address.as_deref().unwrap_or(ANTHROPIC)),
            Way::OpenAi { profile, address, .. } => address.as_deref().or_else(|| profile.address()),
        }
    }

    /// The address a key is entered for.
    pub(super) fn key_address(&self) -> String {
        self.base().map(address_of).unwrap_or_default()
    }

    pub fn has_key(&self) -> bool {
        self.key_for.is_some() && self.key_for == Some(self.key_address())
    }

    /// Without one the service does not answer.
    pub fn needs_key(&self) -> bool {
        match &self.way {
            Way::ClaudeCode { .. } => false,
            Way::ClaudeApi { .. } => true,
            Way::OpenAi { profile, .. } => matches!(profile, Profile::OpenAi | Profile::OpenRouter),
        }
    }

    /// The program that answers is on this computer.
    pub fn is_near(&self) -> bool {
        self.base().is_some_and(is_loopback)
    }

    /// Whom a run with this model sends data to.
    pub fn destination(&self, model: &str) -> Destination {
        let Some(base) = self.base() else {
            // Which address Claude Code uses is up to the account and the settings there.
            return Destination { recipient: "Anthropic".into(), address: CLAUDE_CODE.into(), reach: Reach::Away };
        };
        let (recipient, runs_models) = match &self.way {
            Way::ClaudeApi { address: None } => ("Anthropic".into(), false),
            Way::OpenAi { profile: Profile::OpenAi, address: None, .. } => ("OpenAI".into(), false),
            Way::OpenAi { profile: Profile::OpenRouter, address: None, .. } => ("OpenRouter".into(), false),
            Way::OpenAi { profile: Profile::Ollama, .. } if is_passed_on(model) => {
                let address = "ollama.com".into();
                return Destination { recipient: "Ollama".into(), address, reach: Reach::Away };
            }
            Way::OpenAi { profile: Profile::Ollama | Profile::LmStudio | Profile::Vllm, .. } => {
                (self.name.clone(), true)
            }
            _ => (self.name.clone(), false),
        };
        let reach = match (is_loopback(base), runs_models) {
            (true, true) => Reach::Here,
            (true, false) => Reach::Unknown,
            (false, _) if base.starts_with("http://") => Reach::Open,
            (false, _) => Reach::Away,
        };
        Destination { recipient, address: address_of(base), reach }
    }

    /// What it takes and what it costs, in one sentence each.
    fn says(&self) -> Text {
        match &self.way {
            Way::ClaudeCode { .. } => text!(
                "Uses the Claude Code installed on this computer with the account you are signed in with there. With a \
                 subscription a run costs nothing extra, but uses up some of its quota.",
                "Benutzt das Claude Code auf diesem Rechner mit dem Konto, mit dem Du dort angemeldet bist. Mit einem \
                 Abo kostet ein Lauf nichts zusätzlich, verbraucht aber etwas vom Kontingent."
            ),
            Way::ClaudeApi { .. } => text!(
                "Needs a key from Anthropic. Each run is billed by what it uses.",
                "Braucht einen Schlüssel von Anthropic. Jeder Lauf wird nach Verbrauch berechnet."
            ),
            Way::OpenAi { profile: Profile::Ollama | Profile::LmStudio | Profile::Vllm, .. } if self.is_near() => {
                text!(
                    "Needs {} running on this computer and a model that can use tools. Costs nothing; how fast and how good \
                     it is depends on the computer and the model.",
                    "Braucht {}, das auf diesem Rechner läuft, und ein Modell, das Werkzeuge bedient. Kostet nichts; wie \
                     schnell und wie gut es ist, hängt von Rechner und Modell ab.";
                    self.name
                )
            }
            Way::OpenAi { profile: Profile::OpenAi | Profile::OpenRouter, .. } => text!(
                "Needs a key from {}. Each run is billed by what it uses.",
                "Braucht einen Schlüssel von {}. Jeder Lauf wird nach Verbrauch berechnet.";
                self.name
            ),
            Way::OpenAi { .. } => text!(
                "Needs a service with the interface of OpenAI at the address entered. What a run costs is up to that \
                 service.",
                "Braucht einen Dienst mit der Schnittstelle von OpenAI an der eingetragenen Adresse. Was ein Lauf \
                 kostet, bestimmt dieser Dienst."
            ),
        }
    }

    /// Where the data of a run go, and who decides what happens to them there.
    fn goes(&self) -> Text {
        let to = self.destination(&self.model);
        match (&self.way, to.reach) {
            (Way::ClaudeCode { .. }, _) => text!(
                "The app starts the Claude Code you have installed and gives it its own tools only: no files, no \
                 terminal, no web. Data go to Anthropic with the account you use there, and the terms of that account \
                 apply. The app does not see your sign-in.",
                "Die App startet das Claude Code, das Du installiert hast, und gibt ihm nur ihre eigenen Werkzeuge: \
                 keine Dateien, kein Terminal, kein Web. Die Daten gehen mit dem Konto, das Du dort benutzt, an \
                 Anthropic; es gelten dessen Bedingungen. Die App bekommt Deine Anmeldung nicht zu sehen."
            ),
            (Way::ClaudeApi { address: None }, _) => text!(
                "Data go to Anthropic. What is used is billed to the account the key belongs to, and the terms of that \
                 account apply.",
                "Die Daten gehen an Anthropic. Der Verbrauch wird dem Konto berechnet, zu dem der Schlüssel gehört; es \
                 gelten dessen Bedingungen."
            ),
            (_, Reach::Here) => text!(
                "The model runs on this computer. Data do not leave it.",
                "Das Modell läuft auf diesem Rechner. Die Daten verlassen ihn nicht."
            ),
            (_, Reach::Unknown) => text!(
                "Data go to a program on this computer. Whether it passes them on is not known here.",
                "Die Daten gehen an ein Programm auf diesem Rechner. Ob es sie weitergibt, ist hier nicht bekannt."
            ),
            (Way::OpenAi { profile: Profile::Ollama, .. }, _) if is_passed_on(&self.model) => text!(
                "This model does not run on this computer: Ollama passes the data on to its own servers ({}).",
                "Dieses Modell läuft nicht auf diesem Rechner: Ollama gibt die Daten an seine eigenen Server weiter ({}).";
                to.address
            ),
            (_, Reach::Open) => text!(
                "Data go to {} without encryption; others on the way could read them. What happens to them there is up \
                 to whoever runs the service.",
                "Die Daten gehen unverschlüsselt an {}; andere auf dem Weg könnten sie lesen. Was dort mit ihnen \
                 geschieht, bestimmt der Betreiber des Dienstes.";
                to.address
            ),
            (_, Reach::Away) => text!(
                "Data go to {}. What happens to them there is up to whoever runs the service.",
                "Die Daten gehen an {}. Was dort mit ihnen geschieht, bestimmt der Betreiber des Dienstes.";
                to.address
            ),
        }
    }

    /// The limits a run with this model starts with, in the unit that means something for the service.
    pub fn limits(&self, model: &str, usual: Limits) -> Limits {
        let tokens = |tokens| Limits { usd: None, tokens };
        if self.destination(model).reach == Reach::Here {
            return Limits::default();
        }
        let has_price = match &self.way {
            // Most people have a plan there; money is not what runs out.
            Way::ClaudeCode { .. } => return tokens(usual.tokens),
            Way::ClaudeApi { .. } => PriceList::shipped().model(model).is_some(),
            Way::OpenAi { profile, price, .. } => price.is_some() || *profile == Profile::OpenRouter,
        };
        if has_price { usual } else { tokens(usual.tokens.or(Some(WITHOUT_PRICE))) }
    }

    /// The order in which we recommend them.
    fn rank(&self) -> u8 {
        match &self.way {
            Way::ClaudeCode { .. } => 0,
            Way::ClaudeApi { .. } => 1,
            Way::OpenAi { profile, .. } => match profile {
                Profile::Ollama => 2,
                Profile::LmStudio => 3,
                Profile::Vllm => 4,
                Profile::OpenAi => 5,
                Profile::OpenRouter => 6,
                Profile::Other => 7,
            },
        }
    }
}

/// A connection as it is offered to a person.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct AiOffer {
    pub id: String,
    pub name: String,
    pub model: String,
    /// The model runs on this computer.
    pub here: bool,
    /// What it takes and what it costs.
    pub says: Text,
    /// Where the data go.
    pub goes: Text,
    /// What a run starts with.
    pub limits: Limits,
    /// What an answer costs is known, so a limit in dollars can be kept.
    pub priced: bool,
}

/// All connections, the ones we recommend first.
pub fn offered(app: &App) -> Vec<AiOffer> {
    let settings = app.settings.now().ai;
    let mut all: Vec<(String, Service)> = settings.services.into_iter().collect();
    all.sort_by(|(_, a), (_, b)| (a.rank(), &a.name).cmp(&(b.rank(), &b.name)));
    all.into_iter()
        .map(|(id, s)| AiOffer {
            here: s.destination(&s.model).reach == Reach::Here,
            says: s.says(),
            goes: s.goes(),
            limits: s.limits(&s.model, settings.limits),
            priced: s.limits(&s.model, Limits { usd: Some(1.0), tokens: None }).usd.is_some(),
            name: s.name,
            model: s.model,
            id,
        })
        .collect()
}

pub(crate) fn cannot(e: &std::io::Error) -> Refusal {
    Refusal {
        code: "ai".into(),
        text: because("The AI cannot be started: {}.", "Die KI lässt sich nicht starten: {}.", e),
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
pub fn provider(app: &Arc<App>, id: &str, service: &Service) -> Result<Arc<dyn Provider>, Refusal> {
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

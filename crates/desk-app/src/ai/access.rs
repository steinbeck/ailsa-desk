//! Setting up connections to AI services: which there are, whether they work, and their keys. A key goes into the key
//! store of the system; nothing here ever gives it out again.

use super::services::{self, AiSettings, OwnPrice, Service, Way};
use crate::app::App;
use crate::settings::Settings;
use desk_ai::prices::PriceList;
use desk_ai::provider::Readiness;
use desk_ai::provider::openai::Profile;
use desk_ai::{Secret, StopCause};
use desk_core::exec::Refusal;
use desk_core::text;
use desk_core::text::Text;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use ts_rs::TS;

/// A model that can be chosen.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct ModelChoice {
    pub id: String,
    pub name: String,
    pub price: Option<OwnPrice>,
    /// How much it considers, from little to much; empty if that cannot be set.
    pub efforts: Vec<String>,
    pub recommended: bool,
}

/// What came of looking at a connection. Nothing of a project was sent.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Checked {
    pub ready: bool,
    pub text: Text,
    pub models: Vec<ModelChoice>,
    /// The day the prices were read; empty without prices.
    pub prices_of: String,
}

/// What a model of a service can do, tried out with two very small requests.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
pub struct Tried {
    /// It can work on a case.
    pub usable: bool,
    pub text: Text,
}

/// A connection to be kept.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Keep {
    /// None for a new one.
    #[serde(default)]
    pub id: Option<String>,
    pub service: Service,
}

#[derive(Debug, Clone, Serialize, TS)]
pub struct Kept {
    pub id: String,
    pub settings: Settings,
}

/// The model we have made the best experience with.
const RECOMMENDED: &str = "claude-opus-5-6";

fn known_models() -> Vec<ModelChoice> {
    let list = PriceList::shipped().models.iter();
    list.map(|m| ModelChoice {
        id: m.id.clone(),
        name: m.name.clone(),
        price: Some(OwnPrice { input: m.price.input, output: m.price.output }),
        efforts: m.efforts.clone(),
        recommended: m.id == RECOMMENDED,
    })
    .collect()
}

fn models(way: &Way, offered: &[String]) -> Vec<ModelChoice> {
    let plain = |id: &String, efforts: &[&str]| ModelChoice {
        id: id.clone(),
        name: id.clone(),
        price: None,
        efforts: efforts.iter().map(|e| (*e).to_owned()).collect(),
        recommended: false,
    };
    match way {
        Way::ClaudeCode { .. } => known_models(),
        Way::ClaudeApi { .. } => {
            let mut all = known_models();
            if !offered.is_empty() {
                all.retain(|m| offered.contains(&m.id));
                let more: Vec<_> = offered.iter().filter(|id| all.iter().all(|m| m.id != **id)).collect();
                let more: Vec<_> = more.into_iter().map(|id| plain(id, &[])).collect();
                all.extend(more);
            }
            all
        }
        Way::OpenAi { profile: Profile::OpenAi | Profile::OpenRouter, .. } => {
            offered.iter().map(|id| plain(id, &["low", "medium", "high"])).collect()
        }
        Way::OpenAi { .. } => offered.iter().map(|id| plain(id, &[])).collect(),
    }
}

fn works(service: &Service, found: &Readiness) -> Text {
    let to = service.destination(&service.model);
    let name = &service.name;
    match &service.way {
        Way::ClaudeCode { .. } => {
            let version = found.version.as_deref().unwrap_or("?");
            match &found.plan {
                _ if found.billed => text!(
                    "Claude Code {} is ready. What it uses is billed to your account.",
                    "Claude Code {} ist bereit. Der Verbrauch wird Deinem Konto berechnet.";
                    version
                ),
                Some(plan) => text!(
                    "Claude Code {} is ready. What it uses is covered by your plan ({}).",
                    "Claude Code {} ist bereit. Der Verbrauch ist durch Dein Abo ({}) gedeckt.";
                    version, plan
                ),
                None => text!(
                    "Claude Code {} is ready. What it uses is covered by your plan.",
                    "Claude Code {} ist bereit. Der Verbrauch ist durch Dein Abo gedeckt.";
                    version
                ),
            }
        }
        Way::ClaudeApi { .. } => text!(
            "{} accepts the key. What a run uses is billed to that account.",
            "{} akzeptiert den Schlüssel. Der Verbrauch eines Laufs wird dessen Konto berechnet.";
            to.recipient
        ),
        Way::OpenAi { .. } => {
            let number = match found.models.len() {
                1 => text!("one model", "ein Modell"),
                n => text!("{} models", "{} Modelle"; n),
            };
            let place = if service.is_near() {
                text!("on this computer", "auf diesem Rechner")
            } else {
                text!("at {}", "unter {}"; service.key_address())
            };
            Text::new(
                format!("{name} answers {} and offers {}.", place.en, number.en),
                format!("{name} antwortet {} und bietet {} an.", place.de, number.de),
            )
        }
    }
}

fn fails(service: &Service, cause: &StopCause) -> Text {
    match (&service.way, cause) {
        (Way::ClaudeCode { .. }, StopCause::NotSignedIn { .. }) => text!(
            "Claude Code is installed, but not signed in. Open a terminal, type claude and sign in there. This app does \
             not see your sign-in.",
            "Claude Code ist installiert, aber nicht angemeldet. Öffne ein Terminal, tippe claude und melde Dich dort \
             an. Diese App bekommt Deine Anmeldung nicht zu sehen."
        ),
        (Way::ClaudeCode { program: None }, StopCause::NotInstalled) => text!(
            "Claude Code was not found on this computer. Install it from claude.com/claude-code, or enter below where it is.",
            "Claude Code wurde auf diesem Rechner nicht gefunden. Installiere es von claude.com/claude-code, oder trage \
             unten ein, wo es liegt."
        ),
        (Way::OpenAi { .. }, StopCause::Offline { .. }) if service.is_near() => text!(
            "Nothing answers at {}. Is {} running?", "Unter {} antwortet nichts. Läuft {}?"; service.key_address(), service.name
        ),
        _ => cause.explain(),
    }
}

fn no_key(service: &Service) -> Text {
    text!("Enter a key for {} first.", "Gib zuerst einen Schlüssel für {} ein."; service.name)
}

impl App {
    /// Whether a connection works: installed, signed in, reachable. Takes some seconds.
    pub fn ai_check(self: &Arc<Self>, id: &str) -> Result<Checked, Refusal> {
        let service = services::find(self, id)?;
        let prices_of = match service.way {
            Way::OpenAi { .. } => String::new(),
            _ => PriceList::shipped().as_of.clone(),
        };
        let checked = |ready, text, offered: &[String]| Checked {
            ready,
            text,
            models: models(&service.way, offered),
            prices_of: prices_of.clone(),
        };
        if service.needs_key() && !service.has_key() {
            return Ok(checked(false, no_key(&service), &[]));
        }
        let provider = services::provider(self, id, &service)?;
        Ok(match self.ai.engine()?.check(provider.as_ref()) {
            Ok(found) => checked(true, works(&service, &found), &found.models),
            Err(cause) => checked(false, fails(&service, &cause), &[]),
        })
    }

    /// Finds out whether a model can call tools and see pictures, and remembers the second.
    pub fn ai_try(self: &Arc<Self>, id: &str, model: &str) -> Result<Tried, Refusal> {
        let service = services::find(self, id)?;
        let Some(connection) = services::open_ai(self, id, &service)? else {
            return Ok(Tried {
                usable: true,
                text: text!(
                    "The models of Claude can do all that is needed.",
                    "Die Modelle von Claude können alles Nötige."
                ),
            });
        };
        let found = match self.ai.engine()?.wait_for(connection.probe(model)) {
            Ok(found) => found,
            Err(cause) => return Ok(Tried { usable: false, text: fails(&service, &cause) }),
        };
        self.settings.update(|settings| {
            if let Some(Service { way: Way::OpenAi { images, .. }, .. }) = settings.ai.services.get_mut(id) {
                *images = found.images;
            }
            Ok(())
        })?;
        let text = match (found.tools, found.images) {
            (true, true) => text!(
                "{} calls tools and sees pictures. It can work on a case.",
                "{} bedient Werkzeuge und sieht Bilder. Es kann an einem Fall arbeiten.";
                model
            ),
            (true, false) => text!(
                "{} calls tools but does not see pictures. It works from peak lists alone and will miss what only the \
                 spectrum shows.",
                "{} bedient Werkzeuge, sieht aber keine Bilder. Es arbeitet nur nach Signallisten, und was nur das \
                 Spektrum zeigt, entgeht ihm.";
                model
            ),
            (false, _) => text!(
                "{} does not call tools. It cannot work on a case; please choose another model.",
                "{} bedient keine Werkzeuge. Es kann nicht an einem Fall arbeiten; bitte ein anderes Modell wählen.";
                model
            ),
        };
        Ok(Tried { usable: found.tools, text })
    }

    /// Adds a connection or replaces one as a whole.
    pub fn ai_keep(&self, keep: Keep) -> Result<Kept, Refusal> {
        let Keep { id, mut service } = keep;
        service.name = service.name.trim().to_owned();
        service.model = service.model.trim().to_owned();
        let mut kept = String::new();
        let settings = self.settings.update(|settings| {
            let all = &mut settings.ai.services;
            let id = match id {
                Some(id) if all.contains_key(&id) => id,
                Some(_) => return Err(services::gone()),
                None => new_id(&settings.ai, &service.way),
            };
            // Whoever has a key is settled where keys are entered, not here.
            service.key_for = settings.ai.services.get(&id).and_then(|old| old.key_for.clone());
            settings.ai.services.insert(id.clone(), service);
            kept.clone_from(&id);
            Ok(())
        })?;
        Ok(Kept { id: kept, settings })
    }

    /// Removes a connection and its key.
    pub fn ai_remove(&self, id: &str) -> Result<Settings, Refusal> {
        services::find(self, id)?;
        self.ai.equipment.keys.forget(id).map_err(|e| services::key_trouble(&e))?;
        self.settings.update(|settings| {
            settings.ai.services.remove(id);
            if settings.ai.usual == id {
                settings.ai.usual = settings.ai.services.keys().next().cloned().unwrap_or_default();
            }
            Ok(())
        })
    }

    /// Puts a key into the key store of the system. It is used for the present address of the connection only.
    pub fn ai_key_set(&self, id: &str, key: &str) -> Result<Settings, Refusal> {
        let service = services::find(self, id)?;
        let key = key.trim();
        if key.is_empty() || key.len() > 1000 || key.contains(|c: char| c.is_whitespace() || c.is_control()) {
            return Err(Refusal::invalid(text!(
                "This is not a key. Please copy it once more, in one piece.",
                "Das ist kein Schlüssel. Bitte noch einmal kopieren, in einem Stück."
            )));
        }
        if key.starts_with("sk-ant-oat") {
            return Err(Refusal::invalid(text!(
                "This is a sign-in of Claude Code and not a key for the Claude API. To use your plan, choose the connection \
                 Claude Code; it needs no key.",
                "Das ist eine Anmeldung von Claude Code und kein Schlüssel für die Claude API. Um Dein Abo zu benutzen, \
                 wähle die Verbindung Claude Code; sie braucht keinen Schlüssel."
            )));
        }
        if matches!(service.way, Way::ClaudeCode { .. }) {
            return Err(Refusal::invalid(text!(
                "Claude Code needs no key here; you sign in there.",
                "Claude Code braucht hier keinen Schlüssel; Du meldest Dich dort an."
            )));
        }
        self.ai.equipment.keys.set(id, &Secret::new(key)).map_err(|e| services::key_trouble(&e))?;
        self.settings.update(|settings| {
            if let Some(service) = settings.ai.services.get_mut(id) {
                service.key_for = Some(service.key_address());
            }
            Ok(())
        })
    }

    pub fn ai_key_remove(&self, id: &str) -> Result<Settings, Refusal> {
        services::find(self, id)?;
        self.ai.equipment.keys.forget(id).map_err(|e| services::key_trouble(&e))?;
        self.settings.update(|settings| {
            if let Some(service) = settings.ai.services.get_mut(id) {
                service.key_for = None;
            }
            Ok(())
        })
    }
}

/// `ollama`, `ollama_2`: readable, and never used twice while the first is there.
fn new_id(settings: &AiSettings, way: &Way) -> String {
    let stem = match way {
        Way::ClaudeCode { .. } => "claude_code",
        Way::ClaudeApi { .. } => "claude_api",
        Way::OpenAi { profile, .. } => match profile {
            Profile::OpenAi => "openai",
            Profile::OpenRouter => "openrouter",
            Profile::Ollama => "ollama",
            Profile::LmStudio => "lm_studio",
            Profile::Vllm => "vllm",
            Profile::Other => "other",
        },
    };
    std::iter::once(stem.to_owned())
        .chain((2..).map(|n| format!("{stem}_{n}")))
        .find(|id| !settings.services.contains_key(id))
        .unwrap_or_default()
}

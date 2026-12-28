//! How a run ends. Each ending has one meaning, one explanation and one state for the project.

use desk_core::model::AiState;
use desk_core::text;
use desk_core::text::Text;

/// Why a run stopped. `Finished` is one of them; a refusal is another and no error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopCause {
    /// The model has nothing more to do.
    Finished,
    /// Stopped by the user.
    Stopped,
    /// A limit set by the user.
    Limit(Limit),
    /// The model or its safety filter declined. `category` and `explanation` are the words of the service.
    Refused {
        category: Option<String>,
        explanation: Option<String>,
    },
    /// The plan, the credit or the monthly limit of the account is used up.
    QuotaUsedUp {
        resets_at: Option<String>,
    },
    /// No valid sign-in or key.
    NotSignedIn {
        detail: String,
    },
    /// Signed in, but not allowed to use this.
    NotPermitted {
        detail: String,
    },
    /// The service does not know the model or does not offer it to this account.
    NoSuchModel {
        model: String,
    },
    /// Another model answered.
    OtherModel {
        asked: String,
        got: String,
    },
    /// No connection to `host`.
    Offline {
        host: String,
    },
    /// The service answers, but cannot work at the moment, even after several tries.
    Unavailable {
        status: Option<u16>,
    },
    /// The answer or the conversation became longer than the model can handle.
    TooLong,
    /// The service cuts the beginning of the conversation without saying so, so the instructions are lost.
    ContextTooSmall {
        seen: u64,
    },
    /// The model does not manage to call the tools in the agreed form.
    ToolsMisused,
    /// Claude Code is not installed, or not where it was expected.
    NotInstalled,
    TooOld {
        found: String,
        needed: String,
    },
    /// Claude Code would have had other tools or settings than ours; nothing was sent.
    NotIsolated {
        what: String,
    },
    /// A cost limit was set, but the price of the model is not known.
    PriceUnknown {
        model: String,
    },
    /// Something nobody expected. The text is for a bug report.
    Unexpected(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit {
    Cost,
    Tokens,
}

impl StopCause {
    /// Whether the run can go on from where it stopped, possibly after the user changed something.
    pub fn can_resume(&self) -> bool {
        !matches!(self, Self::Unexpected(_))
    }

    /// What happened and what helps, in the words of the app.
    pub fn explain(&self) -> Text {
        match self {
            Self::Finished => text!("The AI has finished.", "Die KI ist fertig."),
            Self::Stopped => text!("You stopped the run.", "Du hast den Lauf beendet."),
            Self::Limit(Limit::Cost) => text!(
                "The cost limit you set is reached. Raise it to continue.",
                "Die eingestellte Kostengrenze ist erreicht. Zum Fortsetzen bitte erhöhen."
            ),
            Self::Limit(Limit::Tokens) => text!(
                "The token limit you set is reached. Raise it to continue.",
                "Die eingestellte Tokengrenze ist erreicht. Zum Fortsetzen bitte erhöhen."
            ),
            Self::Refused { explanation, .. } => {
                let said = explanation.as_deref().map(|e| e.trim().trim_end_matches('.')).filter(|e| !e.is_empty());
                let said = said.map(|e| format!(" ({e})")).unwrap_or_default();
                text!(
                    "The model declined to go on{}. This happens with harmless questions about natural products as well. \
                     You can put it differently, choose another model, or continue by hand.",
                    "Das Modell hat abgelehnt{}. Das kommt auch bei harmlosen Fragen zu Naturstoffen vor. Du kannst es \
                     anders formulieren, ein anderes Modell wählen oder von Hand weitermachen.";
                    said
                )
            }
            Self::QuotaUsedUp { resets_at: Some(at) } => text!(
                "The quota of your account is used up until {}. The run can continue after that.",
                "Das Kontingent Deines Kontos ist bis {} aufgebraucht. Danach lässt sich der Lauf fortsetzen.";
                at
            ),
            Self::QuotaUsedUp { resets_at: None } => text!(
                "The quota or credit of your account is used up. The run can continue once there is some again.",
                "Kontingent oder Guthaben Deines Kontos ist aufgebraucht. Sobald wieder etwas da ist, lässt sich der \
                 Lauf fortsetzen."
            ),
            Self::NotSignedIn { detail } => text!(
                "The service does not accept the sign-in or key ({}).",
                "Der Dienst akzeptiert die Anmeldung oder den Schlüssel nicht ({}).";
                detail
            ),
            Self::NotPermitted { detail } => text!(
                "Your account is not allowed to do this ({}).", "Dein Konto darf das nicht ({})."; detail
            ),
            Self::NoSuchModel { model } => text!(
                "The service does not offer the model “{}” to you.",
                "Der Dienst bietet Dir das Modell „{}“ nicht an.";
                model
            ),
            Self::OtherModel { asked, got } => text!(
                "“{}” was asked, but “{}” answered. The run was stopped.",
                "Gefragt war „{}“, geantwortet hat „{}“. Der Lauf wurde angehalten.";
                asked, got
            ),
            Self::Offline { host } => text!(
                "There is no connection to {}. The run can continue when there is.",
                "Es besteht keine Verbindung zu {}. Sobald sie wieder da ist, lässt sich der Lauf fortsetzen.";
                host
            ),
            Self::Unavailable { .. } => text!(
                "The service is overloaded or disturbed. Several tries failed; the run can continue later.",
                "Der Dienst ist überlastet oder gestört. Mehrere Versuche sind gescheitert; der Lauf lässt sich später \
                 fortsetzen."
            ),
            Self::TooLong => text!(
                "The conversation became too long for the model. A new run starts from the project as it is.",
                "Das Gespräch ist für das Modell zu lang geworden. Ein neuer Lauf beginnt beim jetzigen Stand des \
                 Projekts."
            ),
            Self::ContextTooSmall { seen } => text!(
                "The server cuts the conversation after about {} tokens and drops the instructions. Allow it a longer \
                 context (64,000 or more) and start again.",
                "Der Server kürzt das Gespräch auf etwa {} Token und verwirft dabei die Anweisungen. Bitte dort einen \
                 längeren Kontext einstellen (64.000 oder mehr) und neu beginnen.";
                seen
            ),
            Self::ToolsMisused => text!(
                "The model does not manage to operate the tools. Another model may.",
                "Das Modell kommt mit den Werkzeugen nicht zurecht. Ein anderes kann es vielleicht."
            ),
            Self::NotInstalled => {
                text!(
                    "Claude Code was not found on this computer.",
                    "Claude Code wurde auf diesem Rechner nicht gefunden."
                )
            }
            Self::TooOld { found, needed } => text!(
                "Claude Code {} is too old; version {} or later is needed.",
                "Claude Code {} ist zu alt; nötig ist Version {} oder neuer.";
                found, needed
            ),
            Self::NotIsolated { what } => text!(
                "Claude Code did not start with exactly the tools of this app ({}). Nothing was sent.",
                "Claude Code ist nicht mit genau den Werkzeugen dieser App gestartet ({}). Es wurde nichts gesendet.";
                what
            ),
            Self::PriceUnknown { model } => text!(
                "The price of “{}” is not known, so a cost limit cannot be watched. Enter the price or set a token limit.",
                "Der Preis von „{}“ ist nicht bekannt, eine Kostengrenze lässt sich also nicht überwachen. Bitte den Preis \
                 eintragen oder eine Tokengrenze setzen.";
                model
            ),
            Self::Unexpected(what) => {
                text!("Something unexpected happened: {}.", "Etwas Unerwartetes ist geschehen: {}."; what)
            }
        }
    }

    /// The state of the run in the project.
    pub fn state(&self) -> AiState {
        match self {
            Self::Finished => AiState::Finished,
            Self::Stopped => AiState::Stopped,
            Self::Limit(limit) => AiState::LimitReached {
                what: match limit {
                    Limit::Cost => "cost".into(),
                    Limit::Tokens => "tokens".into(),
                },
            },
            Self::QuotaUsedUp { resets_at } => AiState::QuotaUsedUp { resets_at: resets_at.clone() },
            Self::Refused { explanation, .. } => {
                AiState::Refused { explanation: explanation.clone().unwrap_or_default(), text: self.explain() }
            }
            Self::NotSignedIn { .. } => AiState::NotSignedIn,
            Self::Offline { .. } => AiState::Offline,
            Self::OtherModel { asked, got } => AiState::OtherModel { asked: asked.clone(), got: got.clone() },
            Self::Unavailable { .. } => AiState::Unavailable,
            Self::NotPermitted { .. }
            | Self::NoSuchModel { .. }
            | Self::NotInstalled
            | Self::TooOld { .. }
            | Self::NotIsolated { .. }
            | Self::PriceUnknown { .. }
            | Self::ContextTooSmall { .. } => AiState::NotReady { text: self.explain() },
            Self::TooLong | Self::ToolsMisused | Self::Unexpected(_) => AiState::Failed { text: self.explain() },
        }
    }
}

/// Unix seconds as the time stamps of the project.
pub(crate) fn stamp(seconds: i64) -> Option<String> {
    let at = jiff::Timestamp::from_second(seconds).ok()?;
    Some(at.strftime("%Y-%m-%dT%H:%M:%SZ").to_string())
}

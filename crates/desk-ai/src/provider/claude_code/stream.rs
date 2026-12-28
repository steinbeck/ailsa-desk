//! What Claude Code says on its standard output, one JSON object per line, translated for the link.

use crate::event::PlanUse;
use crate::link::Link;
use crate::prices::{PriceList, Tokens};
use crate::stop::{StopCause, stamp};
use desk_core::text;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

/// Name of our server in Claude Code. Its tools are called `mcp__ailsa__…` there.
pub(super) const SERVER: &str = "ailsa";

/// What a line means for the one who drives the program.
#[derive(Debug, PartialEq)]
pub(super) enum Step {
    Nothing,
    /// The report at the beginning of each turn.
    Init(Value),
    /// The answer to a control request.
    Control {
        id: String,
        answer: Result<Value, String>,
    },
    /// The program asks us something; nobody here can answer.
    Asked {
        id: String,
    },
    /// A turn is over. The ids name our messages it dealt with.
    Ended {
        how: Result<(), StopCause>,
        messages: Vec<String>,
    },
}

pub(super) struct Reading {
    link: Arc<Link>,
    model: String,
    /// Text and thought under way: index of the block, part.
    parts: HashMap<u64, u64>,
    tokens: Tokens,
    /// Cost of this turn as computed here, replaced by the figure of the program at its end.
    turn_cost: f64,
    refusal: Option<(Option<String>, Option<String>)>,
    resets_at: Option<String>,
}

impl Reading {
    pub fn new(link: Arc<Link>, model: String) -> Self {
        Self {
            link,
            model,
            parts: HashMap::new(),
            tokens: Tokens::default(),
            turn_cost: 0.0,
            refusal: None,
            resets_at: None,
        }
    }

    pub fn take(&mut self, m: &Value) -> Step {
        let word = |v: &Value| v.as_str().unwrap_or_default().to_owned();
        match m["type"].as_str().unwrap_or_default() {
            "system" => return self.system(m),
            "stream_event" => self.piece(&m["event"]),
            "assistant" => self.assistant(m),
            "user" if m["refusal_retry"] == true => self.link.notice(text!(
                "The safety filter stopped an answer; the same model tries once more.",
                "Der Sicherheitsfilter hat eine Antwort angehalten; dasselbe Modell versucht es noch einmal."
            )),
            "rate_limit_event" => self.plan(&m["rate_limit_info"]),
            "control_response" => {
                let r = &m["response"];
                let answer = if r["subtype"] == "success" { Ok(r["response"].clone()) } else { Err(word(&r["error"])) };
                return Step::Control { id: word(&r["request_id"]), answer };
            }
            "control_request" => return Step::Asked { id: word(&m["request_id"]) },
            "result" => return self.ended(m),
            _ => {}
        }
        Step::Nothing
    }

    fn system(&mut self, m: &Value) -> Step {
        let word = |name: &str| m[name].as_str().map(|s| self.link.foreign(s));
        match m["subtype"].as_str().unwrap_or_default() {
            "init" => return Step::Init(m.clone()),
            "api_retry" => {
                let number = |name: &str| m[name].as_u64().and_then(|n| u32::try_from(n).ok()).unwrap_or(0);
                let why = match m["error"].as_str().unwrap_or_default() {
                    "rate_limit" => text!("too many requests at once", "zu viele Anfragen auf einmal"),
                    "overloaded" => text!("the service is overloaded", "der Dienst ist überlastet"),
                    _ if m["error_status"].is_null() => text!("no connection", "keine Verbindung"),
                    _ => text!("the service has a problem", "der Dienst hat ein Problem"),
                };
                let wait = Duration::from_millis(m["retry_delay_ms"].as_u64().unwrap_or(0));
                self.link.retrying(number("attempt"), number("max_retries") + 1, wait, why);
            }
            "model_refusal_no_fallback" => {
                self.refusal = Some((word("api_refusal_category"), word("api_refusal_explanation")));
            }
            // Switched off in our settings. Should it happen all the same, the run ends here.
            "model_refusal_fallback" => {
                let got = m["fallback_model"].as_str().unwrap_or("another model");
                let _ = self.link.check_model(got);
            }
            _ => {}
        }
        Step::Nothing
    }

    /// A piece of an answer, in the format of the Claude API.
    fn piece(&mut self, event: &Value) {
        let index = event["index"].as_u64().unwrap_or(0);
        match event["type"].as_str().unwrap_or_default() {
            "message_start" => {
                self.tokens = Tokens::default();
                self.parts.clear();
                self.count(&event["message"]["usage"]);
                let _ = self.link.check_model(event["message"]["model"].as_str().unwrap_or_default());
                // The program asks the service by itself; this is the first sign that it has done so.
                self.link.turn_begins();
            }
            "content_block_start" => {
                self.parts.insert(index, self.link.next_part());
                self.announce(&event["content_block"]);
            }
            "content_block_delta" => {
                let Some(part) = self.parts.get(&index).copied() else { return };
                let delta = &event["delta"];
                self.link.text(part, delta["text"].as_str().unwrap_or_default());
                self.link.thought(part, delta["thinking"].as_str().unwrap_or_default());
            }
            "message_delta" => self.count(&event["usage"]),
            "message_stop" => {
                let cost = PriceList::shipped().model(&self.model).map(|m| m.cost(&self.tokens));
                self.turn_cost += cost.unwrap_or(0.0);
                self.link.used(&self.tokens, cost);
                self.tokens = Tokens::default();
            }
            _ => {}
        }
    }

    fn announce(&self, block: &Value) {
        if let (Some("tool_use"), Some(id)) = (block["type"].as_str(), block["id"].as_str()) {
            self.link.announce(id);
        }
    }

    fn count(&mut self, usage: &Value) {
        let set = |to: &mut u64, from: &Value| {
            if let Some(n) = from.as_u64() {
                *to = n;
            }
        };
        set(&mut self.tokens.input, &usage["input_tokens"]);
        set(&mut self.tokens.output, &usage["output_tokens"]);
        set(&mut self.tokens.cache_read, &usage["cache_read_input_tokens"]);
        let created = &usage["cache_creation"];
        if created.is_object() {
            set(&mut self.tokens.cache_write_5m, &created["ephemeral_5m_input_tokens"]);
            set(&mut self.tokens.cache_write_1h, &created["ephemeral_1h_input_tokens"]);
        } else if self.tokens.cache_write_1h == 0 {
            set(&mut self.tokens.cache_write_5m, &usage["cache_creation_input_tokens"]);
        }
    }

    /// A complete message. The pieces were shown already; this is for the record.
    fn assistant(&mut self, m: &Value) {
        let message = &m["message"];
        let model = message["model"].as_str().unwrap_or_default();
        // Claude Code reports its own errors as messages of a model of this name; the end of the turn says what it was.
        if model == "<synthetic>" {
            return;
        }
        if self.link.check_model(model).is_err() {
            return;
        }
        for block in message["content"].as_array().into_iter().flatten() {
            self.announce(block);
            self.link.text_done(block["text"].as_str().unwrap_or_default());
            self.link.thought_done(block["thinking"].as_str().unwrap_or_default());
        }
        if m["aborted"] == true {
            for part in self.parts.values() {
                self.link.withdraw(*part);
            }
        }
    }

    fn plan(&mut self, info: &Value) {
        let resets = |v: &Value| v.as_i64().and_then(stamp);
        let extra = info["isUsingOverage"] == true;
        if info["status"] == "rejected" {
            self.resets_at = resets(&info["resetsAt"]);
        }
        let windows = info["unifiedWindows"].as_object();
        for (name, w) in windows.into_iter().flatten() {
            self.link.plan(PlanUse {
                window: name.clone(),
                used: w["utilization"].as_f64(),
                resets_at: resets(&w["resetsAt"]),
                paid_extra: extra,
            });
        }
        if windows.is_none() {
            self.link.plan(PlanUse {
                window: info["rateLimitType"].as_str().unwrap_or("plan").to_owned(),
                used: info["utilization"].as_f64(),
                resets_at: resets(&info["resetsAt"]),
                paid_extra: extra,
            });
        }
    }

    fn ended(&mut self, m: &Value) -> Step {
        // The program also counts what we do not see, such as repeated attempts.
        let reported: Option<f64> = m["model_usage_since_last_result"]
            .as_object()
            .map(|models| models.values().filter_map(|u| u["costUSD"].as_f64()).sum());
        let ours = std::mem::take(&mut self.turn_cost);
        if let Some(reported) = reported.filter(|r| (r - ours).abs() > 1e-9) {
            self.link.change_usage(|usage| {
                if let Some(sum) = &mut usage.cost_usd {
                    *sum = (*sum - ours + reported).max(0.0);
                }
            });
        }
        let messages = m["user_message_uuids"].as_array().into_iter().flatten();
        let messages = messages.filter_map(|id| id.as_str().map(str::to_owned)).collect();
        Step::Ended { how: self.judge(m), messages }
    }

    /// Why a turn ended. An error can come with the subtype `success`, so everything is looked at.
    fn judge(&mut self, m: &Value) -> Result<(), StopCause> {
        let said = m["result"].as_str().or_else(|| m["errors"][0].as_str()).unwrap_or_default();
        let said = self.link.foreign(said);
        if m["stop_reason"] == "refusal" || self.refusal.is_some() {
            let (category, explanation) = self.refusal.take().unwrap_or_default();
            return Err(StopCause::Refused { category, explanation });
        }
        match m["subtype"].as_str().unwrap_or_default() {
            "success" if m["is_error"] != true => {
                return if m["stop_reason"] == "max_tokens" { Err(StopCause::TooLong) } else { Ok(()) };
            }
            "error_max_budget_usd" => return Err(StopCause::Limit(crate::stop::Limit::Cost)),
            _ => {}
        }
        let error = m["api_error"].as_str().unwrap_or_default();
        let status = m["api_error_status"].as_u64().and_then(|s| u16::try_from(s).ok());
        let terminal = m["terminal_reason"].as_str().unwrap_or_default();
        Err(match (error, status) {
            _ if terminal.starts_with("aborted") => StopCause::Stopped,
            _ if terminal == "prompt_too_long" => StopCause::TooLong,
            ("usage_limit_reached", _) => StopCause::QuotaUsedUp { resets_at: self.resets_at.take() },
            ("no_credential", _) | (_, Some(401)) => StopCause::NotSignedIn { detail: said },
            ("connection_failed", _) => StopCause::Offline { host: "api.anthropic.com".into() },
            (_, Some(402)) => StopCause::QuotaUsedUp { resets_at: None },
            (_, Some(400)) if said.contains("Credit balance") => StopCause::QuotaUsedUp { resets_at: None },
            (_, Some(403)) => StopCause::NotPermitted { detail: said },
            (_, Some(404)) => StopCause::NoSuchModel { model: self.model.clone() },
            (_, Some(429)) if self.resets_at.is_some() => StopCause::QuotaUsedUp { resets_at: self.resets_at.take() },
            (_, Some(s)) if s == 429 || s >= 500 => StopCause::Unavailable { status },
            _ if said.contains("Connection") => StopCause::Offline { host: "api.anthropic.com".into() },
            _ => StopCause::Unexpected(format!("Claude Code reports: {said}")),
        })
    }
}

/// Compares the report at the beginning with what we asked for. Anything more or less than our tools is a reason not to
/// start: a hook, a foreign server or a shell would act without the user knowing.
pub(super) fn check_init(init: &Value, tools: &[String], user_settings: bool) -> Result<(), String> {
    let names = |field: &str| -> Vec<String> {
        init[field].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_owned)).collect()
    };
    let mut have = names("tools");
    let mut want: Vec<String> = tools.iter().map(|t| format!("mcp__{SERVER}__{t}")).collect();
    have.sort();
    want.sort();
    if let Some(extra) = have.iter().find(|t| !want.contains(t)) {
        return Err(format!("the tool {extra} is not ours"));
    }
    if let Some(missing) = want.iter().find(|t| !have.contains(t)) {
        return Err(format!("the tool {missing} is missing"));
    }
    for server in init["mcp_servers"].as_array().into_iter().flatten() {
        if server["name"] != SERVER {
            return Err(format!("the server {} is not ours", server["name"]));
        }
    }
    if let Some(command) = names("slash_commands").first().or(names("skills").first()) {
        return Err(format!("the command {command} is not ours"));
    }
    let foreign = init["plugins"].as_array().into_iter().flatten().find(|p| p["path"] != "builtin");
    if let Some(plugin) = foreign.filter(|_| !user_settings) {
        return Err(format!("the plugin {} is not ours", plugin["name"]));
    }
    Ok(())
}

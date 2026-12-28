//! The case without the reasons an AI gave: what a reviewer sees. The entries stay, and who made them; why they were made
//! would only lead the reviewer along the same path.

use desk_core::model::Entity;
use desk_core::state::{Change, State};
use serde_json::{Value, json};
use std::sync::Arc;

fn is_from_ai(origin: &Value) -> bool {
    origin.get("from").and_then(Value::as_str) == Some("ai")
}

/// Empties every reason that stands beside an origin that is an AI: `basis` beside `origin`, `kind_basis` beside
/// `kind_origin`. `found` becomes true if there was one.
fn silence(value: &mut Value, found: &mut bool) {
    match value {
        Value::Array(list) => list.iter_mut().for_each(|v| silence(v, found)),
        Value::Object(map) => {
            let prefixes: Vec<String> = map
                .iter()
                .filter(|(_, v)| is_from_ai(v))
                .filter_map(|(k, _)| k.strip_suffix("origin").map(str::to_owned))
                .collect();
            for prefix in prefixes {
                for name in ["basis", "reason", "support", "open"] {
                    if let Some(reason) = map.get_mut(&format!("{prefix}{name}")) {
                        *found = true;
                        *reason = match reason {
                            Value::Object(_) => json!({ "en": "", "de": "" }),
                            Value::Array(_) => json!([]),
                            _ => json!(""),
                        };
                    }
                }
            }
            map.values_mut().for_each(|v| silence(v, found));
        }
        _ => {}
    }
}

pub fn without_reasons(state: &State) -> State {
    let mut changes = Vec::new();
    for entity in state.entities() {
        let after = match entity.as_ref() {
            Entity::Note(note) if note.origin.is_from_ai() => None,
            entity => {
                let Ok(mut value) = serde_json::to_value(entity) else { continue };
                let mut found = false;
                silence(&mut value, &mut found);
                if !found {
                    continue;
                }
                // What cannot be read back is left out: better a gap than a reason that gets through.
                serde_json::from_value::<Entity>(value).ok().map(Arc::new)
            }
        };
        changes.push(Change { id: entity.id().clone(), before: Some(Arc::clone(entity)), after });
    }
    state.imagined(&changes).unwrap_or_default()
}

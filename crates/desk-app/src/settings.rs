//! What people set for the app as a whole. One readable file in the app's own folder, written as a whole; it never holds
//! secrets: a field that is not listed here is refused, and keys for AI services stay in the system's own store.

use crate::ai::services::AiSettings;
use crate::app::{App, lock};
use crate::why::because;
use desk_core::exec::Refusal;
use desk_core::text::{Language, Text};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use ts_rs::TS;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

/// Appearance of the area in which spectra are drawn.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum SpectraAppearance {
    /// Like the rest of the window.
    #[default]
    Same,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum Wheel {
    /// Intensity in 1D, contour level in 2D, as in Mnova, TopSpin and NMRium.
    #[default]
    Level,
    /// Zoom, as in CcpNmr; Shift + wheel changes the level.
    Zoom,
}

/// Limits of the search that follows every change. The limits of a search started on purpose belong to the project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, deny_unknown_fields)]
pub struct LiveLimits {
    pub on: bool,
    pub seconds: u32,
    pub solutions: u32,
}

impl Default for LiveLimits {
    fn default() -> Self {
        // Short, because the next change is never far.
        Self { on: true, seconds: 8, solutions: 3000 }
    }
}

/// Limits a new project starts with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, deny_unknown_fields)]
pub struct SearchLimits {
    pub seconds: u32,
    pub solutions: u32,
    pub combinations: u32,
}

impl Default for SearchLimits {
    fn default() -> Self {
        let usual = desk_core::model::SearchSettings::default();
        Self { seconds: usual.time_limit_s, solutions: usual.max_solutions, combinations: usual.max_combinations }
    }
}

/// Where the parts of the window are. Widths in CSS pixels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, deny_unknown_fields)]
pub struct Layout {
    pub left: u32,
    pub right: u32,
    pub left_open: bool,
    pub right_open: bool,
    /// The record below the candidates; folded, it shows its last line.
    pub record_open: bool,
}

impl Default for Layout {
    fn default() -> Self {
        Self { left: 240, right: 272, left_open: true, right_open: true, record_open: true }
    }
}

/// How far the tour through the example has come.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, deny_unknown_fields)]
pub struct Tour {
    /// Name of the step at which it was left; none if it is not going on.
    pub step: Option<String>,
    /// Somebody left it on purpose: it stays away until it is asked for.
    pub left: bool,
    pub finished: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(default, deny_unknown_fields)]
pub struct Updates {
    /// Look for a new version once a day. None: not asked yet, so the app keeps off the network and asks.
    pub check: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    /// None: the language of the system.
    pub language: Option<Language>,
    pub appearance: Appearance,
    pub spectra_appearance: SpectraAppearance,
    pub live: LiveLimits,
    pub search: SearchLimits,
    pub wheel: Wheel,
    /// Single letters choose tools while a spectrum or the cross table has the focus.
    pub letter_keys: bool,
    /// Keys changed by the user, by the name of the action. An empty text switches the key off.
    pub keys: BTreeMap<String, String>,
    pub updates: Updates,
    pub layout: Layout,
    pub tour: Tour,
    pub ai: AiSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: None,
            appearance: Appearance::default(),
            spectra_appearance: SpectraAppearance::default(),
            live: LiveLimits::default(),
            search: SearchLimits::default(),
            wheel: Wheel::default(),
            letter_keys: true,
            keys: BTreeMap::new(),
            updates: Updates::default(),
            layout: Layout::default(),
            tour: Tour::default(),
            ai: AiSettings::default(),
        }
    }
}

fn within(value: u32, from: u32, to: u32, en: &str, de: &str) -> Result<(), Refusal> {
    if (from..=to).contains(&value) {
        return Ok(());
    }
    Err(Refusal::invalid(Text::new(
        format!("{en} has to lie between {from} and {to}."),
        format!("{de} muss zwischen {from} und {to} liegen."),
    )))
}

impl Settings {
    fn check(&self) -> Result<(), Refusal> {
        within(self.live.seconds, 1, 120, "The time for the running count", "Die Zeit für die mitlaufende Suche")?;
        within(self.live.solutions, 10, 50_000, "The number of structures", "Die Zahl der Strukturen")?;
        within(self.search.seconds, 1, 86_400, "The time limit in seconds", "Die Zeitgrenze in Sekunden")?;
        within(self.search.solutions, 1, 200_000, "The number of assignments", "Die Zahl der Zuordnungen")?;
        within(self.search.combinations, 1, 10_000, "The number of combinations", "Die Zahl der Kombinationen")?;
        within(self.layout.left, 160, 1200, "The width", "Die Breite")?;
        within(self.layout.right, 160, 1200, "The width", "Die Breite")?;
        self.ai.check()
    }

    /// Takes over every part that makes sense and leaves the others as they are: a file from another version or one
    /// edited by hand must not cost the rest.
    fn lenient(raw: Value) -> Self {
        let mut good = Self::default();
        let Value::Object(raw) = raw else { return good };
        for (key, value) in raw {
            let patch = Value::Object(Map::from_iter([(key, value)]));
            if let Ok(next) = good.with(&patch) {
                good = next;
            }
        }
        good
    }

    /// These settings changed by a patch: only the fields it names, `null` returns a field to its usual value.
    pub fn with(&self, patch: &Value) -> Result<Self, Refusal> {
        let mut next = serde_json::to_value(self).map_err(|e| unreadable(&e))?;
        merge(&mut next, patch);
        let next: Self = serde_json::from_value(next).map_err(|e| unreadable(&e))?;
        next.check()?;
        Ok(next)
    }
}

/// JSON merge patch (RFC 7396): objects are merged, everything else is replaced, `null` removes.
fn merge(target: &mut Value, patch: &Value) {
    let Value::Object(patch) = patch else {
        *target = patch.clone();
        return;
    };
    if !target.is_object() {
        *target = Value::Object(Map::new());
    }
    let Value::Object(target) = target else { return };
    for (key, value) in patch {
        if value.is_null() {
            target.shift_remove(key);
        } else {
            merge(target.entry(key.clone()).or_insert(Value::Null), value);
        }
    }
}

fn unreadable(e: &serde_json::Error) -> Refusal {
    Refusal::invalid(because("This cannot be set: {}.", "Das lässt sich nicht einstellen: {}.", e))
}

/// The settings together with the file they are kept in.
pub struct Keeper {
    file: PathBuf,
    now: Mutex<Settings>,
}

impl Keeper {
    pub fn new(data: &Path) -> Self {
        let file = data.join("settings.json");
        let now = match std::fs::read(&file) {
            Ok(bytes) => match serde_json::from_slice::<Value>(&bytes) {
                Ok(raw) => Settings::lenient(raw),
                Err(_) => {
                    // Kept beside the new one, in case somebody edited it by hand and forgot a comma.
                    let _ = std::fs::rename(&file, data.join("settings.damaged.json"));
                    Settings::default()
                }
            },
            Err(_) => Settings::default(),
        };
        Self { file, now: Mutex::new(now) }
    }

    pub fn now(&self) -> Settings {
        lock(&self.now).clone()
    }

    fn change(&self, patch: &Value) -> Result<(Settings, Settings), Refusal> {
        self.exchange(|now| now.with(patch))
    }

    /// Changes settings from within the core.
    pub(crate) fn update(&self, work: impl FnOnce(&mut Settings) -> Result<(), Refusal>) -> Result<Settings, Refusal> {
        let (_, now) = self.exchange(|now| {
            let mut next = now.clone();
            work(&mut next)?;
            next.check()?;
            Ok(next)
        })?;
        Ok(now)
    }

    /// The settings before and after.
    fn exchange(
        &self,
        work: impl FnOnce(&Settings) -> Result<Settings, Refusal>,
    ) -> Result<(Settings, Settings), Refusal> {
        let mut now = lock(&self.now);
        let next = work(&now)?;
        if next != *now {
            write_whole(&self.file, &next).map_err(|e| Refusal {
                code: "storage".into(),
                text: because(
                    "The settings could not be saved: {}.",
                    "Die Einstellungen ließen sich nicht sichern: {}.",
                    &e,
                ),
            })?;
        }
        Ok((std::mem::replace(&mut *now, next.clone()), next))
    }
}

/// Writes a JSON file so that at every moment either the old or the new one is there.
pub(crate) fn write_whole(file: &Path, content: &impl Serialize) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let new = file.with_extension("json.new");
    let mut out = std::fs::File::create(&new)?;
    serde_json::to_writer_pretty(&mut out, content)?;
    out.write_all(b"\n")?;
    out.sync_all()?;
    drop(out);
    std::fs::rename(&new, file)
}

/// Changes settings and lets them take effect at once.
pub fn set(app: &Arc<App>, patch: &Value) -> Result<Settings, Refusal> {
    let (before, now) = app.settings.change(patch)?;
    if before.live != now.live {
        app.live.settle(app, &now.live);
    }
    if now.ai.visitors && !before.ai.visitors {
        app.ai_open_door()?;
    }
    Ok(now)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use serde_json::json;

    #[test]
    fn a_patch_changes_only_what_it_names() {
        let next = Settings::default().with(&json!({"live": {"on": false}, "keys": {"tool.peak": "P"}})).unwrap();
        assert!(!next.live.on);
        assert_eq!(next.live.seconds, LiveLimits::default().seconds);
        let back = next.with(&json!({"keys": {"tool.peak": null}, "language": "de"})).unwrap();
        assert!(back.keys.is_empty());
        assert_eq!(back.language, Some(Language::De));
        assert_eq!(back.with(&json!({"language": null})).unwrap().language, None);
    }

    #[test]
    fn unknown_fields_and_senseless_values_are_refused() {
        // A key for an AI service must not end up in a readable file by mistake.
        assert!(Settings::default().with(&json!({"api_key": "secret"})).is_err());
        assert!(Settings::default().with(&json!({"live": {"token": "secret"}})).is_err());
        let service = |more: Value| json!({"ai": {"services": {"claude_api": more}}});
        assert!(Settings::default().with(&service(json!({"key": "secret"}))).is_err());
        assert!(Settings::default().with(&service(json!({"way": {"key": "secret"}}))).is_err());
        for address in ["https://me:secret@x.org", "https://x.org/?key=secret", "x.org", "https://"] {
            let way = json!({"way": {"by": "claude_api", "address": address}});
            assert!(Settings::default().with(&service(way)).is_err(), "{address}");
        }
        let way = json!({"way": {"by": "claude_api", "address": "https://gateway.x.org/claude"}});
        assert!(Settings::default().with(&service(way)).is_ok());
        assert!(Settings::default().with(&json!({"ai": {"limits": {"usd": -1.0}}})).is_err());
        assert!(Settings::default().with(&json!({"live": {"seconds": 0}})).is_err());
        assert!(Settings::default().with(&json!({"appearance": "pink"})).is_err());
    }

    #[test]
    fn settings_survive_a_restart_and_a_damaged_file() {
        let folder = tempfile::tempdir().unwrap();
        let keeper = Keeper::new(folder.path());
        keeper.change(&json!({"appearance": "dark", "live": {"seconds": 20}})).unwrap();
        assert_eq!(Keeper::new(folder.path()).now(), keeper.now());

        let file = folder.path().join("settings.json");
        std::fs::write(&file, r#"{"appearance": "dark", "from_the_future": 1, "live": {"seconds": "many"}}"#).unwrap();
        let read = Keeper::new(folder.path()).now();
        assert_eq!((read.appearance, read.live), (Appearance::Dark, LiveLimits::default()));

        std::fs::write(&file, "{ not json").unwrap();
        assert_eq!(Keeper::new(folder.path()).now(), Settings::default());
        assert!(folder.path().join("settings.damaged.json").exists());
    }
}

//! Where Claude Code is, which version it is, and whether the user is signed in there.
//!
//! The app uses the installation of the user as it is. It never reads the credentials; it asks the program.

use crate::folder::own;
use crate::provider::Readiness;
use crate::stop::StopCause;
use process_wrap::tokio::{CommandWrap, KillOnDrop};
use serde::Deserialize;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

/// First version with every switch we rely on (`CLAUDE_CODE_DISABLE_MODEL_ACCESS_FALLBACK` came last).
pub const NEEDED: [u64; 3] = [2, 1, 285];

/// What the search depends on, so that every system can be tested on every system.
#[derive(Debug, Clone, Default)]
pub struct Surroundings {
    pub windows: bool,
    pub home: Option<PathBuf>,
    /// `%APPDATA%`
    pub app_data: Option<PathBuf>,
    pub path: Vec<PathBuf>,
}

impl Surroundings {
    pub fn here() -> Self {
        let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
        let windows = cfg!(windows);
        Self {
            windows,
            home: var(if windows { "USERPROFILE" } else { "HOME" }).map(PathBuf::from),
            app_data: var("APPDATA").map(PathBuf::from),
            path: var("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default(),
        }
    }

    /// Places to look at: the search path, then where installers put it. An app started from the desktop does not have the
    /// search path of the terminal. Whoever names a place means that one: another installation may have another account.
    pub fn candidates(&self, chosen: Option<&Path>) -> Vec<PathBuf> {
        if let Some(chosen) = chosen {
            return vec![self.program(chosen)];
        }
        let mut found: Vec<PathBuf> = Vec::new();
        let names: &[&str] = if self.windows { &["claude.exe", "claude.cmd"] } else { &["claude"] };
        for folder in &self.path {
            found.extend(names.iter().map(|n| self.program(&folder.join(n))));
        }
        let mut known: Vec<PathBuf> = Vec::new();
        if let Some(home) = &self.home {
            if self.windows {
                known.push(home.join(r".local\bin\claude.exe"));
            } else {
                known.extend(
                    [".local/bin/claude", ".claude/local/claude", ".npm-global/bin/claude", ".volta/bin/claude"]
                        .map(|p| home.join(p)),
                );
            }
        }
        if self.windows {
            known.extend(self.app_data.iter().map(|a| a.join(r"npm\claude.cmd")));
        } else {
            known.extend(["/opt/homebrew/bin/claude", "/usr/local/bin/claude", "/usr/bin/claude"].map(PathBuf::from));
        }
        found.extend(known.iter().map(|p| self.program(p)));
        let mut seen = std::collections::HashSet::new();
        found.retain(|p| seen.insert(p.clone()));
        found
    }

    /// npm on Windows installs a batch file that starts the real program. Batch files treat quotes and empty arguments
    /// in their own way, so the real program is started directly.
    fn program(&self, path: &Path) -> PathBuf {
        let text = path.to_string_lossy();
        if self.windows && text.to_ascii_lowercase().ends_with(".cmd") {
            let folder = text.rfind(['\\', '/']).map_or("", |i| &text[..i]);
            return PathBuf::from(format!(r"{folder}\node_modules\@anthropic-ai\claude-code\bin\claude.exe"));
        }
        path.to_owned()
    }

    pub fn find(&self, chosen: Option<&Path>) -> Option<PathBuf> {
        self.candidates(chosen).into_iter().find(|p| p.is_file())
    }
}

/// Settings of a Claude Code session around us, left by it in the environment. They would change our own run: the app
/// may have been started from a terminal of Claude Code. Everything about accounts and services stays.
const NOT_OURS: [&str; 26] = [
    "CLAUDECODE",
    "CLAUDE_AUTO_BACKGROUND_TASKS",
    "CLAUDE_CODE_ATTACHED",
    "CLAUDE_CODE_CHILD_NOTES_DIR",
    "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_CODE_DISABLE_ADAPTIVE_THINKING",
    "CLAUDE_CODE_EFFORT_LEVEL",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_CODE_EXECPATH",
    "CLAUDE_CODE_EXPERIMENTAL_AGENT_TEAMS",
    "CLAUDE_CODE_MAX_OUTPUT_TOKENS",
    "CLAUDE_CODE_MAX_TURNS",
    "CLAUDE_CODE_MCP_ALLOWLIST_ENV",
    "CLAUDE_CODE_MESSAGING_SOCKET",
    "CLAUDE_CODE_MESSAGING_TOKEN",
    "CLAUDE_CODE_RESUME_INTERRUPTED_TURN",
    "CLAUDE_CODE_SAFE_MODE",
    "CLAUDE_CODE_SESSION_ATTENDED",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_SIMPLE",
    "CLAUDE_CODE_SKIP_PROMPT_HISTORY",
    "CLAUDE_CODE_STARTER_READS_FOLDER_SETTINGS",
    "CLAUDE_CODE_SUBAGENT_MODEL",
    "CLAUDE_EFFORT",
    "CLAUDE_PID",
    "MCP_SDK_GENERATION",
];

/// How the program is started: with what environment, and in which folder.
#[derive(Debug, Clone)]
pub struct Launch {
    pub program: PathBuf,
    /// Added to the environment of the app; for tests, which bring their own configuration folder and service.
    pub extra: Vec<(OsString, OsString)>,
}

impl Launch {
    /// A command without a window, without the settings of a surrounding session, in a folder that says nothing.
    pub(super) fn command(&self, arrange: impl FnOnce(&mut tokio::process::Command)) -> CommandWrap {
        let mut wrap = CommandWrap::with_new(&self.program, |c| {
            for name in NOT_OURS {
                c.env_remove(name);
            }
            c.envs(self.extra.iter().map(|(k, v)| (k, v)));
            c.current_dir(neutral_folder());
            arrange(c);
        });
        wrap.wrap(KillOnDrop);
        #[cfg(unix)]
        wrap.wrap(process_wrap::tokio::ProcessGroup::leader());
        #[cfg(windows)]
        {
            // CREATE_NO_WINDOW
            wrap.wrap(process_wrap::tokio::CreationFlags(0x0800_0000));
            wrap.wrap(process_wrap::tokio::JobObject);
        }
        wrap
    }

    /// Runs the program for a short answer: exit code and output.
    async fn short(&self, arguments: &[&str]) -> Result<(bool, String), StopCause> {
        let mut wrap = self.command(|c| {
            c.args(arguments).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
        });
        let child = wrap.spawn().map_err(|_| StopCause::NotInstalled)?;
        let output = tokio::time::timeout(Duration::from_secs(30), Box::into_pin(child.wait_with_output()))
            .await
            .map_err(|_| StopCause::Unexpected("Claude Code does not answer".into()))?
            .map_err(|_| StopCause::NotInstalled)?;
        Ok((output.status.success(), String::from_utf8_lossy(&output.stdout).into_owned()))
    }

    pub async fn version(&self) -> Result<String, StopCause> {
        let (_, text) = self.short(&["--version"]).await?;
        let version = text.split_whitespace().next().unwrap_or_default().to_owned();
        let Some(parts) = parse_version(&version) else {
            return Err(StopCause::Unexpected("the program named claude does not tell its version".into()));
        };
        if parts < NEEDED {
            return Err(StopCause::TooOld { found: version, needed: NEEDED.map(|n| n.to_string()).join(".") });
        }
        Ok(version)
    }

    /// Whether and how the user is signed in. Mail address and organisation are in the answer as well; they are not
    /// even read into memory of ours beyond this function.
    pub async fn account(&self) -> Result<Account, StopCause> {
        let (_, text) = self.short(&["auth", "status"]).await?;
        let account: Account = serde_json::from_str(&text)
            .map_err(|_| StopCause::Unexpected("Claude Code does not tell whether you are signed in".into()))?;
        if !account.logged_in {
            return Err(StopCause::NotSignedIn { detail: "not signed in to Claude Code".into() });
        }
        Ok(account)
    }
}

pub(super) fn parse_version(text: &str) -> Option<[u64; 3]> {
    let mut parts = text.split(['.', '-']).map(|p| p.parse().ok());
    Some([parts.next()??, parts.next()??, parts.next()??])
}

/// The answer of `claude auth status`, without anything personal.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    #[serde(default)]
    pub logged_in: bool,
    /// `claude.ai`, `api_key`, `api_key_helper`, `third_party`, `none`, …
    #[serde(default)]
    pub auth_method: String,
    #[serde(default)]
    pub subscription_type: Option<String>,
}

impl Account {
    pub fn is_plan(&self) -> bool {
        self.auth_method == "claude.ai"
    }

    /// Settings files the run has to read. A plan needs none. A key helper or a cloud service is set up in the user's
    /// own settings, and leaving them out would close that way to sign in.
    pub(super) fn setting_sources(&self) -> &'static str {
        if matches!(self.auth_method.as_str(), "claude.ai" | "api_key") { "" } else { "user" }
    }

    pub fn readiness(&self, version: String) -> Readiness {
        Readiness {
            version: Some(version),
            sign_in: Some(self.auth_method.clone()),
            plan: self.subscription_type.clone().filter(|_| self.is_plan()),
            billed: !self.is_plan(),
            models: Vec::new(),
        }
    }
}

/// Claude Code tells the model the folder it works in. Ours is empty and names neither the user nor the substance.
pub(super) fn neutral_folder() -> PathBuf {
    let variable = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let temp = std::env::temp_dir();
    for base in neutral_places(cfg!(windows), variable("ProgramData"), variable("HOME"), &temp) {
        // Someone else may have that name in a shared folder.
        for name in ["ailsa-desk-agent".to_owned(), format!("ailsa-desk-agent-{}", std::process::id())] {
            let folder = base.join(name);
            if own(&folder) {
                return folder;
            }
        }
    }
    temp
}

/// Where that folder may lie, best place first. The temporary folder of Windows is inside the folder of the account, which
/// is called like the person; on other systems that is so if somebody has set it that way.
fn neutral_places(windows: bool, shared: Option<PathBuf>, home: Option<PathBuf>, temp: &Path) -> Vec<PathBuf> {
    let mut places: Vec<PathBuf> = Vec::new();
    if windows {
        places.extend(shared);
    } else if home.is_some_and(|h| temp.starts_with(h)) {
        places.push("/tmp".into());
    }
    places.push(temp.to_owned());
    places
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_of_the_run_does_not_name_the_account() {
        let first = |windows, shared: Option<&str>, home: &str, temp: &str| {
            neutral_places(windows, shared.map(PathBuf::from), Some(home.into()), Path::new(temp)).remove(0)
        };
        let windows = first(true, Some(r"C:\ProgramData"), r"C:\Users\Ada", r"C:\Users\Ada\AppData\Local\Temp");
        assert_eq!(windows, PathBuf::from(r"C:\ProgramData"));
        assert_eq!(first(false, None, "/Users/ada", "/var/folders/x/T"), PathBuf::from("/var/folders/x/T"));
        assert_eq!(first(false, None, "/home/ada", "/home/ada/tmp"), PathBuf::from("/tmp"));
    }

    #[test]
    fn windows_places_end_in_a_real_program() {
        let s = Surroundings {
            windows: true,
            home: Some(r"C:\Users\Ada".into()),
            app_data: Some(r"C:\Users\Ada\AppData\Roaming".into()),
            path: vec![],
        };
        let all: Vec<String> = s.candidates(None).iter().map(|p| p.to_string_lossy().replace('/', r"\")).collect();
        assert_eq!(
            all,
            [
                r"C:\Users\Ada\.local\bin\claude.exe",
                r"C:\Users\Ada\AppData\Roaming\npm\node_modules\@anthropic-ai\claude-code\bin\claude.exe",
            ]
        );
        let chosen = s.candidates(Some(Path::new(r"D:\tools\claude.CMD")));
        assert_eq!(chosen[0].to_string_lossy(), r"D:\tools\node_modules\@anthropic-ai\claude-code\bin\claude.exe");
    }

    #[test]
    fn the_users_choice_is_the_only_one() {
        let s = Surroundings { home: Some("/home/ada".into()), path: vec!["/p".into()], ..Surroundings::default() };
        assert_eq!(s.candidates(Some(Path::new("/x/claude"))), ["/x/claude"].map(PathBuf::from));
        assert_eq!(s.candidates(None)[..2], ["/p/claude", "/home/ada/.local/bin/claude"].map(PathBuf::from));
    }

    #[test]
    fn versions_are_compared_as_numbers() {
        assert_eq!(parse_version("2.1.355"), Some([2, 1, 355]));
        assert!(parse_version("2.1.99").unwrap() < NEEDED);
        assert!(parse_version("2.1.285").unwrap() >= NEEDED);
        assert!(parse_version("2.10.0-beta").unwrap() > NEEDED);
        assert_eq!(parse_version("hello"), None);
    }

    #[test]
    fn no_way_to_sign_in_is_closed() {
        let account = |method: &str| Account {
            logged_in: true,
            auth_method: method.into(),
            subscription_type: Some("max".into()),
        };
        assert_eq!(account("claude.ai").setting_sources(), "");
        assert_eq!(account("api_key").setting_sources(), "");
        for method in ["api_key_helper", "third_party", "something new"] {
            assert_eq!(account(method).setting_sources(), "user", "{method}");
        }
        assert!(account("api_key").readiness("2.1.355".into()).billed);
        assert_eq!(account("api_key").readiness("2.1.355".into()).plan, None);
    }
}

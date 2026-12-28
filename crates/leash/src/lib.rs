//! Programs we start do not outlive us.
//!
//! Whoever is killed cannot clean up: an engine then goes on computing for nobody, for hours if need be. Linux and Windows
//! could tie a child to its parent, each in its own way, macOS cannot. So there is one way for all: a guard, our own program in
//! another role. It holds the other end of a pipe and hears about every program that starts and ends. The pipe closes when we
//! are gone, for whatever reason, and then the guard ends what is still running, and itself.
//!
//! One guard serves all programs. Starting one for each would double the time of an engine that needs ten milliseconds.

use std::collections::BTreeSet;
use std::io::{BufRead, Write};
use std::path::Path;
use std::process::{ChildStdin, Command, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The argument with which our own program becomes the guard; it then has to call [`guard`].
pub const COMMAND: &str = "guard";

static LINE: Mutex<Option<ChildStdin>> = Mutex::new(None);

fn line() -> MutexGuard<'static, Option<ChildStdin>> {
    LINE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Starts the guard. Without one the rest of this crate does nothing.
pub fn start(program: &Path) -> std::io::Result<()> {
    let mut command = Command::new(program);
    // It must not hold our own streams open, nor the folder we were started in.
    command.arg(COMMAND).current_dir(std::env::temp_dir());
    command.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(unix)]
    {
        // Ctrl-C in a terminal goes to a whole group. The guard has to be there after that.
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut guard = command.spawn()?;
    *line() = guard.stdin.take();
    // It ends after us; nobody waits for it.
    Ok(())
}

fn tell(what: &str) {
    let mut line = line();
    if let Some(guard) = line.as_mut()
        && guard.write_all(what.as_bytes()).is_err()
    {
        // Somebody ended the guard. We go on without.
        *line = None;
    }
}

/// A program on the leash. Let go of it when the program has ended.
#[derive(Debug)]
#[must_use = "the program is let go at once"]
pub struct Leash {
    id: u32,
    group: bool,
}

impl Leash {
    pub fn on(id: u32) -> Self {
        Self::hold(id, false)
    }

    /// For a program that leads a group of its own: everything it starts in turn ends with it. On Windows that holds for every
    /// program.
    pub fn on_group(id: u32) -> Self {
        Self::hold(id, true)
    }

    fn hold(id: u32, group: bool) -> Self {
        tell(&format!("+{}{id}\n", if group { "g" } else { "" }));
        Self { id, group }
    }
}

impl Drop for Leash {
    fn drop(&mut self) {
        tell(&format!("-{}{}\n", if self.group { "g" } else { "" }, self.id));
    }
}

/// The guard: listens until the other side is gone, then ends what is left.
pub fn guard(input: impl BufRead) {
    let mut running: BTreeSet<(bool, u32)> = BTreeSet::new();
    for line in input.lines() {
        let Ok(line) = line else { break };
        let read = |text: &str| {
            let group = text.starts_with('g');
            text.trim_start_matches('g').parse::<u32>().ok().map(|id| (group, id))
        };
        if let Some(program) = line.strip_prefix('+').and_then(read) {
            running.insert(program);
        } else if let Some(program) = line.strip_prefix('-').and_then(read) {
            running.remove(&program);
        }
    }
    for (group, id) in running {
        end(id, group);
    }
}

#[cfg(unix)]
fn pid(id: u32) -> Option<rustix::process::Pid> {
    // 0 and 1 are no programs of ours, whatever we were told.
    i32::try_from(id).ok().filter(|id| *id > 1).and_then(rustix::process::Pid::from_raw)
}

#[cfg(unix)]
fn end(id: u32, group: bool) {
    use rustix::process::{Signal, kill_process, kill_process_group};
    let Some(pid) = pid(id) else { return };
    let _ = if group { kill_process_group(pid, Signal::KILL) } else { kill_process(pid, Signal::KILL) };
}

#[cfg(windows)]
fn end(id: u32, _: bool) {
    let _ = system("taskkill").args(["/F", "/T", "/PID", &id.to_string()]).status();
}

/// A program of Windows itself, not one of that name from anywhere else.
#[cfg(windows)]
fn system(name: &str) -> Command {
    use std::os::windows::process::CommandExt;
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let mut command = Command::new(Path::new(&root).join("System32").join(format!("{name}.exe")));
    command.creation_flags(0x0800_0000).stdin(Stdio::null()).stderr(Stdio::null());
    command
}

/// Whether there is a program with this number. If that cannot be found out, there is.
#[cfg(unix)]
pub fn is_running(id: u32) -> bool {
    let Some(pid) = pid(id) else { return false };
    !matches!(rustix::process::test_kill_process(pid), Err(e) if e == rustix::io::Errno::SRCH)
}

#[cfg(windows)]
pub fn is_running(id: u32) -> bool {
    let filter = format!("PID eq {id}");
    let output = system("tasklist").args(["/FI", &filter, "/FO", "CSV", "/NH"]).output();
    // `"lsd.exe","1234","Console",...` or a sentence in the language of the system.
    output.map_or(true, |o| String::from_utf8_lossy(&o.stdout).contains(&format!("\"{id}\"")))
}

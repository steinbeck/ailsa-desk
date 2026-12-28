//! Starting and stopping the programs behind the engines.

use leash::Leash;
use std::ffi::OsStr;
use std::io::Read;
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

/// A running program. It ends at the latest with us, see the crate `leash`.
pub(crate) struct Started {
    child: Child,
    _leash: Leash,
}

impl Deref for Started {
    type Target = Child;
    fn deref(&self) -> &Child {
        &self.child
    }
}

impl DerefMut for Started {
    fn deref_mut(&mut self) -> &mut Child {
        &mut self.child
    }
}

/// Starts a program in a folder, without a window, with its output to be read by the caller.
pub(crate) fn start(program: &Path, arguments: &[impl AsRef<OsStr>], folder: &Path) -> std::io::Result<Started> {
    let mut command = Command::new(absolute(program));
    command.args(arguments).current_dir(folder).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let child = command.spawn()?;
    let leash = Leash::on(child.id());
    Ok(Started { child, _leash: leash })
}

fn absolute(program: &Path) -> PathBuf {
    std::path::absolute(program).unwrap_or_else(|_| program.to_owned())
}

pub(crate) fn end(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// Reads a stream to its end in a thread of its own, keeping only the end of very long output.
pub(crate) fn collect(mut stream: impl Read + Send + 'static) -> std::thread::JoinHandle<String> {
    const KEEP: usize = 64 * 1024;
    std::thread::spawn(move || {
        let mut kept: Vec<u8> = Vec::new();
        let mut buffer = [0u8; 8192];
        while let Ok(n) = stream.read(&mut buffer) {
            if n == 0 {
                break;
            }
            kept.extend_from_slice(&buffer[..n]);
            if kept.len() > 2 * KEEP {
                kept.drain(..kept.len() - KEEP);
            }
        }
        String::from_utf8_lossy(&kept).into_owned()
    })
}

pub(crate) fn last_words(messages: &str) -> String {
    messages.lines().rev().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").chars().take(200).collect()
}

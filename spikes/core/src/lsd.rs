//! Start LSD as a separate program and report how many solutions it found.
use crate::{Out, python::quiet};
use serde_json::{Value, json};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Own input: an ester C5H10O2 with one long-range correlation. LSD 3.5.3 answers with 6 solutions.
const DEMO: &str = "MULT 1 C 2 0\nMULT 2 C 3 2\nMULT 3 C 3 2\nMULT 4 C 3 3\nMULT 5 C 3 3\nMULT 6 O 2 0\nMULT 7 O 3 0\n\
BOND 1 6\nHSQC 2 2\nHSQC 3 3\nHSQC 4 4\nHSQC 5 5\nHMBC 1 3\n";

pub fn run(
    out: &Out,
    lsd: Option<String>,
    input: Option<String>,
    timeout_ms: u64,
) -> Result<Value, String> {
    let exe = lsd
        .or_else(|| std::env::var("SPIKE_LSD").ok())
        .unwrap_or_else(|| if cfg!(windows) { "lsd.exe" } else { "lsd" }.into());
    let dir = std::env::temp_dir().join(
        format!("spike-lsd-{}-{:?}", std::process::id(), Instant::now())
            .replace([' ', '{', '}', ':', ','], ""),
    );
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("run.lsd"), input.as_deref().unwrap_or(DEMO))
        .map_err(|e| e.to_string())?;
    let log = std::fs::File::create(dir.join("run.log")).map_err(|e| e.to_string())?;
    let t0 = Instant::now();
    let mut child = quiet(Command::new(&exe).arg("run.lsd").current_dir(&dir))
        .stdin(Stdio::null())
        .stdout(log.try_clone().map_err(|e| e.to_string())?)
        .stderr(log)
        .spawn()
        .map_err(|e| format!("{exe}: {e}"))?;
    let mut last = Instant::now();
    let timed_out = loop {
        if child.try_wait().map_err(|e| e.to_string())?.is_some() {
            break false;
        }
        if t0.elapsed() > Duration::from_millis(timeout_ms) {
            let _ = child.kill();
            let _ = child.wait();
            break true;
        }
        if last.elapsed() > Duration::from_millis(200) {
            last = Instant::now();
            out.notify(
                "lsd.progress",
                json!({"ms": t0.elapsed().as_millis() as u64}),
            );
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let text = std::fs::read(dir.join("run.log"))
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    let _ = std::fs::remove_dir_all(&dir);
    // "6 solutions found." / "1 solution found."
    let n = text
        .lines()
        .find(|l| l.contains("solution") && l.contains("found"))
        .and_then(|l| l.split_whitespace().next()?.parse::<u64>().ok());
    let version = text
        .lines()
        .find(|l| l.starts_with("LSD-"))
        .unwrap_or("")
        .trim()
        .to_owned();
    match (timed_out, n) {
        (true, _) => Ok(
            json!({"state": "timeout", "version": version, "ms": t0.elapsed().as_millis() as u64}),
        ),
        (false, Some(n)) => Ok(
            json!({"state": "done", "solutions": n, "version": version, "ms": t0.elapsed().as_millis() as u64}),
        ),
        (false, None) => Err(format!(
            "LSD gave no count: {}",
            text.lines().last().unwrap_or("no output")
        )),
    }
}

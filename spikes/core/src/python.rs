//! One long-lived Python worker, JSON lines over stdio.
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Mutex;
use std::time::Instant;

const WORKER: &str = include_str!("worker.py");
static PY: Mutex<Option<(Child, ChildStdin, BufReader<ChildStdout>)>> = Mutex::new(None);

pub fn quiet(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: no console flashing up behind the app
    }
    cmd
}

pub fn call(python: Option<String>, values: Value) -> Result<Value, String> {
    let t0 = Instant::now();
    let mut slot = PY.lock().map_err(|e| e.to_string())?;
    let fresh = slot.is_none();
    if fresh {
        let exe = python
            .or_else(|| std::env::var("SPIKE_PYTHON").ok())
            .unwrap_or_else(|| if cfg!(windows) { "python" } else { "python3" }.into());
        let mut child = quiet(Command::new(&exe).args(["-I", "-u", "-c", WORKER]))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| format!("{exe}: {e}"))?;
        let (i, o) = (
            child.stdin.take().unwrap(),
            BufReader::new(child.stdout.take().unwrap()),
        );
        *slot = Some((child, i, o));
    }
    let (_, stdin, stdout) = slot.as_mut().unwrap();
    let mut line = String::new();
    let r = writeln!(stdin, "{}", json!({"values": values}))
        .and_then(|_| stdin.flush())
        .and_then(|_| stdout.read_line(&mut line));
    let parsed = r
        .ok()
        .and_then(|_| serde_json::from_str::<Value>(&line).ok());
    match parsed {
        Some(mut v) => {
            v["startedWorker"] = fresh.into();
            v["ms"] = (t0.elapsed().as_secs_f64() * 1e3).into();
            Ok(v)
        }
        None => {
            *slot = None;
            Err("the Python worker ended without an answer".into())
        }
    }
}

pub fn shutdown() {
    if let Ok(mut s) = PY.lock() {
        if let Some((mut c, stdin, _)) = s.take() {
            drop(stdin);
            let _ = c.wait();
        }
    }
}

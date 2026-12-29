//! The guard with programs that would run for a minute. This test plays the core: it writes to the guard and goes silent.
#![allow(clippy::unwrap_used, clippy::panic)]

use leash::{guard, is_running};
use std::io::Cursor;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// A program every system has that does nothing for a minute.
fn sleeper() -> Child {
    let mut command = if cfg!(windows) { Command::new("ping") } else { Command::new("sleep") };
    command.args(if cfg!(windows) { &["-n", "60", "127.0.0.1"][..] } else { &["60"][..] });
    command.stdin(Stdio::null()).stdout(Stdio::null()).spawn().unwrap()
}

fn ended(child: &mut Child) -> bool {
    let begin = Instant::now();
    while begin.elapsed() < Duration::from_secs(5) {
        if child.try_wait().unwrap().is_some() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

#[test]
fn what_is_still_running_is_ended_and_nothing_else() {
    let (mut held, mut let_go, mut unknown) = (sleeper(), sleeper(), sleeper());
    assert!(is_running(held.id()) && is_running(unknown.id()));
    // Nonsense in between must not harm anybody: neither 0, which would be our whole group, nor 1.
    let told =
        format!("+{0}\n+{1}\n-{1}\n+0\n+1\n+g0\n+g1\n+g\n+-1\n+x\n\n-{2}\n", held.id(), let_go.id(), unknown.id());
    guard(Cursor::new(told));
    assert!(ended(&mut held), "the program on the leash still runs");
    assert!(let_go.try_wait().unwrap().is_none() && unknown.try_wait().unwrap().is_none());
    assert!(!is_running(held.id()) && is_running(let_go.id()));
    for child in [&mut let_go, &mut unknown] {
        child.kill().unwrap();
        child.wait().unwrap();
    }
}

#[cfg(unix)]
#[test]
fn a_whole_group_ends_with_its_leader() {
    use std::io::Read;
    use std::os::unix::process::CommandExt;
    // The shell leads the group and tells the number of the program it starts.
    let mut shell = Command::new("sh");
    shell.args(["-c", "sleep 60 & echo $!; wait"]).process_group(0).stdout(Stdio::piped());
    let mut shell = shell.spawn().unwrap();
    let mut number = String::new();
    let mut output = shell.stdout.take().unwrap();
    while !number.ends_with('\n') {
        let mut one = [0];
        output.read_exact(&mut one).unwrap();
        number.push(char::from(one[0]));
    }
    let inner: u32 = number.trim().parse().unwrap();
    assert!(is_running(inner));
    guard(Cursor::new(format!("+g{}\n", shell.id())));
    assert!(ended(&mut shell));
    let begin = Instant::now();
    while is_running(inner) {
        assert!(begin.elapsed() < Duration::from_secs(5), "what the program started still runs");
        std::thread::sleep(Duration::from_millis(20));
    }
}

//! Says at build time whether Claude Code is installed here. The test harness can only call a test skipped if it is known
//! before it starts; a test that finds out later and returns counts as passed, though nothing was tested.

use std::path::PathBuf;

fn main() {
    println!("cargo:rustc-check-cfg=cfg(claude_code_is_here)");
    println!("cargo:rerun-if-env-changed=PATH");
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    let windows = cfg!(windows);
    let mut places: Vec<PathBuf> = var("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    let home = var(if windows { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
    places.extend(home.map(|h| h.join(".local").join("bin")));
    if !windows {
        places.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    }
    // Shorter than the search of the app. If the two ever disagree, the test fails instead of passing over it.
    let names: &[&str] = if windows { &["claude.exe", "claude.cmd"] } else { &["claude"] };
    let candidates = places.iter().flat_map(|p| names.iter().map(|n| p.join(n)));
    let found = candidates.into_iter().find(|p| p.is_file());
    match found {
        Some(program) => {
            println!("cargo:rustc-cfg=claude_code_is_here");
            println!("cargo:rerun-if-changed={}", program.display());
        }
        // A file that is missing makes cargo look again at each build, so that an installation is noticed.
        None => println!("cargo:rerun-if-changed=claude-code-is-not-installed"),
    }
}

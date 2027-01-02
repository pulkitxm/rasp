#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::os::unix::process::ExitStatusExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

#[path = "support/signals.rs"]
mod signals;

const WAITS: &str =
    "trap 'echo ended > ended; exit 7' TERM INT HUP\necho up > up\nwhile true; do sleep 0.05; done";

fn install(program: &str) -> tempfile::TempDir {
    let top = tempfile::tempdir().unwrap();
    let own = Path::new(env!("CARGO_MANIFEST_DIR")).join("npm/rasp");
    let modules = top.path().join("node_modules/@pulkitxm");
    std::fs::create_dir_all(modules.join("rasp/bin")).unwrap();
    for file in ["bin/rasp", "platform.js", "package.json"] {
        _ = std::fs::copy(own.join(file), modules.join("rasp").join(file)).unwrap();
    }
    let system = match std::env::consts::OS {
        "macos" => "darwin",
        other => other,
    };
    let processor = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        _ => "x64",
    };
    let native = modules.join(format!("rasp-{system}-{processor}/bin"));
    std::fs::create_dir_all(&native).unwrap();
    let binary = native.join("rasp");
    std::fs::write(&binary, format!("#!/bin/sh\n{program}\n")).unwrap();
    std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o755)).unwrap();
    top
}

fn shim(top: &Path) -> Command {
    let mut command = Command::new("node");
    _ = command
        .arg(top.join("node_modules/@pulkitxm/rasp/bin/rasp"))
        .current_dir(top)
        .stdin(Stdio::null());
    command
}

fn run(program: &str, args: &[&str]) -> Output {
    let top = install(program);
    shim(top.path()).args(args).output().unwrap()
}

fn wait_for(path: &PathBuf) {
    let start = Instant::now();
    while !path.exists() {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "{}",
            path.display()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn the_shim_passes_arguments_output_and_the_exit_code() {
    let out = run("printf '%s|' \"$@\"\nexit 2", &["fmt", "a b", "--check"]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "fmt|a b|--check|");
    let killed = run("kill -KILL $$", &[]);
    assert_eq!(killed.status.signal(), Some(9));
}

#[test]
fn a_signal_to_the_shim_ends_rasp_and_waits_for_it() {
    signals::are_heard();
    for signal in ["-TERM", "-INT", "-HUP"] {
        let top = install(WAITS);
        let mut started = shim(top.path()).spawn().unwrap();
        wait_for(&top.path().join("up"));
        let sent = Command::new("kill")
            .args([signal, &started.id().to_string()])
            .status()
            .unwrap();
        assert!(sent.success());
        let status = started.wait().unwrap();
        let has_ended = top.path().join("ended").exists();
        assert!(has_ended, "{signal}: rasp runs on after the shim");
        assert_eq!(status.code(), Some(7), "{signal}");
    }
}

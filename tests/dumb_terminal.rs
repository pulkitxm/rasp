#![cfg(unix)]

use std::io::Read as _;
use std::path::Path;

use portable_pty::{CommandBuilder, PtySize, native_pty_system};

fn shown(project: &Path, script: &str, until: &str) -> String {
    let pty = native_pty_system()
        .openpty(PtySize {
            rows: 24,
            cols: 80,
            pixel_width: 0,
            pixel_height: 0,
        })
        .unwrap();
    let mut command = CommandBuilder::new("/bin/sh");
    command.args(["-c", script, env!("CARGO_BIN_EXE_rasp")]);
    command.cwd(project);
    command.env("TERM", "dumb");
    command.env("RASP_CACHE_DIR", project.join("../cache"));
    command.env("RASP_NO_DAEMON", "1");
    for name in [
        "NO_COLOR",
        "FORCE_COLOR",
        "CLICOLOR_FORCE",
        "CI",
        "GITHUB_ACTIONS",
    ] {
        command.env_remove(name);
    }
    let mut child = pty.slave.spawn_command(command).unwrap();
    drop(pty.slave);
    let mut reader = pty.master.try_clone_reader().unwrap();
    let mut seen = Vec::new();
    let mut buffer = [0_u8; 4096];
    while !String::from_utf8_lossy(&seen).contains(until) {
        let read = reader.read(&mut buffer).unwrap_or(0);
        assert!(read > 0, "{}", String::from_utf8_lossy(&seen));
        seen.extend_from_slice(&buffer[..read]);
    }
    child.kill().unwrap();
    drop(child.wait().unwrap());
    String::from_utf8_lossy(&seen).into_owned()
}

#[test]
fn a_dumb_terminal_gets_text_without_codes() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("project");
    std::fs::create_dir_all(project.join(".git")).unwrap();
    std::fs::write(project.join("a.js"), "debugger;\n").unwrap();
    for (script, until) in [
        ("\"$0\" check; echo the end; read -r _", "the end"),
        ("exec \"$0\" watch", "checked the whole project"),
    ] {
        let seen = shown(&project, script, until);
        assert!(seen.contains("debug-leftovers"), "{seen:?}");
        assert!(!seen.contains('\u{1b}'), "{seen:?}");
    }
}

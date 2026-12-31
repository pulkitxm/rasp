#![allow(
    dead_code,
    reason = "each test file uses its own part of these helpers"
)]

use std::io::{Read as _, Write as _};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const AGENTS: [&str; 6] = [
    "AI_AGENT",
    "CLAUDECODE",
    "CODEX_THREAD_ID",
    "CURSOR_AGENT",
    "GEMINI_CLI",
    "OPENCODE",
];

pub(crate) fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

pub(crate) struct Project {
    folder: tempfile::TempDir,
}

impl Project {
    pub(crate) fn new(config: &str) -> Self {
        let project = Self {
            folder: tempfile::tempdir().unwrap(),
        };
        let root = project.root();
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(project.beside("bin")).unwrap();
        for args in [
            vec!["init", "-q", "-b", "main"],
            vec!["config", "user.email", "dev@example.com"],
            vec!["config", "user.name", "Dev"],
            vec!["config", "commit.gpgsign", "false"],
            vec!["config", "core.autocrlf", "false"],
        ] {
            drop(project.git(&args));
        }
        project.write(".gitignore", ".env*\nnode_modules\ndist\n");
        project.write("rasp.toml", config);
        drop(project.commit("First"));
        project
    }

    pub(crate) fn root(&self) -> PathBuf {
        self.folder.path().join("project")
    }

    pub(crate) fn beside(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    pub(crate) fn said(&self) -> String {
        std::fs::read_to_string(self.beside("log")).unwrap_or_default()
    }

    pub(crate) fn write(&self, path: &str, content: &str) {
        let path = self.root().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }

    pub(crate) fn program(&self, name: &str, script: &str) {
        let path = self.beside("bin").join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{script}")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    pub(crate) fn git(&self, args: &[&str]) -> String {
        git(&self.root(), args)
    }

    pub(crate) fn commit(&self, subject: &str) -> String {
        drop(self.git(&["add", "-A"]));
        drop(self.git(&["commit", "-q", "--allow-empty", "-m", subject]));
        self.git(&["rev-parse", "HEAD"])
    }

    pub(crate) fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        let old = std::env::var_os("PATH").unwrap_or_default();
        let path = std::iter::once(self.beside("bin")).chain(std::env::split_paths(&old));
        let log = self.beside("log").to_string_lossy().replace('\\', "/");
        _ = command
            .args(args)
            .current_dir(self.root())
            .env("NO_COLOR", "1")
            .env("PATH", std::env::join_paths(path).unwrap())
            .env("LOG", log);
        for name in AGENTS.iter().chain(&[
            "GITHUB_ACTIONS",
            "GITHUB_STEP_SUMMARY",
            "RASP_CACHE_DIR",
            "RASP_DEPLOY_BY",
            "RASP_HOOK",
            "RASP_RUNNING",
        ]) {
            _ = command.env_remove(name);
        }
        command
    }

    pub(crate) fn rasp(&self, args: &[&str]) -> (i32, String) {
        told(&self.command(args).output().unwrap())
    }

    pub(crate) fn passes(&self, args: &[&str]) -> String {
        let (code, said) = self.rasp(args);
        assert_eq!(code, 0, "rasp {args:?}: {said}");
        said
    }

    pub(crate) fn fails(&self, args: &[&str], code: i32) -> String {
        let (found, said) = self.rasp(args);
        assert_eq!(found, code, "rasp {args:?}: {said}");
        said
    }
}

pub(crate) fn told(out: &Output) -> (i32, String) {
    let said = text(&out.stdout) + &text(&out.stderr);
    (out.status.code().unwrap_or(-1), said)
}

pub(crate) fn git(folder: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(folder)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {}", text(&out.stderr));
    text(&out.stdout).trim().to_owned()
}

pub(crate) fn every_file(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut open = vec![folder.to_path_buf()];
    while let Some(folder) = open.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                open.push(path);
            } else {
                found.push(path);
            }
        }
    }
    found
}

pub(crate) fn serve(live: PathBuf) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/", listener.local_addr().unwrap());
    drop(std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else {
                continue;
            };
            let mut heard = Vec::new();
            let mut buffer = [0; 1024];
            while !heard.windows(4).any(|end| end == b"\r\n\r\n") {
                match stream.read(&mut buffer) {
                    Ok(read @ 1..) => heard.extend_from_slice(&buffer[..read]),
                    _ => break,
                }
            }
            let (status, body) = std::fs::read_to_string(&live).map_or_else(
                |_| ("404 Not Found", String::new()),
                |body| {
                    if body.contains("broken") {
                        ("500 Internal Server Error", body)
                    } else {
                        ("200 OK", body)
                    }
                },
            );
            let length = body.len();
            let answer = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}"
            );
            drop(stream.write_all(answer.as_bytes()));
        }
    }));
    address
}

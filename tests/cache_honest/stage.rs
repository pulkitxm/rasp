use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

const TOOL: &str = r#"#!/bin/sh
stop() {
  if [ -e "$LOG/$1" ]; then
    : > "$LOG/$1.reached"
    while [ -e "$LOG/$1" ]; do sleep 0.01; done
  fi
}
"#;

pub(crate) struct Stage {
    pub(crate) root: PathBuf,
    outside: PathBuf,
    env: Vec<(&'static str, PathBuf)>,
    tool: PathBuf,
    _dir: tempfile::TempDir,
}

impl Stage {
    pub(crate) fn new(files: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path().canonicalize().unwrap();
        let outside = top.join("outside");
        let root = top.join("above/project");
        for folder in [&outside.join("home"), &outside.join("log"), &root] {
            fs::create_dir_all(folder).unwrap();
        }
        let stage = Self {
            tool: outside.join("tool"),
            root,
            outside,
            env: Vec::new(),
            _dir: dir,
        };
        fs::write(stage.outside("stdin"), "").unwrap();
        for (path, text) in files {
            stage.write(path, text);
        }
        stage
    }

    pub(crate) fn tool(mut self, variable: &'static str, asked: &str, body: &str) -> Self {
        let log = self.mark("");
        let text = format!(
            "{TOOL}case \"$*\" in {asked} exit;; esac\necho run >> \"$LOG/runs\"\nstop before\n{body}\nstop after\n"
        )
        .replacen("\nstop() {", &format!("\nLOG='{}'\nstop() {{", log.display()), 1);
        fs::write(&self.tool, text).unwrap();
        fs::set_permissions(&self.tool, fs::Permissions::from_mode(0o755)).unwrap();
        self.env.push((variable, self.tool.clone()));
        self
    }

    pub(crate) fn outside(&self, name: &str) -> PathBuf {
        self.outside.join(name)
    }

    pub(crate) fn write(&self, path: &str, text: &str) {
        let path = self.root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    pub(crate) fn read(&self, path: &str) -> String {
        fs::read_to_string(self.root.join(path)).unwrap()
    }

    pub(crate) fn sh(&self, script: &str) {
        let status = Command::new("sh")
            .args(["-ec", script])
            .current_dir(&self.root)
            .status()
            .unwrap();
        assert!(status.success(), "{script}");
    }

    pub(crate) fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        _ = command
            .args(args)
            .current_dir(&self.root)
            .env("NO_COLOR", "1")
            .env("RASP_NO_DAEMON", "1")
            .env("RASP_CACHE_DIR", self.outside("cache"))
            .env("HOME", self.outside("home"))
            .env_remove("XDG_CONFIG_HOME")
            .env_remove("GITHUB_ACTIONS")
            .env_remove("RASP_NO_CACHE")
            .envs(self.env.iter().map(|(name, value)| (name, value)))
            .stdin(fs::File::open(self.outside("stdin")).unwrap())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    pub(crate) fn run(&self, args: &[&str]) -> String {
        said(&self.command(args).output().unwrap())
    }

    pub(crate) fn runs(&self) -> usize {
        let log = self.mark("runs");
        let runs = fs::read_to_string(&log).map_or(0, |text| text.lines().count());
        drop(fs::remove_file(log));
        runs
    }

    pub(crate) fn while_it_runs(&self, args: &[&str], change: &str, back: &str) -> String {
        for stop in ["before", "after"] {
            fs::write(self.mark(stop), "").unwrap();
        }
        let mut child = self.command(args).spawn().unwrap();
        for (stop, script) in [("before", change), ("after", back)] {
            self.reached(&mut child, stop);
            self.sh(script);
            fs::remove_file(self.mark(&format!("{stop}.reached"))).unwrap();
            fs::remove_file(self.mark(stop)).unwrap();
        }
        said(&child.wait_with_output().unwrap())
    }

    fn reached(&self, child: &mut Child, stop: &str) {
        let end = Instant::now() + Duration::from_mins(1);
        while !self.mark(&format!("{stop}.reached")).exists() {
            assert!(Instant::now() < end, "it never came to {stop}");
            assert!(child.try_wait().unwrap().is_none(), "it ended before {stop}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn mark(&self, name: &str) -> PathBuf {
        self.outside.join("log").join(name)
    }
}

pub(crate) fn said(output: &Output) -> String {
    [&output.stdout, &output.stderr]
        .map(|text| String::from_utf8_lossy(text).into_owned())
        .concat()
}

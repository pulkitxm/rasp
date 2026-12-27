use std::collections::BTreeSet;
use std::io::{BufRead as _, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Default)]
pub(crate) struct Summary {
    pub(crate) new: BTreeSet<String>,
    pub(crate) fixed: BTreeSet<String>,
    pub(crate) left: BTreeSet<String>,
    pub(crate) errors: Vec<String>,
    pub(crate) line: String,
}

impl Summary {
    pub(crate) fn has(&self, text: &str) -> bool {
        self.line.contains(text)
    }

    pub(crate) fn listed(&self) -> BTreeSet<String> {
        self.new.union(&self.left).cloned().collect()
    }

    pub(crate) fn names(&self, text: &str) -> bool {
        self.new
            .iter()
            .chain(&self.left)
            .any(|line| line.contains(text))
    }
}

pub(crate) struct Project {
    dir: tempfile::TempDir,
    pub(crate) root: PathBuf,
    cache: tempfile::TempDir,
}

impl Project {
    pub(crate) fn new(files: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("a project");
        std::fs::create_dir_all(root.join(".git/info")).unwrap();
        std::fs::write(root.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        let project = Self {
            root,
            dir,
            cache: tempfile::tempdir().unwrap(),
        };
        for (name, text) in files {
            project.write(name, text);
        }
        project
    }

    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    pub(crate) fn outside(&self) -> &Path {
        self.dir.path()
    }

    pub(crate) fn write(&self, name: &str, text: &str) {
        let path = self.path(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let saved = self.dir.path().join("being saved");
        std::fs::write(&saved, text).unwrap();
        std::fs::rename(saved, path).unwrap();
    }

    pub(crate) fn write_in_place(&self, name: &str, text: &str) {
        let path = self.path(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    pub(crate) fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.path(name)).unwrap()
    }

    pub(crate) fn reads(&self, name: &str, wanted: &str) -> bool {
        let text = std::fs::read_to_string(self.path(name));
        if cfg!(windows) && text.is_err() {
            return false;
        }
        text.unwrap() == wanted
    }

    pub(crate) fn rename(&self, from: &str, to: &str) {
        std::fs::rename(self.path(from), self.path(to)).unwrap();
    }

    pub(crate) fn remove(&self, name: &str) {
        std::fs::remove_file(self.path(name)).unwrap();
    }

    pub(crate) fn rasp(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rasp"));
        _ = command
            .args(args)
            .current_dir(&self.root)
            .env("NO_COLOR", "1")
            .env("RASP_CACHE_DIR", self.cache.path())
            .env("RASP_OFFLINE", "1")
            .env_remove("CARGO_TARGET_DIR")
            .env_remove("GITHUB_ACTIONS")
            .env_remove("CI");
        command
    }

    pub(crate) fn git(&self, args: &[&str]) {
        let output = Command::new("git")
            .args(["-c", "user.name=a", "-c", "user.email=a@example.com"])
            .args(args)
            .current_dir(&self.root)
            .env("GIT_CONFIG_GLOBAL", self.dir.path().join("none"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .output()
            .unwrap();
        assert!(output.status.success(), "{args:?} {output:?}");
    }

    pub(crate) fn watch(&self, args: &[&str]) -> Watch {
        self.watch_with(args, &[])
    }

    pub(crate) fn watch_with(&self, args: &[&str], env: &[(&str, &Path)]) -> Watch {
        let mut command = self.rasp(&["watch"]);
        _ = command.args(args).envs(env.iter().copied());
        Watch::start(command)
    }
}

pub(crate) struct Watch {
    child: Child,
    lines: Receiver<String>,
    pub(crate) seen: Vec<String>,
}

impl Watch {
    pub(crate) fn start(mut command: Command) -> Self {
        #[cfg(unix)]
        crate::signals::are_heard();
        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let (send, lines) = channel();
        let out = child.stdout.take().unwrap();
        let err = child.stderr.take().unwrap();
        let send_err = send.clone();
        drop(std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                drop(send.send(line));
            }
        }));
        drop(std::thread::spawn(move || {
            for line in BufReader::new(err).lines().map_while(Result::ok) {
                drop(send_err.send(format!("stderr {line}")));
            }
        }));
        Self {
            child,
            lines,
            seen: Vec::new(),
        }
    }

    #[cfg(unix)]
    pub(crate) fn pid(&self) -> u32 {
        self.child.id()
    }

    pub(crate) fn within(&mut self, patience: Duration) -> Option<Summary> {
        let end = Instant::now() + patience;
        let mut summary = Summary::default();
        loop {
            let line = match self
                .lines
                .recv_timeout(end.saturating_duration_since(Instant::now()))
            {
                Ok(line) => line,
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return None,
            };
            self.seen.push(line.clone());
            let (label, rest) = line.split_once(' ').unwrap_or((&line, ""));
            let rest = rest.trim_start().to_owned();
            match label {
                "new" => _ = summary.new.insert(rest),
                "fixed" => _ = summary.fixed.insert(rest),
                "left" => _ = summary.left.insert(rest),
                "error" | "stderr" => summary.errors.push(rest),
                "✗" | "✓" | "!" => {
                    summary.line = line;
                    return Some(summary);
                }
                _ => {}
            }
        }
    }

    pub(crate) fn next(&mut self) -> Summary {
        self.within(PATIENCE)
            .unwrap_or_else(|| panic!("no summary came\n{}", self.seen.join("\n")))
    }

    pub(crate) fn until(&mut self, wanted: impl Fn(&Summary) -> bool) -> Summary {
        let end = Instant::now() + PATIENCE;
        while let Some(summary) = self.within(end.saturating_duration_since(Instant::now())) {
            if wanted(&summary) {
                return summary;
            }
        }
        panic!("the expected summary never came\n{}", self.seen.join("\n"))
    }

    pub(crate) fn whole_project(&mut self) -> Summary {
        self.until(|summary| summary.has("checked the whole project"))
    }

    pub(crate) fn until_said(&mut self, text: &str) {
        let end = Instant::now() + PATIENCE;
        while !self.seen.iter().any(|line| line.contains(text)) {
            assert!(Instant::now() < end, "no {text}\n{}", self.seen.join("\n"));
            drop(self.within(Duration::from_millis(50)));
        }
    }

    pub(crate) fn quiet(&mut self, quiet: Duration) -> Vec<Summary> {
        let mut summaries = Vec::new();
        while let Some(summary) = self.within(quiet) {
            summaries.push(summary);
        }
        summaries
    }

    pub(crate) fn pass_over_what_came(&mut self) {
        self.seen.extend(self.lines.try_iter());
    }

    pub(crate) fn is_quiet_after(&mut self, most_runs: usize, quiet: Duration) -> bool {
        (0..=most_runs).any(|_| self.within(quiet).is_none())
    }

    pub(crate) fn next_and_quiet(&mut self, quiet: Duration) -> Vec<Summary> {
        let mut summaries = vec![self.next()];
        summaries.extend(self.quiet(quiet));
        summaries
    }

    #[cfg(unix)]
    pub(crate) fn signal(&self, name: &str) {
        let sent = Command::new("kill")
            .args([format!("-{name}"), self.pid().to_string()])
            .status()
            .unwrap();
        assert!(sent.success());
    }

    #[cfg(unix)]
    pub(crate) fn wait(&mut self) -> std::process::ExitStatus {
        let end = Instant::now() + PATIENCE;
        while Instant::now() < end {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("rasp watch did not stop\n{}", self.seen.join("\n"))
    }

    #[cfg(unix)]
    pub(crate) fn interrupt(&mut self) -> std::process::ExitStatus {
        self.signal("INT");
        self.wait()
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        drop(self.child.kill());
        drop(self.child.wait());
    }
}

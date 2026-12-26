use std::collections::BTreeSet;
use std::io::Read as _;
use std::os::unix::process::CommandExt as _;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::tools::{self, Depth, Fault, TOOLS};

const STUCK: Duration = Duration::from_secs(150);

pub(crate) const STUCK_CODE: i32 = -99;

pub(crate) struct Project {
    _dir: tempfile::TempDir,
    pub(crate) root: PathBuf,
    pub(crate) tools: PathBuf,
    pub(crate) cache: PathBuf,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Ran {
    pub(crate) code: Option<i32>,
    pub(crate) stdout: String,
    pub(crate) stderr: String,
}

impl Project {
    pub(crate) fn new() -> Self {
        let dir = tempfile::Builder::new().prefix("nfc").tempdir().unwrap();
        let base = dunce::canonicalize(dir.path()).unwrap();
        let [root, tools, cache] = ["project", "tools", "cache"].map(|name| base.join(name));
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::create_dir_all(&tools).unwrap();
        for jar in ["ktlint.jar", "checkstyle.jar", "pmd.jar", "chrome"] {
            std::fs::write(tools.join(jar), "jar").unwrap();
        }
        let project = Self {
            _dir: dir,
            root,
            tools,
            cache,
        };
        tools::describe_crate(&project.tools, &project.root);
        project.equip(Fault::None, Depth::EveryCall);
        project
    }

    pub(crate) fn equip(&self, fault: Fault, depth: Depth) {
        for tool in TOOLS {
            let path = self.tools.join(tool.name);
            if path.exists() {
                std::fs::remove_file(&path).unwrap();
            }
            tools::install(&self.tools, tool, fault, depth);
        }
    }

    pub(crate) fn write(&self, name: &str, bytes: impl AsRef<[u8]>) {
        let path = self.root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    pub(crate) fn append(&self, name: &str, text: &str) {
        let known = std::fs::read_to_string(self.root.join(name)).unwrap_or_default();
        self.write(name, known + text);
    }

    pub(crate) fn command(&self, args: &[&str], limits: Option<&str>) -> Command {
        let rasp = env!("CARGO_BIN_EXE_rasp");
        let mut command = limits.map_or_else(
            || Command::new(rasp),
            |limits| {
                let mut shell = Command::new("sh");
                _ = shell
                    .args(["-c", &format!("{limits} && exec \"$0\" \"$@\"")])
                    .arg(rasp);
                shell
            },
        );
        _ = command
            .args(args)
            .current_dir(&self.root)
            .env("NO_COLOR", "1")
            .env("HOME", &self.cache)
            .env("RASP_CACHE_DIR", &self.cache)
            .env("RASP_TOOLS_DIR", self.cache.join("tools"))
            .env("RASP_OFFLINE", "1")
            .env("RASP_NO_CACHE", "1")
            .env("RASP_NO_DAEMON", "1");
        for name in [
            "GITHUB_ACTIONS",
            "CI",
            "RUSTC_WRAPPER",
            "JAVA_HOME",
            "RASP_STRICT",
            "XDG_CONFIG_HOME",
            "XDG_CACHE_HOME",
        ] {
            _ = command.env_remove(name);
        }
        for tool in TOOLS {
            _ = command.env(tool.variable, self.tools.join(tool.name));
        }
        for (name, jar) in [
            ("RASP_KTLINT", "ktlint.jar"),
            ("RASP_CHECKSTYLE", "checkstyle.jar"),
            ("RASP_PMD", "pmd.jar"),
        ] {
            _ = command.env(name, self.tools.join(jar));
        }
        command
    }

    pub(crate) fn without_tools(&self, command: &mut Command) {
        for tool in TOOLS {
            _ = command.env_remove(tool.variable);
        }
        for name in ["RASP_KTLINT", "RASP_CHECKSTYLE", "RASP_PMD"] {
            _ = command.env_remove(name);
        }
        _ = command.env("PATH", self.cache.join("bin"));
    }
}

pub(crate) fn run(command: &mut Command) -> Ran {
    let mut child = command
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let started = Instant::now();
    std::thread::scope(|scope| {
        let out = scope.spawn(move || {
            let mut bytes = Vec::new();
            drop(stdout.read_to_end(&mut bytes));
            String::from_utf8_lossy(&bytes).into_owned()
        });
        let err = scope.spawn(move || {
            let mut bytes = Vec::new();
            drop(stderr.read_to_end(&mut bytes));
            String::from_utf8_lossy(&bytes).into_owned()
        });
        let code = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status.code();
            }
            if started.elapsed() > STUCK {
                let group = format!("-{}", child.id());
                drop(Command::new("kill").args(["-KILL", "--", &group]).status());
                drop(child.wait());
                break Some(STUCK_CODE);
            }
            std::thread::sleep(Duration::from_millis(3));
        };
        Ran {
            code,
            stdout: out.join().unwrap(),
            stderr: err.join().unwrap(),
        }
    })
}

impl Ran {
    pub(crate) fn text(&self) -> String {
        format!("{}\n{}", self.stdout, self.stderr)
    }

    pub(crate) fn pieces(&self) -> BTreeSet<String> {
        fn leaves(value: &serde_json::Value, into: &mut BTreeSet<String>) {
            match value {
                serde_json::Value::String(text) => _ = into.insert(text.clone()),
                serde_json::Value::Array(items) => items.iter().for_each(|it| leaves(it, into)),
                serde_json::Value::Object(items) => items.values().for_each(|it| leaves(it, into)),
                _ => {}
            }
        }
        let mut pieces: BTreeSet<String> = self.stderr.lines().map(str::to_owned).collect();
        match serde_json::from_str(&self.stdout) {
            Ok(value) => leaves(&value, &mut pieces),
            Err(_) => pieces.extend(self.stdout.lines().map(str::to_owned)),
        }
        pieces
    }

    pub(crate) fn news(&self, healthy: &Self) -> String {
        let known = healthy.pieces();
        let fresh: Vec<String> = self.pieces().difference(&known).cloned().collect();
        fresh.join("\n")
    }
}

pub(crate) fn names(text: &str, word: &str) -> bool {
    let pieces: Vec<&str> = text.split(word).collect();
    pieces.windows(2).any(|around| match around {
        [before, after] => {
            !before.ends_with(char::is_alphanumeric) && !after.starts_with(char::is_alphanumeric)
        }
        _ => false,
    })
}

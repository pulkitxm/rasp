use std::collections::{BTreeMap, HashMap, HashSet};
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex, OnceLock};

use crate::areas::{Area, Command, Format, Subject};
use crate::configs;
use crate::run::{Project, Ran, STUCK_CODE, names, run};
use crate::table::{Reason, SILENT, impossible};
use crate::tools::{Depth, Fault};

const OVER_THE_LIMIT: u64 = 10_500_000;
const NAMED_AT_ONCE: usize = 18;
const LARGER_THAN_MEMORY: &str = "281474976710656";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Way {
    Plain,
    Tool(Fault, Depth),
    Config(usize),
    Limit(&'static str),
    Threads,
    Cache(&'static str),
    Ignored(&'static str),
}

pub(crate) struct Trial {
    command: Command,
    reason: Reason,
    format: Format,
    is_named: bool,
    way: Way,
}

struct Attempt {
    healthy: Option<Ran>,
    ran: Ran,
    changed: Vec<String>,
}

fn ways(command: Command, reason: Reason) -> Vec<Way> {
    let waits = matches!(
        command,
        Command::Lint | Command::Fmt | Command::FmtCheck | Command::Ci
    );
    let both = |fault| {
        [Depth::EveryCall, Depth::MainCall]
            .map(|depth| Way::Tool(fault, depth))
            .to_vec()
    };
    match reason {
        Reason::CannotStart => [Fault::Absent, Fault::NoStart]
            .map(|it| Way::Tool(it, Depth::EveryCall))
            .to_vec(),
        Reason::Fails => both(Fault::Fails),
        Reason::Killed => both(Fault::Killed),
        Reason::Hangs => vec![Way::Tool(Fault::Hangs, Depth::MainCall)],
        Reason::NoResult => [both(Fault::Garbage), both(Fault::Nothing)].concat(),
        Reason::HalfAResult => both(Fault::Half),
        Reason::LeavesOut => vec![Way::Tool(Fault::LeavesOut, Depth::MainCall)],
        Reason::Changes => vec![Way::Tool(Fault::Changes, Depth::MainCall)],
        Reason::BrokenConfig => vec![Way::Config(0), Way::Config(1)],
        Reason::OtherVersion => vec![Way::Config(0)],
        Reason::NoThread | Reason::NoMemory if !cfg!(target_os = "linux") => Vec::new(),
        Reason::NoThread => vec![Way::Threads],
        Reason::NoOpenFile if waits => vec![Way::Limit("ulimit -n 16")],
        Reason::NoOpenFile => vec![Way::Limit("ulimit -n 7")],
        Reason::NoMemory => ["ulimit -v 600000", "ulimit -v 1400000"]
            .map(Way::Limit)
            .to_vec(),
        Reason::BrokenCache => ["half", "garbage"].map(Way::Cache).to_vec(),
        Reason::Ignored => ["rasp.toml", ".gitignore", ".raspignore", "node_modules"]
            .map(Way::Ignored)
            .to_vec(),
        _ => vec![Way::Plain],
    }
}

impl Trial {
    pub(crate) fn all(command: Command, reason: Reason, format: Format) -> Vec<Self> {
        if command.args(format).is_none() {
            return Vec::new();
        }
        let is_text = format == Format::Text;
        let modes: &[bool] = match reason {
            Reason::Ignored => &[true],
            Reason::BrokenLink | Reason::Pipe => &[false, true],
            _ if reason.is_of_a_file() && is_text => &[false, true],
            _ => &[false],
        };
        let mut ways = ways(command, reason);
        let is_run_by_ci = matches!(reason, Reason::NoMemory | Reason::BrokenCache);
        if !is_text || command == Command::Ci && is_run_by_ci {
            ways.truncate(1);
        }
        modes
            .iter()
            .flat_map(|is_named| {
                ways.iter().map(move |way| Self {
                    command,
                    reason,
                    format,
                    is_named: *is_named,
                    way: *way,
                })
            })
            .collect()
    }

    pub(crate) fn run(&self) -> Vec<String> {
        let area = Area::of(self.command);
        let subjects: Vec<&Subject> = area
            .subjects
            .iter()
            .filter(|it| impossible(self.command, it, self.reason, self.is_named).is_none())
            .filter(|it| !matches!(self.way, Way::Config(at) if self.reason == Reason::BrokenConfig && configs::broken(self.command, it).len() <= at))
            .filter(|it| !matches!(self.way, Way::Tool(Fault::Nothing, _)) || !SILENT.contains(&it.engine))
            .collect();
        if subjects.is_empty() {
            return Vec::new();
        }
        let mut engines = HashSet::new();
        let subjects: Vec<&Subject> = subjects
            .into_iter()
            .filter(|it| {
                engines.insert(it.engine)
                    || self.format == Format::Text
                    || self.reason != Reason::TooLarge
            })
            .collect();
        let is_short = matches!(self.format, Format::Text | Format::Github);
        let size = if is_short {
            NAMED_AT_ONCE
        } else {
            subjects.len()
        };
        subjects
            .chunks(size)
            .flat_map(|subjects| self.try_all(&area, subjects))
            .collect()
    }

    fn try_all(&self, area: &Area, subjects: &[&Subject]) -> Vec<String> {
        let mut wrong = Vec::new();
        let together = self.attempt(area, subjects);
        let is_refused = together.ran.stdout.is_empty() && together.ran.code == Some(2);
        if is_refused && self.format != Format::Text {
            return wrong;
        }
        let unnamed = subjects
            .iter()
            .filter(|it| !self.is_told(&together, it))
            .count();
        if unnamed > 0 && unnamed == summed_up(&together.ran.stderr) {
            return wrong;
        }
        let mut engines = HashSet::new();
        let is_over = !matches!(together.ran.code, Some(0 | 1 | STUCK_CODE));
        if is_over && matches!(self.way, Way::Limit(_) | Way::Threads) {
            return wrong;
        }
        for subject in subjects {
            let is_new = engines.insert(subject.engine);
            if self.is_told(&together, subject)
                || (is_refused || self.format != Format::Text) && !is_new
            {
                continue;
            }
            let alone = self.attempt(area, &[subject]);
            if self.is_told(&alone, subject) {
                continue;
            }
            if !matches!(alone.ran.code, Some(0 | STUCK_CODE)) {
                continue;
            }
            let text = alone.ran.text().trim().replace('\n', " / ");
            wrong.push(format!(
                "{} | {:?} | {:?} | {:?} | named {} | {} = {} | {:?} {}",
                self.command.name(),
                self.reason,
                self.way,
                self.format,
                self.is_named,
                subject.file,
                subject.engine,
                alone.ran.code,
                text.chars().take(300).collect::<String>()
            ));
        }
        wrong
    }

    fn is_told(&self, attempt: &Attempt, subject: &Subject) -> bool {
        if attempt.ran.code == Some(STUCK_CODE) {
            return false;
        }
        let text = attempt
            .healthy
            .as_ref()
            .map_or_else(|| attempt.ran.text(), |healthy| attempt.ran.news(healthy));
        let is_ignored = self.reason == Reason::Ignored;
        names(&text, subject.file)
            || is_ignored && names(&text.to_lowercase(), subject.engine)
            || (self.reason.is_of_a_tool()
                || self.reason == Reason::OtherVersion
                || self.reason == Reason::BrokenConfig)
                && names(&text, subject.engine)
            || self.reason == Reason::BrokenConfig
                && configs::broken(self.command, subject)
                    .iter()
                    .any(|(name, _)| names(&text, name))
            || self.reason == Reason::OtherVersion
                && configs::version(self.command, subject)
                    .is_some_and(|(name, _)| names(&text, name))
            || self.command == Command::Fmt
                && attempt.changed.iter().any(|it| *it == self.place(subject))
    }

    fn attempt(&self, area: &Area, subjects: &[&Subject]) -> Attempt {
        let project = area.project(subjects);
        let files: Vec<String> = subjects.iter().map(|it| self.place(it)).collect();
        for subject in subjects {
            self.put(&project, subject);
        }
        let compares = self.reason.is_of_a_tool()
            && !matches!(
                self.reason,
                Reason::NotInstalled | Reason::NoDownload | Reason::Changes
            );
        let healthy = compares.then(|| self.healthy(area, subjects));
        self.prepare(&project, subjects);
        let before = contents(&project, &files);
        let named: Vec<&str> = files.iter().map(String::as_str).collect();
        let named = if self.is_named { named } else { Vec::new() };
        let first = self.go(&project, &named);
        if let Way::Cache(how) = self.way {
            spoil(&project.cache, how);
        }
        if matches!(self.way, Way::Cache(_)) && self.command == Command::Fmt {
            for (name, bytes) in &before {
                project.write(name, bytes);
            }
        }
        let ran = match self.reason {
            Reason::BrokenCache | Reason::Changes => self.go(&project, &named),
            _ => first,
        };
        let after = contents(&project, &files);
        let changed = before
            .iter()
            .filter(|(name, bytes)| after.get(*name) != Some(bytes))
            .map(|(name, _)| name.clone())
            .collect();
        Attempt {
            healthy,
            ran,
            changed,
        }
    }

    fn healthy(&self, area: &Area, subjects: &[&Subject]) -> Ran {
        type Known = Mutex<HashMap<String, Arc<OnceLock<Ran>>>>;
        static KNOWN: LazyLock<Known> = LazyLock::new(Known::default);

        let files: Vec<&str> = subjects.iter().map(|it| it.file).collect();
        let key = format!("{:?} {:?} {files:?}", self.command, self.format);
        let known = Arc::clone(KNOWN.lock().unwrap().entry(key).or_default());
        let run = || {
            let project = area.project(subjects);
            for subject in subjects {
                project.write(subject.file, &subject.good);
            }
            let ran = self.finish(
                &project,
                project.command(&self.command.args(self.format).unwrap(), None),
            );
            assert_eq!(ran.code, Some(0), "{}", ran.text());
            ran
        };
        known.get_or_init(run).clone()
    }

    pub(crate) const fn waits(&self) -> bool {
        matches!(
            self.reason,
            Reason::Hangs | Reason::NoDownload | Reason::NoOpenFile
        )
    }

    fn place(&self, subject: &Subject) -> String {
        match self.way {
            Way::Ignored("node_modules") => format!("node_modules/part/{}", subject.file),
            _ => subject.file.to_owned(),
        }
    }

    fn prepare(&self, project: &Project, subjects: &[&Subject]) {
        match self.way {
            Way::Tool(fault, depth) => {
                project.equip(fault, depth);
                if fault == Fault::Hangs && self.command == Command::Browser {
                    project.append("rasp.toml", "timeout = 2\n");
                }
                if fault == Fault::Hangs {
                    for name in ["rasp.toml", "pmd/rasp.toml"] {
                        project.append(name, "\n[limits]\ntimeout = 1\n");
                    }
                }
                if fault == Fault::Changes {
                    let is_fmt = matches!(self.command, Command::Fmt | Command::FmtCheck);
                    for subject in subjects {
                        let faulty = if is_fmt {
                            &subject.unformatted
                        } else {
                            &subject.marked
                        };
                        let name = Path::new(subject.file).file_name().unwrap();
                        let path = project
                            .tools
                            .join(format!("addition-{}", name.to_string_lossy()));
                        std::fs::write(path, added(faulty, &subject.good)).unwrap();
                    }
                }
            }
            Way::Config(at) => {
                for subject in subjects {
                    let config = if self.reason == Reason::OtherVersion {
                        configs::version(self.command, subject)
                    } else {
                        configs::broken(self.command, subject).get(at).copied()
                    };
                    if let Some((name, text)) = config {
                        project.write(name, text);
                    }
                }
            }
            Way::Ignored(name) => {
                let list: Vec<&str> = subjects.iter().map(|it| it.file).collect();
                match name {
                    "rasp.toml" if list == ["pmd/Other.java"] => {
                        project.append("pmd/rasp.toml", "\n[files]\nexclude = [\"Other.java\"]\n");
                    }
                    "rasp.toml" => project.write(name, format!("[files]\nexclude = {list:?}\n")),
                    "node_modules" => {}
                    _ => project.write(name, list.join("\n") + "\n"),
                }
            }
            _ => {}
        }
    }

    fn put(&self, project: &Project, subject: &Subject) {
        let place = self.place(subject);
        let (file, bad) = (place.as_str(), subject.bad.as_bytes());
        let path = project.root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        match self.reason {
            Reason::Unreadable if path.exists() => {}
            Reason::Unreadable => {
                project.write(file, bad);
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o0)).unwrap();
            }
            Reason::Folder => {
                let name = path.file_name().unwrap();
                std::fs::create_dir_all(&path).unwrap();
                std::fs::write(path.join(name), bad).unwrap();
            }
            Reason::BrokenLink => std::os::unix::fs::symlink("nowhere", &path).unwrap(),
            Reason::Pipe => {
                let made = std::process::Command::new("mkfifo").arg(&path).status();
                assert!(made.unwrap().success());
            }
            Reason::Empty => project.write(file, ""),
            Reason::NotUtf8 => project.write(file, [bad, b"\xff\xe9\n"].concat()),
            Reason::Bom => project.write(file, [b"\xef\xbb\xbf", bad].concat()),
            Reason::Nul => project.write(file, [bad, b"\0\n"].concat()),
            Reason::TooLarge => {
                project.write(file, bad);
                let file = std::fs::File::options().write(true).open(&path).unwrap();
                file.set_len(OVER_THE_LIMIT).unwrap();
            }
            Reason::Syntax => project.write(file, &subject.broken),
            Reason::NoResult | Reason::HalfAResult | Reason::LeavesOut => {
                let is_fmt = matches!(self.command, Command::Fmt | Command::FmtCheck);
                project.write(
                    file,
                    if is_fmt {
                        &subject.unformatted
                    } else {
                        &subject.marked
                    },
                );
            }
            Reason::Changes | Reason::BrokenConfig | Reason::OtherVersion => {
                project.write(file, &subject.good);
            }
            _ if self.reason.is_of_a_tool() => project.write(file, &subject.good),
            _ => project.write(file, bad),
        }
    }

    fn go(&self, project: &Project, files: &[&str]) -> Ran {
        let mut args = self.command.args(self.format).unwrap();
        args.extend(files);
        let limits = match self.way {
            Way::Limit(limits) => Some(limits),
            _ => None,
        };
        let mut command = project.command(&args, limits);
        match self.reason {
            Reason::NotInstalled => project.without_tools(&mut command),
            Reason::NoDownload => {
                project.without_tools(&mut command);
                _ = command
                    .env_remove("RASP_OFFLINE")
                    .env("RASP_TOOLS_MIRROR", "http://127.0.0.1:1");
            }
            Reason::NoThread => _ = command.env("RUST_MIN_STACK", LARGER_THAN_MEMORY),
            Reason::NoOpenFile => _ = command.env("RAYON_NUM_THREADS", "32"),
            Reason::BrokenCache | Reason::Changes => _ = command.env_remove("RASP_NO_CACHE"),
            _ => {}
        }
        self.finish(project, command)
    }

    fn finish(&self, project: &Project, mut command: std::process::Command) -> Ran {
        let mut ran = run(&mut command);
        if self.command == Command::Ci && self.format != Format::Text {
            ran.stdout = std::fs::read_to_string(project.root.join("report")).unwrap_or_default();
        }
        ran
    }
}

fn summed_up(text: &str) -> usize {
    text.split("warning: the same holds for ")
        .skip(1)
        .filter_map(|rest| rest.split(' ').next()?.parse::<usize>().ok())
        .sum()
}

fn added(text: &str, good: &str) -> String {
    let good: Vec<&str> = good.lines().collect();
    text.lines()
        .filter(|line| !good.contains(line))
        .fold(String::new(), |all, line| all + line + "\n")
}

fn contents(project: &Project, files: &[String]) -> BTreeMap<String, Vec<u8>> {
    files
        .iter()
        .filter_map(|file| {
            let path = project.root.join(file);
            let inner = path.join(path.file_name()?);
            let path = if inner.is_file() { inner } else { path };
            let is_file =
                std::fs::metadata(&path).is_ok_and(|it| it.is_file() && it.len() < OVER_THE_LIMIT);
            let bytes = std::fs::read(is_file.then_some(path)?).ok()?;
            Some((file.clone(), bytes))
        })
        .collect()
}

fn spoil(folder: &Path, how: &str) {
    for entry in std::fs::read_dir(folder).into_iter().flatten() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            spoil(&path, how);
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        let spoilt = match how {
            "half" => bytes[..bytes.len() >> 1].to_vec(),
            _ => bytes.iter().map(|byte| byte ^ 0x55).collect(),
        };
        std::fs::write(path, spoilt).unwrap();
    }
}

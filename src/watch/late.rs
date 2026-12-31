use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ffi::OsString;
use std::fmt::Write as _;
use std::os::unix::process::ExitStatusExt as _;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use notify_debouncer_mini::{DebouncedEvent, DebouncedEventBatch, DebouncedEventKind};

use super::tree::Stamp;
use super::{Engine, Message, Session, WatchArgs};
use crate::child::Finished;
use crate::config;
use crate::diagnostic::{Diagnostic, Severity};
use crate::engine;

const PATIENCE: Duration = Duration::from_mins(2);
const MOST_RUNS: usize = 1000;
const AT_ONCE: usize = 32;
const SOURCES: [&str; 9] = [
    "a.js", "b.js", "sub/c.js", "sub/d.py", "e.py", "f.sh", "sub/g.sh", "h.rb", "new/i.js",
];
const AGES: [u64; 4] = [1, 10, 10, 3600];
const TEXTS: [&str; 7] = [
    "one",
    "two",
    "three",
    ". ./g.sh",
    "fixme1",
    "fixme2  spaced",
    "four  spaced",
];
const CONFIGS: [(&str, &[&str]); 8] = [
    (
        "rasp.toml",
        &[
            "[rules]\ndebug-leftovers = \"off\"\n",
            "[files]\nexclude = [\"sub/**\"]\n",
        ],
    ),
    ("ruff.toml", &["line-length = 80\n", "line-length = 90\n"]),
    (
        "sub/ruff.toml",
        &["line-length = 70\n", "extend-exclude = [\"*\"]\n"],
    ),
    (
        ".oxlintrc.json",
        &["{}\n", "{ \"plugins\": [\"import\"] }\n"],
    ),
    (".rubocop.yml", &["A: 1\n", "A: 2\n"]),
    (".shellcheckrc", &["disable=1\n", "disable=2\n"]),
    (".gitignore", &["sub/\n", "a.js\n", "*.py\n"]),
    ("package.json", &["{ \"name\": \"p\" }\n"]),
];

static WORLDS: Mutex<BTreeMap<PathBuf, Arc<World>>> = Mutex::new(BTreeMap::new());

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Debug, Clone)]
struct Random(u64);

impl Random {
    const fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from((self.0 >> 16) & 0xffff).unwrap() % limit
    }

    fn one_in(&mut self, times: usize) -> bool {
        self.below(times) == 0
    }

    fn pick<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.below(all.len())]
    }
}

#[derive(Debug, Clone)]
enum Step {
    Save(String, String, How),
    SaveAgain(String, How),
    Remove(String),
    Rename(String, String),
    Tell(Vec<String>),
    TellOfLoss,
    Rest,
}

type File = (String, String, u64);
type Ambush = (&'static str, Vec<Step>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum How {
    InPlace,
    Replaced,
    Gone,
}

#[derive(Debug, Clone, Default)]
struct Untold {
    paths: BTreeSet<PathBuf>,
    is_lost: bool,
}

struct State {
    random: Random,
    plan: VecDeque<Step>,
    ambushes: VecDeque<Ambush>,
    untold: Untold,
    send: Option<Sender<Message>>,
    saved: BTreeSet<PathBuf>,
    texts: BTreeMap<PathBuf, BTreeSet<String>>,
    owed: BTreeSet<PathBuf>,
    faults: Vec<String>,
    log: Vec<String>,
}

pub(super) struct World {
    folder: tempfile::TempDir,
    root: PathBuf,
    is_calm: AtomicBool,
    runs: AtomicUsize,
    is_scripted: bool,
    can_forget_the_old_name: bool,
    state: Mutex<State>,
}

fn starting_files(random: &mut Random) -> Vec<File> {
    let mut files = Vec::new();
    for name in SOURCES {
        if !random.one_in(3) {
            let text = random.pick(&TEXTS).to_owned();
            files.push((name.to_owned(), text, random.pick(&AGES)));
        }
    }
    for (name, texts) in CONFIGS {
        if random.one_in(3) {
            let text = random.pick(texts).to_owned();
            files.push((name.to_owned(), text, random.pick(&AGES)));
        }
    }
    files
}

fn random_plan(random: &mut Random) -> VecDeque<Step> {
    let most = random.pick(&[10, 10, 10, 10, 40]);
    let steps = 2 + random.below(most);
    (0..steps)
        .map(|_| {
            let how = random.pick(&[How::InPlace, How::Replaced, How::Replaced, How::Gone]);
            if random.one_in(6) {
                let (name, texts) = random.pick(&CONFIGS);
                return if random.one_in(3) {
                    Step::Remove(name.to_owned())
                } else {
                    Step::Save(name.to_owned(), random.pick(texts).to_owned(), how)
                };
            }
            let few = &SOURCES[..=random.below(SOURCES.len())];
            let name = random.pick(few).to_owned();
            match random.below(12) {
                0..=4 => Step::Save(name, random.pick(&TEXTS).to_owned(), how),
                5..=7 => Step::SaveAgain(name, how),
                8 => Step::Remove(if random.one_in(6) {
                    "sub".to_owned()
                } else {
                    name
                }),
                9 | 10 => {
                    if random.one_in(5) {
                        Step::Rename("sub".to_owned(), "other".to_owned())
                    } else if random.one_in(4) {
                        Step::Rename("other".to_owned(), "sub".to_owned())
                    } else {
                        let extension = name.rsplit('.').next().unwrap();
                        let to = random.pick(&["a", "b", "sub/c", "z", "new/i", "e", "h"]);
                        Step::Rename(name.clone(), format!("{to}.{extension}"))
                    }
                }
                _ => Step::Rest,
            }
        })
        .collect()
}

fn is_about_the_walk(name: &str) -> bool {
    [".gitignore", ".git/info/exclude", "rasp.toml"].contains(&name)
}

fn age(path: &Path, by: Duration) {
    let Ok(file) = std::fs::File::options().append(true).open(path) else {
        return;
    };
    file.set_modified(SystemTime::now() - by).unwrap();
}

fn files_in(folder: &Path) -> Vec<PathBuf> {
    engine::walk_with(&[folder.to_path_buf()], &[], true, false, true)
        .into_iter()
        .filter(|entry| !entry.is_dir)
        .map(|entry| entry.path)
        .collect()
}

impl World {
    fn new(
        seed: u64,
        files: &[File],
        plan: VecDeque<Step>,
        ambushes: Option<VecDeque<Ambush>>,
    ) -> Arc<Self> {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap().join("p");
        std::fs::create_dir_all(&root).unwrap();
        let mut random = Random::new(!seed);
        let mut log = Vec::new();
        let mut texts: BTreeMap<PathBuf, BTreeSet<String>> = BTreeMap::new();
        for (name, text, seconds) in files {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
            age(&path, Duration::from_secs(*seconds));
            _ = texts.entry(path).or_default().insert(text.clone());
            log.push(format!("start with {name} {text:?} of {seconds} s"));
        }
        let world = Arc::new(Self {
            folder,
            root: root.clone(),
            is_calm: AtomicBool::new(false),
            runs: AtomicUsize::new(0),
            is_scripted: ambushes.is_some(),
            can_forget_the_old_name: random.one_in(3),
            state: Mutex::new(State {
                random,
                plan,
                ambushes: ambushes.unwrap_or_default(),
                untold: Untold::default(),
                send: None,
                saved: BTreeSet::new(),
                texts,
                owed: BTreeSet::new(),
                faults: Vec::new(),
                log,
            }),
        });
        drop(lock(&WORLDS).insert(root, Arc::clone(&world)));
        world
    }

    fn forget_owed(&self, state: &mut State, name: &str) {
        let path = self.root.join(name);
        if is_about_the_walk(name) {
            state.owed.clear();
        }
        if name.ends_with("ruff.toml") || path.is_dir() || !name.contains('.') {
            state.owed.retain(|path| !is(path, "py"));
        }
    }

    fn save(&self, state: &mut State, name: &str, text: &str, how: How) {
        let path = self.root.join(name);
        if path.is_dir() {
            return;
        }
        let folder = path.parent().unwrap();
        if !folder.is_dir() {
            std::fs::create_dir_all(folder).unwrap();
            _ = state.untold.paths.insert(folder.to_path_buf());
        }
        if how == How::Gone {
            drop(std::fs::remove_file(&path));
            _ = state.untold.paths.insert(path.clone());
            state.log.push(format!("{name} is gone for a moment"));
            if state.random.one_in(2) {
                state
                    .plan
                    .push_front(Step::Save(name.to_owned(), text.to_owned(), How::Replaced));
                return;
            }
        }
        if how == How::Replaced {
            let new = self.folder.path().join("being saved");
            std::fs::write(&new, text).unwrap();
            std::fs::rename(new, &path).unwrap();
        } else {
            std::fs::write(&path, text).unwrap();
        }
        let late = if self.is_scripted {
            0
        } else {
            state.random.pick(&[0, 0, 0, 3])
        };
        if late > 0 {
            age(&path, Duration::from_secs(late));
        }
        state
            .log
            .push(format!("save {name} {text:?} {how:?} {late} s ago"));
        let texts = state.texts.entry(path.clone()).or_default();
        if texts.insert(text.to_owned()) && late == 0 {
            _ = state.owed.insert(path.clone());
        } else {
            _ = state.owed.remove(&path);
        }
        self.forget_owed(state, name);
        if !self.watched().contains(&path) {
            _ = state.owed.remove(&path);
        }
        _ = state.saved.insert(path.clone());
        _ = state.untold.paths.insert(path);
    }

    fn rename(&self, state: &mut State, from: &str, to: &str) {
        let (old, new) = (self.root.join(from), self.root.join(to));
        if !old.exists() || (old.is_dir() && new.exists()) || new.is_dir() || old == new {
            return;
        }
        let folder = new.parent().unwrap();
        if !folder.is_dir() {
            std::fs::create_dir_all(folder).unwrap();
            _ = state.untold.paths.insert(folder.to_path_buf());
        }
        let is_a_save = new.exists() && state.saved.contains(&new);
        std::fs::rename(&old, &new).unwrap();
        state
            .owed
            .retain(|path| !path.starts_with(&old) && !path.starts_with(&new));
        let moved: Vec<PathBuf> = state
            .saved
            .extract_if(.., |path| path.starts_with(&old))
            .collect();
        state.saved.retain(|path| !path.starts_with(&new));
        for path in moved {
            let inside = path.strip_prefix(&old).unwrap();
            _ = state.saved.insert(if inside == Path::new("") {
                new.clone()
            } else {
                new.join(inside)
            });
        }
        if is_a_save {
            _ = state.saved.insert(new.clone());
        }
        let inside = if new.is_dir() {
            files_in(&new)
        } else {
            vec![new.clone()]
        };
        for path in inside {
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            _ = state.texts.entry(path).or_default().insert(text);
        }
        self.forget_owed(state, from);
        self.forget_owed(state, to);
        let forgets = self.can_forget_the_old_name && state.random.one_in(2);
        state.log.push(format!(
            "rename {from} to {to}{}",
            if forgets {
                ", only the new name is told"
            } else {
                ""
            }
        ));
        if !forgets {
            _ = state.untold.paths.insert(old);
        }
        _ = state.untold.paths.insert(new);
    }

    fn remove(&self, state: &mut State, name: &str) {
        let path = self.root.join(name);
        if path.is_dir() {
            if state.random.one_in(2) {
                state.untold.paths.extend(files_in(&path));
            }
            std::fs::remove_dir_all(&path).unwrap();
        } else if std::fs::remove_file(&path).is_err() {
            return;
        }
        state.log.push(format!("remove {name}"));
        state.saved.retain(|saved| !saved.starts_with(&path));
        state.owed.retain(|owed| !owed.starts_with(&path));
        self.forget_owed(state, name);
        _ = state.untold.paths.insert(path);
    }

    fn act(&self, state: &mut State) {
        if matches!(state.plan.front(), None | Some(Step::Rest)) {
            return;
        }
        match state.plan.pop_front().unwrap() {
            Step::Rest => {}
            Step::Save(name, text, how) => self.save(state, &name, &text, how),
            Step::SaveAgain(name, how) => {
                if let Ok(text) = std::fs::read_to_string(self.root.join(&name)) {
                    self.save(state, &name, &text, how);
                }
            }
            Step::Remove(name) => self.remove(state, &name),
            Step::Rename(from, to) => self.rename(state, &from, &to),
            Step::Tell(names) => {
                let paths = names.iter().map(|name| self.root.join(name));
                state.untold.paths = paths.collect();
                self.tell(state, true);
            }
            Step::TellOfLoss => {
                state.untold.is_lost = true;
                self.tell(state, true);
            }
        }
        if self.is_scripted {
            state.untold = Untold::default();
            return;
        }
        if state.random.one_in(25) {
            state.untold = Untold {
                paths: BTreeSet::new(),
                is_lost: true,
            };
            state.owed.clear();
            state.log.push("the events are lost".to_owned());
        }
    }

    fn tell(&self, state: &mut State, everything: bool) {
        let Some(send) = state.send.clone() else {
            return;
        };
        if std::mem::take(&mut state.untold.is_lost) {
            state.log.push("tell that events are lost".to_owned());
            drop(send.send(Message::Disk(Ok(DebouncedEventBatch::Rescan))));
        }
        let mut told = Vec::new();
        for path in std::mem::take(&mut state.untold.paths) {
            if everything || state.random.one_in(2) {
                told.push(path);
            } else {
                _ = state.untold.paths.insert(path);
            }
        }
        if told.is_empty() {
            return;
        }
        let mut left = state.untold.paths.iter().map(|path| self.name(path));
        if left.any(|name| is_about_the_walk(&name)) {
            state
                .owed
                .retain(|owed| !told.iter().any(|path| owed.starts_with(path)));
        }
        super::writers::tell_names(&told);
        let names: Vec<String> = told.iter().map(|path| self.name(path)).collect();
        state.log.push(format!("tell {}", names.join(" ")));
        let events = told
            .into_iter()
            .map(|path| DebouncedEvent::new(path, DebouncedEventKind::Any))
            .collect();
        drop(send.send(Message::Disk(Ok(DebouncedEventBatch::Events(events)))));
    }

    fn name(&self, path: &Path) -> String {
        engine::relative(&self.root, path)
    }

    fn at(&self, moment: &str) {
        if self.is_calm.load(Ordering::Acquire) {
            return;
        }
        let mut state = lock(&self.state);
        if state.ambushes.front().is_some_and(|(at, _)| *at == moment) {
            let (_, steps) = state.ambushes.pop_front().unwrap();
            for step in steps {
                state.plan.push_front(step);
                self.act(&mut state);
            }
        }
        drop(state);
    }

    fn meanwhile(&self) {
        if self.is_scripted {
            return;
        }
        if self.is_calm.load(Ordering::Acquire) {
            return;
        }
        let mut state = lock(&self.state);
        match state.random.below(12) {
            0..=2 => self.act(&mut state),
            3 => self.tell(&mut state, false),
            _ => {}
        }
        drop(state);
    }

    fn note(&self, text: String) {
        if !self.is_calm.load(Ordering::Acquire) {
            lock(&self.state).log.push(text);
        }
    }

    fn watched(&self) -> Vec<PathBuf> {
        let configs = config::Tree::new(&self.root, None).unwrap();
        let entries = engine::walk_with(std::slice::from_ref(&self.root), &[], true, true, false);
        engine::listed(&self.root, entries, &configs)
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.root.join(name)).unwrap_or_default()
    }

    fn text(&self, path: &Path) -> Option<String> {
        self.meanwhile();
        std::fs::read_to_string(path).ok()
    }

    fn is_picked(&self, path: &Path) -> bool {
        !is(path, "py") || !self.ruff_of(path).contains("exclude")
    }

    fn ruff_of(&self, path: &Path) -> String {
        path.ancestors()
            .skip(1)
            .take_while(|folder| folder.starts_with(&self.root))
            .find_map(|folder| std::fs::read_to_string(folder.join("ruff.toml")).ok())
            .unwrap_or_default()
    }

    fn sourced(&self, text: &str, known: &[PathBuf], seen: &mut BTreeSet<PathBuf>) -> String {
        let mut all = text.to_owned();
        for script in known.iter().filter(|path| is(path, "sh")) {
            let name = script.file_name().unwrap().to_str().unwrap();
            if text.contains(name) && seen.insert(script.clone()) {
                let text = self.text(script).unwrap_or_default();
                _ = write!(all, " [{name}: {}]", self.sourced(&text, known, seen));
            }
        }
        all
    }

    fn all_scripts(&self, known: &[PathBuf], extension: &str) -> String {
        let mut all = String::new();
        for path in known.iter().filter(|path| is(path, extension)) {
            let text = self.text(path).unwrap_or_default();
            _ = write!(all, " {}={text}", self.name(path));
        }
        all
    }

    fn finding(&self, engine: Engine, path: &Path, known: &[PathBuf]) -> Option<Diagnostic> {
        let config = match path.extension()?.to_str()? {
            _ if engine == Engine::Check => self.read("rasp.toml"),
            "py" => self.ruff_of(path),
            "js" => {
                let config = self.read(".oxlintrc.json");
                if config.contains("import") {
                    config + &self.all_scripts(known, "js")
                } else {
                    config
                }
            }
            "sh" => self.read(".shellcheckrc"),
            "rb" => self.read(".rubocop.yml"),
            _ => return None,
        };
        let mut text = self.text(path)?;
        if engine == Engine::Lint && is(path, "sh") {
            text = self.sourced(&text, known, &mut BTreeSet::new());
        }
        Some(Diagnostic {
            rule: format!("fake/{}", engine.name()).into(),
            severity: Severity::Error,
            path: self.name(path).into(),
            line: 1,
            column: 1,
            end_line: 1,
            end_column: 1,
            message: format!("{text} under {config}").replace('\n', "|").into(),
            source: None,
            fixable: false,
            unsafe_fix: false,
        })
    }

    fn rewrite(&self, path: &Path, was: Option<Stamp>, from: &str, to: &str) {
        let Some(text) = self.text(path) else {
            return;
        };
        if !text.contains(from) || super::tree::stamp(path) != was {
            return;
        }
        self.meanwhile();
        let mut state = lock(&self.state);
        if std::fs::read_to_string(path).ok().as_ref() != Some(&text) {
            return;
        }
        let new = self.folder.path().join("being fixed");
        std::fs::write(&new, text.replace(from, to)).unwrap();
        std::fs::rename(new, path).unwrap();
        let name = self.name(path);
        state.log.push(format!("rasp writes {name}"));
        if !state.saved.contains(path) {
            state
                .faults
                .push(format!("{name} was rewritten and nobody saved it"));
        }
        _ = state.untold.paths.insert(path.to_path_buf());
    }

    fn program(
        &self,
        args: &[&str],
        more: &[OsString],
        cancelled: &AtomicBool,
    ) -> Option<Finished> {
        let writes = args.contains(&"--fix") || args.first() == Some(&"fmt");
        if !writes {
            self.meanwhile();
        }
        let list = more
            .first()
            .and_then(|list| list.to_str()?.strip_prefix("--files-from="));
        let named = list.map(|list| super::read(Path::new(list)).unwrap());
        let shown: Vec<String> = named.iter().flatten().map(|path| self.name(path)).collect();
        self.note(format!("run {} {}", args.join(" "), shown.join(" ")));
        if let Some(gone) = named.iter().flatten().find(|path| !path.exists()) {
            return Some(Finished {
                status: ExitStatus::from_raw(2 << 8),
                stdout: Vec::new(),
                stderr: format!("rasp: no such path {}\n", gone.display()).into_bytes(),
            });
        }
        let known = self.watched();
        let files = named.map_or_else(
            || known.clone(),
            |named| {
                named
                    .into_iter()
                    .filter(|path| known.contains(path))
                    .collect()
            },
        );
        let were: BTreeMap<PathBuf, Option<Stamp>> = files
            .iter()
            .map(|path| (path.clone(), super::tree::stamp(path)))
            .collect();
        let was = |path: &Path| were.get(path).copied().flatten();
        let engine = match args.first().copied() {
            Some("check") => Engine::Check,
            Some("lint") => Engine::Lint,
            Some("deadcode") => Engine::Deadcode,
            _ => {
                for path in files.iter().filter(|path| self.is_picked(path)) {
                    self.rewrite(path, was(path), "  ", " ");
                }
                self.meanwhile();
                return Some(answer_of(0, String::new()));
            }
        };
        if args.contains(&"--show-files") {
            let picked = files
                .iter()
                .filter(|path| is(path, "py") && self.is_picked(path));
            let lines: Vec<String> = picked.map(|path| path.display().to_string()).collect();
            return Some(answer_of(0, lines.join("\n")));
        }
        if engine == Engine::Deadcode {
            return Some(self.unused(&known));
        }
        let files: Vec<PathBuf> = files
            .into_iter()
            .filter(|path| engine == Engine::Check || self.is_picked(path))
            .collect();
        if args.contains(&"--fix") {
            for path in &files {
                match engine {
                    Engine::Check => self.rewrite(path, was(path), "fixme1", "done1"),
                    _ => self.rewrite(path, was(path), "fixme2", "done2"),
                }
            }
        }
        let mut found = Vec::new();
        for path in &files {
            if cancelled.load(Ordering::Acquire) {
                return None;
            }
            found.extend(self.finding(engine, path, &known));
        }
        self.meanwhile();
        let report = serde_json::json!({ "diagnostics": found });
        Some(answer_of(i32::from(!found.is_empty()), report.to_string()))
    }

    pub(super) fn run(
        &self,
        args: &[&str],
        more: &[OsString],
        cancelled: &AtomicBool,
    ) -> Option<Finished> {
        let name = match args {
            [_, "--show-files"] => "show-files",
            [name, ..] => name,
            [] => "",
        };
        if !self.is_calm.load(Ordering::Acquire) {
            _ = self.runs.fetch_add(1, Ordering::Relaxed);
        }
        self.at(name);
        let finished = self.program(args, more, cancelled);
        self.at(&format!("after {name}"));
        finished
    }

    fn unfixed(&self, args: &WatchArgs) -> Vec<String> {
        let known = self.watched();
        let owed = lock(&self.state).owed.clone();
        let mut left = Vec::new();
        for path in owed.iter().filter(|path| known.contains(path)) {
            let text = std::fs::read_to_string(path).unwrap_or_default();
            let is_linted = args.runs(Engine::Lint)
                && self.finding(Engine::Lint, path, &known).is_some()
                && self.is_picked(path);
            let is_left = (args.runs(Engine::Check) && text.contains("fixme1"))
                || (is_linted && text.contains("fixme2"));
            if args.fix && is_left {
                left.push(format!("{} was saved and not fixed", self.name(path)));
            }
        }
        left
    }

    fn unused(&self, known: &[PathBuf]) -> Finished {
        let extension = if self.root.join("package.json").exists() {
            "js"
        } else {
            "py"
        };
        let all = self.all_scripts(known, extension);
        let unused: Vec<_> = known
            .iter()
            .filter(|path| is(path, extension))
            .map(|path| {
                serde_json::json!({
                    "check_name": "fake",
                    "description": all,
                    "severity": "major",
                    "location": { "path": self.name(path), "lines": { "begin": 1 } },
                })
            })
            .collect();
        self.meanwhile();
        answer_of(1, serde_json::Value::from(unused).to_string())
    }
}

fn is(path: &Path, extension: &str) -> bool {
    path.extension().is_some_and(|known| known == extension)
}

fn answer_of(code: i32, text: String) -> Finished {
    Finished {
        status: ExitStatus::from_raw(code << 8),
        stdout: text.into_bytes(),
        stderr: Vec::new(),
    }
}

pub(super) fn world(root: &Path) -> Option<Arc<World>> {
    lock(&WORLDS).get(root).cloned()
}

type Found = BTreeSet<(crate::text::Text, crate::text::Text, crate::text::Text)>;

fn found<'a>(all: impl IntoIterator<Item = &'a Diagnostic>) -> Found {
    all.into_iter()
        .map(|found| {
            (
                found.path.clone(),
                found.rule.clone(),
                found.message.clone(),
            )
        })
        .collect()
}

fn fresh(world: &World, args: &WatchArgs, session: &Session<'_>) -> Found {
    world.is_calm.store(true, Ordering::Release);
    let named = [];
    let runner = super::Runner {
        root: &world.root,
        named: &named,
        python: &session.tree.python,
        cancelled: &AtomicBool::new(false),
        held: None,
    };
    let mut all = Vec::new();
    for engine in [Engine::Check, Engine::Lint] {
        if args.runs(engine) {
            let target = super::Target::Everything(&[]);
            all.extend(runner.report(engine, target, false).unwrap().found);
        }
    }
    if args.runs(Engine::Deadcode) {
        for unit in crate::deadcode::units(&world.root) {
            all.extend(runner.deadcode(&unit).unwrap().found);
        }
    }
    world.is_calm.store(false, Ordering::Release);
    found(&all)
}

fn compare(world: &World, args: &WatchArgs, session: &Session<'_>) {
    let wanted = fresh(world, args, session);
    world.is_calm.store(true, Ordering::Release);
    let unfixed = world.unfixed(args);
    world.is_calm.store(false, Ordering::Release);
    let known = found(session.findings.remaining());
    let mut faults = unfixed;
    let missing = wanted.difference(&known);
    faults.extend(missing.map(|found| format!("missing {found:?}")));
    let extra = known.difference(&wanted);
    faults.extend(extra.map(|found| format!("extra {found:?}")));
    let unchecked = session.findings.unchecked();
    faults.extend(unchecked.iter().map(|what| format!("not finished: {what}")));
    let (shown, counts) = (session.shown, session.counts());
    if shown != counts {
        faults.push(format!("shows {shown:?} for {counts:?}"));
    }
    lock(&world.state).faults.extend(faults);
}

fn follow(world: &World, args: &WatchArgs) {
    let (send, receive) = channel();
    let started = Instant::now();
    loop {
        lock(&world.state).send = Some(send.clone());
        let mut session = Session::open(args, world.root.clone(), send.clone()).unwrap();
        session.first_run().unwrap();
        loop {
            let runs = world.runs.load(Ordering::Relaxed);
            if started.elapsed() > PATIENCE || runs > MOST_RUNS {
                let fault = format!("never quiet, {runs} runs");
                lock(&world.state).faults.push(fault);
            }
            if !lock(&world.state).faults.is_empty() || is_over(world, args, &mut session, &receive)
            {
                session.end_job(&receive);
                return;
            }
            if is_stuck(&session) {
                let fault = format!(
                    "waits for nothing: untold {:?} held {:?}",
                    session.untold, session.held
                );
                lock(&world.state).faults.push(fault);
                continue;
            }
            wake_after_a_pause(&mut session);
            if session.turn(&receive).unwrap().is_some() {
                break;
            }
        }
        session.end_job(&receive);
        let mut state = lock(&world.state);
        state.log.push("the project moved".to_owned());
        state.untold = Untold::default();
        drop(state);
    }
}

fn wake_after_a_pause(session: &mut Session<'_>) {
    if session.running.is_none()
        && session.waiting.is_empty()
        && session.pending.is_empty()
        && let Some(end) = session.wakes_at()
    {
        std::thread::sleep(end.saturating_duration_since(Instant::now()));
        session.waiting.push_back(Message::Fixed(Vec::new()));
    }
}

fn is_stuck(session: &Session<'_>) -> bool {
    session.running.is_none()
        && session.waiting.is_empty()
        && session.pending.is_empty()
        && session.wakes_at().is_none()
        && !session.is_finished()
}

fn is_over(
    world: &World,
    args: &WatchArgs,
    session: &mut Session<'_>,
    receive: &Receiver<Message>,
) -> bool {
    world.meanwhile();
    session.waiting.extend(receive.try_iter());
    session.look_again_later().unwrap();
    while session.waiting.is_empty() && session.is_finished() {
        let mut state = lock(&world.state);
        if state.untold.paths.is_empty() && !state.untold.is_lost {
            let is_resting = matches!(state.plan.front(), None | Some(Step::Rest));
            if is_resting {
                state.log.push("quiet".to_owned());
                drop(state);
                compare(world, args, session);
                let mut state = lock(&world.state);
                let is_last = state.plan.pop_front().is_none();
                if is_last && !state.ambushes.is_empty() {
                    let left = format!("never happened: {:?}", state.ambushes);
                    state.faults.push(left);
                }
                drop(state);
                if is_last {
                    return true;
                }
                continue;
            }
            world.act(&mut state);
        } else if !world.is_scripted && state.random.one_in(3) {
            world.act(&mut state);
        } else {
            let everything = world.is_scripted || state.random.one_in(2);
            world.tell(&mut state, everything);
        }
        drop(state);
        session.waiting.extend(receive.try_iter());
    }
    false
}

fn random_args(random: &mut Random) -> WatchArgs {
    let writes = random.one_in(2);
    WatchArgs {
        paths: Vec::new(),
        fix: writes,
        fmt: writes && random.one_in(2),
        exit_code: false,
        only: random
            .pick(&[
                &[][..],
                &[],
                &[Engine::Check],
                &[Engine::Lint],
                &[Engine::Check, Engine::Lint],
                &[Engine::Deadcode],
            ])
            .to_vec(),
    }
}

fn try_schedule(
    seed: u64,
    args: &WatchArgs,
    files: &[File],
    plan: VecDeque<Step>,
    ambushes: Option<VecDeque<Ambush>>,
) -> Result<usize, String> {
    let shown = format!("{plan:?}");
    let world = World::new(seed, files, plan, ambushes);
    follow(&world, args);
    drop(lock(&WORLDS).remove(&world.root));
    let (faults, log) = {
        let state = lock(&world.state);
        (state.faults.join("\n"), state.log.join("\n"))
    };
    if faults.is_empty() {
        return Ok(world.runs.load(Ordering::Relaxed));
    }
    Err(format!(
        "seed {seed} {args:?}\nplan {shown}\n{log}\n{faults}"
    ))
}

fn try_seed(seed: u64) -> Result<usize, String> {
    let mut random = Random::new(seed);
    let args = random_args(&mut random);
    let files = starting_files(&mut random);
    let plan = random_plan(&mut random);
    try_schedule(seed, &args, &files, plan, None)
}

fn try_seeds(from: u64, count: usize) {
    let next = AtomicUsize::new(0);
    let faults = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..AT_ONCE.min(count) {
            drop(scope.spawn(|| {
                loop {
                    let at = next.fetch_add(1, Ordering::Relaxed);
                    if at >= count {
                        return;
                    }
                    if let Err(fault) = try_seed(from + u64::try_from(at).unwrap()) {
                        lock(&faults).push(fault);
                    }
                }
            }));
        }
    });
    let faults = lock(&faults).clone();
    let shown: Vec<&str> = faults.iter().take(40).map(String::as_str).collect();
    assert!(
        faults.is_empty(),
        "{} of {count} schedules\n\n{}",
        faults.len(),
        shown.join("\n\n")
    );
}

struct Script {
    args: WatchArgs,
    files: Vec<File>,
    ambushes: VecDeque<Ambush>,
}

fn save(name: &str, text: &str) -> Step {
    Step::Save(name.to_owned(), text.to_owned(), How::Replaced)
}

fn save_again(name: &str) -> Step {
    Step::SaveAgain(name.to_owned(), How::Replaced)
}

fn remove(name: &str) -> Step {
    Step::Remove(name.to_owned())
}

fn rename(from: &str, to: &str) -> Step {
    Step::Rename(from.to_owned(), to.to_owned())
}

fn tell(names: &[&str]) -> Step {
    Step::Tell(names.iter().map(|name| (*name).to_owned()).collect())
}

impl Script {
    fn new(only: Engine, files: &[(&str, &str)]) -> Self {
        Self {
            args: WatchArgs {
                paths: Vec::new(),
                fix: false,
                fmt: false,
                exit_code: false,
                only: vec![only],
            },
            files: files
                .iter()
                .map(|(name, text)| ((*name).to_owned(), (*text).to_owned(), 10))
                .collect(),
            ambushes: VecDeque::new(),
        }
    }

    const fn fixing(mut self) -> Self {
        self.args.fix = true;
        self
    }

    fn seconds_old(mut self, seconds: u64) -> Self {
        for (_, _, age) in &mut self.files {
            *age = seconds;
        }
        self
    }

    fn at(mut self, moment: &'static str, steps: Vec<Step>) -> Self {
        self.ambushes.push_back((moment, steps));
        self
    }

    fn runs(self, steps: Vec<Step>) -> usize {
        let ambushes = Some(self.ambushes);
        match try_schedule(1, &self.args, &self.files, steps.into(), ambushes) {
            Ok(runs) => runs,
            Err(fault) => panic!("{fault}"),
        }
    }

    fn then(self, steps: Vec<Step>) {
        _ = self.runs(steps);
    }
}

#[test]
fn a_moved_file_is_not_rewritten() {
    for seconds in [1, 10] {
        let script = Script::new(Engine::Check, &[("a.js", "fixme1"), ("b.js", "two")]);
        script.fixing().seconds_old(seconds).then(vec![
            rename("a.js", "c.js"),
            tell(&["a.js", "c.js"]),
            Step::Rest,
            rename("c.js", "b.js"),
            tell(&["c.js", "b.js"]),
        ]);
    }
}

#[test]
fn a_file_that_makes_way_for_a_new_one_is_not_rewritten() {
    let script = Script::new(Engine::Check, &[("a.js", "fixme1")]);
    script.fixing().seconds_old(1).then(vec![
        rename("a.js", "b.js"),
        save("a.js", "two"),
        tell(&["a.js"]),
        tell(&["b.js"]),
    ]);
}

#[test]
fn a_file_from_before_that_moves_out_of_an_ignored_folder_is_not_rewritten() {
    let files = [("sub/a.js", "fixme1"), (".gitignore", "sub/\n")];
    let script = Script::new(Engine::Check, &files);
    script.fixing().seconds_old(1).then(vec![
        rename("sub/a.js", "b.js"),
        tell(&["sub/a.js", "b.js"]),
    ]);
}

#[test]
fn a_file_that_moves_onto_a_name_that_is_being_fixed_is_not_rewritten() {
    let files = [("a.js", "one"), ("b.js", "fixme2  spaced")];
    for first in [Engine::Check, Engine::Lint] {
        let mut script = Script::new(Engine::Check, &files);
        script.args.only.push(Engine::Lint);
        script.args.fmt = true;
        let moment = if first == Engine::Check {
            "after check"
        } else {
            "after lint"
        };
        script
            .fixing()
            .at(moment, vec![])
            .at(moment, vec![remove("a.js"), rename("b.js", "a.js")])
            .then(vec![
                save("a.js", "two"),
                tell(&["a.js"]),
                tell(&["a.js", "b.js"]),
            ]);
    }
}

#[test]
fn an_old_file_from_an_ignored_folder_that_replaces_another_is_not_rewritten() {
    let files = [
        ("sub/a.js", "fixme1"),
        ("b.js", "one"),
        (".gitignore", "sub/\n"),
    ];
    Script::new(Engine::Check, &files)
        .fixing()
        .then(vec![rename("sub/a.js", "b.js"), tell(&["b.js"])]);
}

#[test]
fn a_moved_file_leaves_its_old_name_when_only_the_new_one_is_told() {
    let files = [("a.js", "fixme1"), ("sub/b.js", "one"), ("c.js", "two")];
    let to_ignored = [
        ("a.js", "one"),
        ("sub/c.js", "two"),
        (".gitignore", "sub/\n"),
    ];
    Script::new(Engine::Check, &files)
        .fixing()
        .then(vec![rename("a.js", "z.js"), tell(&["z.js"])]);
    Script::new(Engine::Check, &files).then(vec![rename("sub", "other"), tell(&["other"])]);
    Script::new(Engine::Check, &to_ignored)
        .then(vec![rename("a.js", "sub/a.js"), tell(&["sub/a.js"])]);
    Script::new(Engine::Check, &files)
        .fixing()
        .at("after check", vec![])
        .at("after check", vec![rename("a.js", "z.js"), tell(&["z.js"])])
        .then(vec![save("a.js", "three"), tell(&["a.js"])]);
}

#[test]
fn the_findings_of_a_file_that_vanished_untold_go_away() {
    Script::new(Engine::Check, &[("a.js", "one"), ("b.js", "two")]).then(vec![
        remove("a.js"),
        save("b.js", "three"),
        tell(&["b.js"]),
    ]);
}

#[test]
fn what_was_away_during_a_run_is_checked_again() {
    let files = [("sub/a.js", "one"), ("b.js", "two")];
    for (from, to) in [("sub", "other"), ("b.js", "c.js")] {
        for is_lost in [false, true] {
            let told = if is_lost {
                Step::TellOfLoss
            } else {
                tell(&[from, to])
            };
            Script::new(Engine::Lint, &files)
                .at("lint", vec![rename(from, to)])
                .at("after lint", vec![rename(to, from)])
                .then(vec![told]);
        }
    }
}

#[test]
fn what_was_there_for_a_moment_during_a_run_leaves_no_findings() {
    let files = [("a.js", "one"), ("package.json", "{}")];
    Script::new(Engine::Deadcode, &files)
        .at("deadcode", vec![save("b.js", "two")])
        .at("after deadcode", vec![remove("b.js")])
        .then(vec![tell(&["b.js"])]);
    let files = [
        ("a.js", "one"),
        ("sub/b.js", "two"),
        (".gitignore", "sub/\n"),
        ("package.json", "{}"),
    ];
    let imports = [
        ("a.js", "one"),
        ("sub/b.js", "two"),
        (".gitignore", "sub/\n"),
        (".oxlintrc.json", "{ \"plugins\": [\"import\"] }\n"),
    ];
    Script::new(Engine::Lint, &imports)
        .at("lint", vec![rename("sub", "other")])
        .at("after lint", vec![rename("other", "sub")])
        .then(vec![tell(&["sub"]), tell(&["other"])]);
    let mut script = Script::new(Engine::Deadcode, &files);
    script.args.only.push(Engine::Check);
    script
        .at("check", vec![rename("sub", "other")])
        .at("after deadcode", vec![rename("other", "sub")])
        .then(vec![tell(&["other", "sub"])]);
    let files = [
        ("a.js", "one"),
        ("sub/b.js", "two"),
        (".gitignore", "sub/\n"),
        ("package.json", "{}"),
    ];
    Script::new(Engine::Deadcode, &files)
        .at("deadcode", vec![rename("sub", "other")])
        .then(vec![rename("other", "sub"), tell(&["other", "sub"])]);
}

#[test]
fn a_failure_about_a_file_that_moved_during_the_run_is_forgotten() {
    let files = [("a.rb", "one"), (".rubocop.yml", "A: 1\n")];
    Script::new(Engine::Lint, &files)
        .at("after lint", vec![])
        .at(
            "lint",
            vec![rename("a.rb", "b.rb"), tell(&["a.rb", "b.rb"])],
        )
        .then(vec![
            save(".rubocop.yml", "A: 2\n"),
            tell(&[".rubocop.yml"]),
        ]);
}

#[test]
fn a_file_that_is_gone_for_a_moment_does_not_take_the_findings_of_others_along() {
    Script::new(Engine::Check, &[("a.js", "one"), ("b.js", "two")])
        .at("after check", vec![])
        .at("check", vec![remove("a.js")])
        .at("after check", vec![save("a.js", "three")])
        .then(vec![
            save("a.js", "three"),
            save("b.js", "four"),
            tell(&["a.js", "b.js"]),
            tell(&["a.js"]),
        ]);
}

#[test]
fn a_check_that_a_later_look_finishes_is_not_shown_as_unfinished() {
    let files = [("sub/a.rb", "one")];
    let mut script = Script::new(Engine::Lint, &files).at("after lint", vec![]);
    for _ in 0..super::runs::MOST_TRIES {
        script = script
            .at("lint", vec![rename("sub", "other")])
            .at("after lint", vec![rename("other", "sub")]);
    }
    script.then(vec![
        save("sub/.rubocop.yml", "A: 1\n"),
        tell(&["sub/.rubocop.yml"]),
        tell(&["sub", "other"]),
    ]);
}

#[test]
fn a_python_file_that_was_away_while_ruff_listed_its_files_is_linted_again() {
    let files = [("a.py", "one"), ("sub/ruff.toml", "line-length = 80\n")];
    Script::new(Engine::Lint, &files)
        .at("show-files", vec![remove("a.py")])
        .at("after show-files", vec![save("a.py", "three")])
        .then(vec![save("a.py", "two"), tell(&["a.py"]), tell(&["a.py"])]);
}

#[test]
fn a_file_that_is_saved_during_its_late_fix_gets_every_fix() {
    let mut script = Script::new(Engine::Lint, &[("f.sh", "one")]);
    script.args.only.push(Engine::Check);
    script
        .fixing()
        .at("after lint", vec![])
        .at("lint", vec![save("f.sh", "fixme1"), tell(&["f.sh"])])
        .then(vec![save("f.sh", "two"), tell(&["f.sh"])]);
}

#[test]
fn a_file_is_looked_at_as_often_as_a_run_saw_something_else() {
    for in_between in [["two"; 2], ["two", "three"]] {
        let mut script = Script::new(Engine::Check, &[("a.js", "one"), ("b.js", "two")]);
        for at in 0..4 {
            script = script
                .at("check", vec![save("a.js", in_between[at % 2])])
                .at("after check", vec![save("a.js", "one"), tell(&["a.js"])]);
        }
        script.then(vec![]);
    }
    let mut script = Script::new(Engine::Check, &[("a.js", "one"), ("b.js", "two")]);
    for _ in 0..4 {
        script = script
            .at("check", vec![save("a.js", "two")])
            .at("after check", vec![save("a.js", "one"), tell(&["a.js"])]);
    }
    script
        .at("check", vec![])
        .then(vec![save("b.js", "three"), tell(&["b.js"])]);
}

#[test]
fn a_tool_that_writes_what_was_there_does_not_run_forever() {
    let mut script = Script::new(Engine::Check, &[("a.js", "one")]);
    let most = 1 + super::MOST_LOOKS_AGAIN + 1;
    for _ in 0..most {
        script = script.at("after check", vec![save_again("a.js"), tell(&["a.js"])]);
    }
    assert_eq!(script.runs(vec![]), most);
}

#[test]
fn a_new_file_that_is_found_before_its_event_comes_is_fixed() {
    Script::new(Engine::Check, &[("a.js", "one")])
        .fixing()
        .then(vec![
            save(".gitignore", "b.js\n"),
            save("c.js", "fixme1"),
            tell(&[".gitignore"]),
            tell(&["c.js"]),
        ]);
}

#[test]
fn what_a_later_look_found_in_a_new_file_outlives_the_answer_of_the_first() {
    let start = || Script::new(Engine::Check, &[("a.js", "one"), ("b.js", "two")]);
    start()
        .at("check", vec![save("c.js", "two")])
        .at("after check", vec![save("c.js", "three")])
        .then(vec![tell(&["c.js"])]);
    start()
        .fixing()
        .at("check", vec![save("c.js", "fixme1")])
        .then(vec![tell(&["c.js"])]);
    start()
        .at("check", vec![save("c.js", "two"), save("b.js", "three")])
        .at("after check", vec![save("b.js", "four  spaced")])
        .then(vec![tell(&["c.js"]), tell(&["b.js"])]);
}

#[test]
fn a_run_that_saw_other_ignore_rules_is_repeated() {
    Script::new(Engine::Lint, &[("a.js", "one"), ("b.js", "two")])
        .at("lint", vec![save(".gitignore", "a.js\n")])
        .at("after lint", vec![save(".gitignore", "*.py\n")])
        .then(vec![tell(&[".gitignore"])]);
}

#[test]
fn late_merged_and_lost_events_end_in_what_fresh_runs_find() {
    try_seeds(1, 400);
}

#[test]
#[ignore = "takes minutes, set RASP_WATCH_SCHEDULES to how many schedules to try"]
fn many_schedules_of_late_events_end_in_what_fresh_runs_find() {
    let number = |name: &str| std::env::var(name).ok()?.parse().ok();
    let count = number("RASP_WATCH_SCHEDULES").unwrap();
    let from = number("RASP_WATCH_FROM").unwrap_or(1_000);
    try_seeds(u64::try_from(from).unwrap(), count);
}

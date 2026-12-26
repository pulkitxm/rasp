use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ffi::OsString;
use std::io::Write as _;
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::process::ExitStatusExt as _;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard, PoisonError};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

use super::findings::Engine;
use super::gate::Untouched;
use super::own::{Text, until_settled};
use super::{Batch, Message, Session, WatchArgs, writers};
use crate::child::Finished;

const JS: &str = if cfg!(feature = "js") { "a.js" } else { "a.sh" };
const RS: &str = "b.rs";
const THREADS: usize = 4;
const MOST_STEPS: usize = 300;
const FAR_AWAY: Duration = Duration::from_hours(1);
const PATIENCE: Duration = Duration::from_secs(60);

static WORLDS: Mutex<BTreeMap<PathBuf, Arc<World>>> = Mutex::new(BTreeMap::new());

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Act {
    Save(&'static str),
    SaveTheSame(&'static str),
    Open(&'static str),
    Close(&'static str),
    MoveAway(&'static str),
    MoveBack(&'static str),
    Lock,
    Unlock,
    BreakTheTools,
    MendTheTools,
}

use Act::{
    BreakTheTools, Close, Lock, MendTheTools, MoveAway, MoveBack, Open, Save, SaveTheSame, Unlock,
};

#[derive(Debug, Clone, Copy)]
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % 0xffff).unwrap() % limit
    }

    fn script(&mut self) -> Vec<Act> {
        let mut script = Vec::new();
        let mut ends: Vec<(Act, Act)> = Vec::new();
        for _ in 0..2 + self.below(6) {
            let name = [JS, RS][self.below(2)];
            let is_there = !ends
                .iter()
                .any(|(_, end)| *end == Close(name) || *end == MoveBack(name));
            let (start, end) = [
                (Save(name), None),
                (Save(name), None),
                (Open(name), Some(Close(name))),
                (MoveAway(name), Some(MoveBack(name))),
                (Lock, Some(Unlock)),
                (BreakTheTools, Some(MendTheTools)),
            ][self.below(6)];
            let is_known = script
                .iter()
                .any(|act| matches!(act, Save(known) if *known == name));
            if !ends.is_empty() && self.below(2) == 0 {
                let (_, end) = ends.remove(self.below(ends.len()));
                script.push(end);
            } else if start == Save(name) && is_there && is_known && self.below(2) == 0 {
                script.push(SaveTheSame(name));
            } else if ends.iter().all(|(known, _)| *known != start)
                && (is_there || matches!(start, Lock | BreakTheTools))
                && !(matches!(start, MoveAway(_))
                    && ends.iter().any(|(_, end)| matches!(end, MoveBack(_))))
            {
                script.push(start);
                ends.extend(end.map(|end| (start, end)));
            }
        }
        script.extend(ends.into_iter().map(|(_, end)| end));
        script
    }
}

#[derive(Debug, Default)]
struct Events {
    trail: Vec<usize>,
    random: Option<Random>,
    taken: Vec<(usize, usize)>,
    acts: VecDeque<Act>,
    changed: BTreeSet<PathBuf>,
    texts: BTreeMap<&'static str, String>,
    excused: BTreeSet<PathBuf>,
    are_broken: bool,
    are_stopped: bool,
    saves: usize,
    turns: usize,
    job_has_a_turn: bool,
    log: Vec<String>,
}

#[derive(Debug)]
pub(super) struct World {
    root: PathBuf,
    main: ThreadId,
    lints_late: bool,
    events: Mutex<Events>,
    turn: Condvar,
}

fn worlds() -> MutexGuard<'static, BTreeMap<PathBuf, Arc<World>>> {
    WORLDS.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn world_at(root: &Path) -> Option<Arc<World>> {
    worlds().get(root).cloned()
}

pub(super) fn wait_for_a_turn(root: &Path) {
    let Some(world) = world_at(root) else {
        return;
    };
    let mut events = world.events();
    while events.turns == 0 {
        events = world
            .turn
            .wait(events)
            .unwrap_or_else(PoisonError::into_inner);
    }
    events.turns -= 1;
}

pub(super) fn meanwhile(root: &Path) {
    if let Some(world) = world_at(root) {
        world.meanwhile();
    }
}

fn name_of(file: &Path) -> &str {
    file.file_name().unwrap().to_str().unwrap()
}

fn finished(code: i32, stdout: Vec<u8>, stderr: &str) -> Finished {
    Finished {
        status: ExitStatus::from_raw(code << 8),
        stdout,
        stderr: stderr.as_bytes().to_vec(),
    }
}

impl Events {
    fn choose(&mut self, options: usize) -> usize {
        let known = self.trail.get(self.taken.len()).copied();
        let wanted = known.unwrap_or_else(|| {
            self.random.as_mut().map_or(0, |random| {
                random.below(3 * options).saturating_sub(2 * options)
            })
        });
        let choice = wanted.min(options - 1);
        self.taken.push((choice, options));
        choice
    }
}

impl World {
    fn events(&self) -> MutexGuard<'_, Events> {
        self.events.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn put(&self, name: &str, text: &str) {
        let saved = self.root.with_extension("saved");
        std::fs::write(&saved, text).unwrap();
        std::fs::rename(saved, self.root.join(name)).unwrap();
    }

    fn act(&self, events: &mut Events, act: Act) {
        events.log.push(format!("{act:?}"));
        match act {
            Save(name) | SaveTheSame(name) => {
                if act == Save(name) {
                    events.saves += 1;
                    let text = format!("CLFXY{}", events.saves);
                    drop(events.texts.insert(name, text));
                }
                let path = self.root.join(name);
                self.put(name, &events.texts[name]);
                writers::tell(&path, false);
                _ = events.excused.remove(&path);
                _ = events.changed.insert(path);
            }
            Open(name) => {
                events.saves += 1;
                let text = format!("CLFXY{}", events.saves);
                let path = self.root.join(name);
                writers::tell(&path, true);
                std::fs::write(&path, &text).unwrap();
                drop(events.texts.insert(name, text));
                _ = events.excused.remove(&path);
                _ = events.changed.insert(path);
            }
            Close(name) => {
                let path = self.root.join(name);
                writers::tell(&path, false);
                _ = events.changed.insert(path);
            }
            MoveAway(name) => {
                let path = self.root.join(name);
                std::fs::rename(&path, self.root.with_extension("away")).unwrap();
                _ = events.changed.insert(path);
            }
            MoveBack(name) => {
                let path = self.root.join(name);
                std::fs::rename(self.root.with_extension("away"), &path).unwrap();
                _ = events.changed.insert(path);
            }
            Lock => std::fs::write(self.root.join(".git/index.lock"), "").unwrap(),
            Unlock => std::fs::remove_file(self.root.join(".git/index.lock")).unwrap(),
            BreakTheTools => events.are_broken = true,
            MendTheTools => events.are_broken = false,
        }
    }

    fn meanwhile(&self) {
        let mut events = self.events();
        while !events.acts.is_empty() && events.choose(2) == 1 {
            if let Some(act) = events.acts.pop_front() {
                self.act(&mut events, act);
            }
        }
    }

    fn give_a_turn(&self) {
        let mut events = self.events();
        events.turns += 1;
        events.job_has_a_turn = true;
        drop(events);
        self.turn.notify_all();
    }

    fn files(&self, more: &[OsString]) -> (Option<PathBuf>, Vec<PathBuf>) {
        let list = more
            .iter()
            .find_map(|arg| arg.to_str()?.strip_prefix("--files-from="));
        list.map_or_else(
            || (None, vec![self.root.join(JS), self.root.join(RS)]),
            |list| {
                let bytes = std::fs::read(list).unwrap();
                let names = bytes
                    .split(|byte| *byte == 0)
                    .filter(|name| !name.is_empty());
                let files = names.map(crate::hooks::git::name).collect();
                (Some(PathBuf::from(list)), files)
            },
        )
    }

    pub(super) fn run(
        &self,
        args: &[&str],
        more: &[OsString],
        cancelled: &AtomicBool,
    ) -> Option<Finished> {
        if self.events().are_stopped {
            return None;
        }
        let (list, files) = self.files(more);
        let (letter, is_fix) = match args.first() {
            Some(&"check") => ('C', args.contains(&"--fix")),
            Some(&"lint") => ('L', args.contains(&"--fix")),
            _ => ('F', true),
        };
        if !is_fix {
            let is_late = self.lints_late
                && std::thread::current().id() != self.main
                && !self.events().job_has_a_turn;
            let is_cancelled = is_late || cancelled.load(Ordering::Acquire);
            return (!is_cancelled).then(|| self.report(&files, letter));
        }
        self.meanwhile();
        let mut held = false;
        for file in &files {
            held |= !self.fix(file, letter, list.as_deref());
            self.meanwhile();
        }
        self.events().log.push(format!("{args:?}, held {held}"));
        Some(if held {
            finished(2, Vec::new(), &format!("rasp: {}", rasp_write::HELD))
        } else if self.events().are_broken {
            finished(2, Vec::new(), "rasp: the tool is broken")
        } else if letter == 'F' {
            finished(0, Vec::new(), "")
        } else {
            self.report(&files, letter)
        })
    }

    fn report(&self, files: &[PathBuf], letter: char) -> Finished {
        let letters = if letter == 'C' {
            self.meanwhile();
            ['C', 'X']
        } else {
            ['L', 'Y']
        };
        let mut found = Vec::new();
        for file in files {
            let text = std::fs::read_to_string(file).unwrap_or_default();
            for letter in letters.iter().filter(|letter| text.contains(**letter)) {
                found.push(serde_json::json!({
                    "rule": letter.to_string(),
                    "severity": "warn",
                    "path": name_of(file),
                    "line": 1,
                    "column": 1,
                    "end_line": 1,
                    "end_column": 1,
                    "message": letter.to_string(),
                }));
            }
        }
        if letter == 'C' {
            self.meanwhile();
        }
        let report = serde_json::json!({ "diagnostics": found });
        finished(0, serde_json::to_vec(&report).unwrap(), "")
    }

    fn fix(&self, file: &Path, letter: char, list: Option<&Path>) -> bool {
        let mut events = self.events();
        let Ok(text) = std::fs::read_to_string(file) else {
            return true;
        };
        if !text.contains(letter) {
            return true;
        }
        if events.are_broken {
            _ = events.excused.insert(file.to_path_buf());
            return true;
        }
        let alone = BTreeSet::from([file.to_path_buf()]);
        if !writers::not_done(&alone).is_empty() {
            let mut name = vec![0];
            name.extend_from_slice(file.as_os_str().as_bytes());
            name.push(0);
            let list = std::fs::File::options().append(true).open(list.unwrap());
            list.unwrap().write_all(&name).unwrap();
            return false;
        }
        self.put(name_of(file), &text.replace(letter, ""));
        _ = events.changed.insert(file.to_path_buf());
        true
    }
}

struct Explorer {
    folder: tempfile::TempDir,
    session: Session<'static>,
    world: Arc<World>,
    receive: Receiver<Message>,
    told: VecDeque<Message>,
}

#[derive(Debug, Clone, Copy)]
enum Step {
    HearOfChanges,
    HearOfLostChanges,
    HearOfTheJob,
    LetTheJobWork,
    LookAgain,
    Meanwhile,
    LookAtTheGate,
    LookOnceMore,
    HearOfWhatWaits,
}

impl Explorer {
    fn steps(&self) -> Vec<Step> {
        if !self.session.waiting.is_empty() {
            return vec![Step::HearOfWhatWaits];
        }
        let events = self.world.events();
        let has_a_job = self.session.running.is_some() && self.told.is_empty();
        [
            (!events.changed.is_empty(), Step::HearOfChanges),
            (!events.changed.is_empty(), Step::HearOfLostChanges),
            (!self.told.is_empty(), Step::HearOfTheJob),
            (has_a_job, Step::LetTheJobWork),
            (!self.session.again.is_empty(), Step::LookAgain),
            (!events.acts.is_empty(), Step::Meanwhile),
            (!self.session.unwritten.is_empty(), Step::LookAtTheGate),
            (self.session.looks.last_at.is_some(), Step::LookOnceMore),
        ]
        .into_iter()
        .filter_map(|(is_possible, step)| is_possible.then_some(step))
        .collect()
    }

    fn take(&mut self, step: Step) {
        self.world.events().log.push(format!("{step:?}"));
        let has_moved = match step {
            Step::HearOfChanges => {
                let paths = std::mem::take(&mut self.world.events().changed);
                let batch = Batch { paths, lost: false };
                self.session.follow_batch(batch).unwrap()
            }
            Step::HearOfLostChanges => {
                self.world.events().changed.clear();
                let batch = Batch {
                    paths: BTreeSet::new(),
                    lost: true,
                };
                self.session.follow_batch(batch).unwrap()
            }
            Step::HearOfTheJob => match self.told.pop_front() {
                Some(Message::Fixed(failed)) => self.session.hear_of_fixes(failed).unwrap(),
                Some(Message::Done(outcome)) => {
                    self.session.finish_job(outcome).unwrap();
                    self.session.release_held().unwrap()
                }
                _ => false,
            },
            Step::LetTheJobWork => {
                self.world.give_a_turn();
                loop {
                    match self.receive.recv_timeout(PATIENCE).unwrap() {
                        Message::Disk(_) | Message::Stop => {}
                        told => {
                            self.told.push_back(told);
                            break;
                        }
                    }
                }
                self.world.events().job_has_a_turn = false;
                false
            }
            Step::LookAgain => {
                self.session.again_at = Instant::now();
                false
            }
            Step::LookAtTheGate => {
                self.session.unwritten_at = Instant::now();
                false
            }
            Step::LookOnceMore => {
                self.session.looks.last_at = Some(Instant::now());
                false
            }
            Step::HearOfWhatWaits => match self.session.waiting.pop_front() {
                Some(Message::Disk(event)) => {
                    let mut batch = Batch::default();
                    batch.take(event);
                    self.session.follow_batch(batch).unwrap()
                }
                _ => false,
            },
            Step::Meanwhile => {
                let mut events = self.world.events();
                if let Some(act) = events.acts.pop_front() {
                    self.world.act(&mut events, act);
                }
                drop(events);
                false
            }
        };
        assert!(!has_moved);
    }

    fn wait(&mut self) {
        self.session.again_at = Instant::now() + FAR_AWAY;
        self.session.unwritten_at = Instant::now() + FAR_AWAY;
        if let Some(at) = &mut self.session.looks.last_at {
            *at = Instant::now() + FAR_AWAY;
        }
    }

    fn problem(&self) -> Option<&'static str> {
        let is_settled = self.session.own().is_settled();
        if self.session.wakes_at().is_none() && !is_settled {
            return Some("nothing wakes the loop for files that did not settle");
        }
        let events = self.world.events();
        let is_awake =
            !events.changed.is_empty() || !self.told.is_empty() || !self.session.waiting.is_empty();
        let texts = events.texts.clone();
        let excused = events.excused.clone();
        drop(events);
        if is_awake || !self.session.is_finished() {
            return None;
        }
        for (name, text) in &texts {
            let path = self.world.root.join(name);
            let Ok(now) = std::fs::read_to_string(&path) else {
                continue;
            };
            let wanted = text.replace(['C', 'L', 'F'], "");
            if now != wanted && !excused.contains(&path) {
                return Some("a saved file is not fixed");
            }
            let found = self.session.findings.remaining();
            let rules: BTreeSet<&str> = found
                .iter()
                .filter(|found| found.path == *name)
                .map(|found| found.rule.as_str())
                .collect();
            if rules
                != ["C", "L", "X", "Y"]
                    .into_iter()
                    .filter(|rule| now.contains(rule))
                    .collect()
            {
                return Some("the findings are not those of the file");
            }
        }
        None
    }

    fn run(&mut self) -> Option<&'static str> {
        for _ in 0..MOST_STEPS {
            assert!(!self.session.before_waiting().unwrap());
            self.wait();
            if let Some(problem) = self.problem() {
                return Some(problem);
            }
            let steps = self.steps();
            if steps.is_empty() {
                return (!self.session.is_finished()).then_some("work stays behind");
            }
            let choice = self.world.events().choose(steps.len());
            self.take(steps[choice]);
        }
        Some("the loop never rests")
    }
}

static FIX_AND_FORMAT: LazyLock<WatchArgs> = LazyLock::new(|| WatchArgs {
    paths: Vec::new(),
    fix: true,
    fmt: true,
    exit_code: false,
    only: vec![Engine::Check, Engine::Lint],
});

impl Explorer {
    fn open(events: Events, lints_late: bool) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().canonicalize().unwrap().join("project");
        std::fs::create_dir_all(&root).unwrap();
        if events.acts.contains(&Lock) {
            std::fs::create_dir_all(root.join(".git")).unwrap();
        }
        for name in [JS, RS] {
            std::fs::write(root.join(name), "0").unwrap();
        }
        let world = Arc::new(World {
            root: root.clone(),
            main: std::thread::current().id(),
            lints_late,
            events: Mutex::new(events),
            turn: Condvar::new(),
        });
        drop(worlds().insert(root.clone(), Arc::clone(&world)));
        let (send, receive) = channel();
        let session = Session::at(&FIX_AND_FORMAT, root.clone(), root, Vec::new(), send);
        Self {
            folder,
            session: session.unwrap(),
            world,
            receive,
            told: VecDeque::new(),
        }
    }

    fn close(mut self) -> Events {
        if let Some(running) = self.session.running.take() {
            running.cancel();
            self.world.give_a_turn();
            self.world.give_a_turn();
            drop(running.join());
        }
        for name in [JS, RS] {
            writers::tell(&self.world.root.join(name), false);
        }
        drop(worlds().remove(&self.world.root));
        self.folder.close().unwrap();
        std::mem::take(&mut *self.world.events())
    }
}

fn explore(events: Events, lints_late: bool) -> Tried {
    let mut explorer = Explorer::open(events, lints_late);
    let ended = explorer.run();
    let events = explorer.close();
    Tried {
        taken: events.taken,
        problem: ended.map(|problem| format!("{problem}\n{}", events.log.join("\n"))),
    }
}

fn acts(script: &[Act]) -> VecDeque<Act> {
    script.iter().copied().collect()
}

struct Tried {
    taken: Vec<(usize, usize)>,
    problem: Option<String>,
}

fn next(taken: &[(usize, usize)], most_turns: usize) -> Option<Vec<usize>> {
    (0..taken.len()).rev().find_map(|at| {
        let (choice, options) = taken[at];
        let before = &taken[..at];
        let turns = before.iter().filter(|(choice, _)| *choice > 0).count();
        (choice + 1 < options && turns < most_turns).then(|| {
            let mut trail: Vec<usize> = before.iter().map(|(choice, _)| *choice).collect();
            trail.push(choice + 1);
            trail
        })
    })
}

const SCRIPTS: &[&[Act]] = &[
    &[Save(JS), Save(JS)],
    &[Save(RS), Save(RS)],
    &[Save(JS), Save(RS)],
    &[Save(JS), SaveTheSame(JS), SaveTheSame(JS)],
    &[Save(RS), SaveTheSame(RS), SaveTheSame(RS)],
    &[Lock, Save(JS), Unlock],
    &[Lock, Save(RS), Unlock],
    &[Save(JS), Lock, Unlock],
    &[Save(RS), Lock, Unlock],
    &[Open(JS), Close(JS)],
    &[Open(RS), Close(RS)],
    &[Save(JS), Open(JS), Close(JS)],
    &[Save(RS), Open(RS), Close(RS)],
    &[Save(JS), MoveAway(JS), MoveBack(JS)],
    &[Save(RS), MoveAway(RS), MoveBack(RS)],
    &[BreakTheTools, Save(JS), MendTheTools, SaveTheSame(JS)],
    &[BreakTheTools, Save(RS), MendTheTools, SaveTheSame(RS)],
    &[BreakTheTools, Save(RS), MendTheTools, Save(RS)],
    &[Lock, Save(JS), Unlock, Lock, Unlock],
    &[Lock, Save(RS), Unlock, Lock, Unlock],
    &[Lock, Save(JS), Save(RS), Unlock],
    &[Lock, Save(JS), MoveAway(JS), MoveBack(JS), Unlock],
    &[Open(JS), Save(RS), Close(JS)],
];

fn first_problem(script: &[Act], most_turns: usize) -> Option<String> {
    for lints_late in [false, true] {
        let mut trail = Some(Vec::new());
        while let Some(now) = trail {
            let events = Events {
                trail: now,
                acts: acts(script),
                ..Events::default()
            };
            let tried = explore(events, lints_late);
            if let Some(problem) = tried.problem {
                return Some(format!("{script:?} {problem}"));
            }
            trail = next(&tried.taken, most_turns);
        }
    }
    None
}

fn on_every_thread(work: impl Fn() -> Option<String> + Sync) {
    let problems = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..THREADS).map(|_| scope.spawn(&work)).collect();
        let ended = threads.into_iter().map(|thread| thread.join().unwrap());
        ended.flatten().collect::<Vec<String>>()
    });
    assert!(problems.is_empty(), "{}", problems.join("\n\n"));
}

#[test]
fn no_work_stays_behind_when_the_loop_sleeps() {
    let turns = std::env::var("RASP_WATCH_TURNS").map_or(1, |turns| turns.parse().unwrap());
    let next = AtomicUsize::new(0);
    on_every_thread(|| {
        loop {
            let script = SCRIPTS.get(next.fetch_add(1, Ordering::Relaxed))?;
            if let Some(problem) = first_problem(script, turns) {
                return Some(problem);
            }
        }
    });
}

#[test]
fn no_work_stays_behind_after_random_changes() {
    let seeds = std::env::var("RASP_WATCH_SEEDS").map_or(400, |seeds| seeds.parse().unwrap());
    let next = AtomicU64::new(1);
    on_every_thread(|| {
        loop {
            let seed = next.fetch_add(1, Ordering::Relaxed);
            if seed > seeds {
                return None;
            }
            let mut random = Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
            let script = random.script();
            let lints_late = random.below(2) == 0;
            let events = Events {
                random: Some(random),
                acts: acts(&script),
                ..Events::default()
            };
            if let Some(problem) = explore(events, lints_late).problem {
                return Some(format!("seed {seed} {script:?} {problem}"));
            }
        }
    });
}

#[test]
fn a_check_that_was_stopped_is_not_finished() {
    let mut explorer = Explorer::open(Events::default(), false);
    explorer.world.events().are_stopped = true;
    explorer.session.first_run().unwrap();
    assert!(!explorer.session.is_finished());
    drop(explorer.close());

    let mut explorer = Explorer::open(Events::default(), false);
    let mut events = explorer.world.events();
    explorer.world.act(&mut events, Save(JS));
    events.are_stopped = true;
    drop(events);
    assert!(explorer.session.is_finished());
    explorer.take(Step::HearOfChanges);
    assert!(!explorer.session.is_finished());
    drop(explorer.close());
}

fn at_every_moment(prepare: impl Fn(&mut Explorer), step: Step, act: Act, back: Act) {
    for at in 0.. {
        let mut trail = vec![0; at];
        trail.push(1);
        let events = Events {
            trail,
            ..Events::default()
        };
        let mut explorer = Explorer::open(events, false);
        prepare(&mut explorer);
        explorer.world.events().acts = acts(&[act]);
        explorer.take(step);
        assert!(!explorer.session.before_waiting().unwrap());
        assert_eq!(explorer.problem(), None, "{act:?} at {at}");
        let mut events = explorer.world.events();
        let is_over = events.acts.pop_front().is_some();
        if !is_over {
            explorer.world.act(&mut events, back);
        }
        drop(events);
        assert_eq!(explorer.run(), None, "{act:?} at {at}");
        drop(explorer.close());
        if is_over {
            assert!(at > 0);
            break;
        }
    }
}

#[cfg(feature = "js")]
#[test]
fn a_file_that_has_to_wait_once_more_is_looked_at_later() {
    let prepare = |explorer: &mut Explorer| {
        std::fs::create_dir_all(explorer.world.root.join(".git")).unwrap();
        let world = Arc::clone(&explorer.world);
        world.act(&mut world.events(), Lock);
        world.act(&mut world.events(), Save(JS));
        explorer.take(Step::HearOfChanges);
        assert!(!explorer.session.before_waiting().unwrap());
        assert_eq!(explorer.session.unwritten.len(), 1);
        world.act(&mut world.events(), Unlock);
    };
    at_every_moment(prepare, Step::LookAtTheGate, Lock, Unlock);
}

#[test]
fn a_file_that_is_away_right_after_its_fix_is_checked_when_it_is_back() {
    let prepare = |explorer: &mut Explorer| {
        let world = &explorer.world;
        world.act(&mut world.events(), Save(JS));
    };
    at_every_moment(prepare, Step::HearOfChanges, MoveAway(JS), MoveBack(JS));
}

#[test]
fn a_text_that_is_saved_again_right_after_a_job_fixed_it_is_fixed_again() {
    let mut explorer = Explorer::open(Events::default(), false);
    let world = Arc::clone(&explorer.world);
    world.act(&mut world.events(), BreakTheTools);
    world.act(&mut world.events(), Save(RS));
    explorer.take(Step::HearOfChanges);
    assert!(!explorer.session.before_waiting().unwrap());
    world.act(&mut world.events(), MendTheTools);
    explorer.take(Step::LetTheJobWork);
    let fixed = std::fs::read_to_string(world.root.join(RS));
    assert_eq!(fixed.unwrap(), "XY1");
    world.act(&mut world.events(), SaveTheSame(RS));
    assert_eq!(explorer.run(), None);
    drop(explorer.close());
}

#[cfg(feature = "js")]
#[test]
fn a_new_file_is_fixed_when_its_event_was_lost() {
    let mut explorer = Explorer::open(Events::default(), false);
    explorer.world.put("c.js", "CLF1");
    explorer.take(Step::HearOfLostChanges);
    let text = std::fs::read_to_string(explorer.world.root.join("c.js"));
    assert_eq!(text.unwrap(), "1");
    drop(explorer.close());
}

#[test]
fn a_new_wait_does_not_put_off_an_earlier_one() {
    let mut explorer = Explorer::open(Events::default(), false);
    let session = &mut explorer.session;
    let [first, second] = [JS, RS].map(|name| BTreeSet::from([session.tree.root.join(name)]));
    let soon = Instant::now();
    session.unwritten = first.clone();
    session.unwritten_at = soon;
    session.again.paths = first;
    session.again_at = soon;
    for is_later in [true, false] {
        let mut content = 0;
        let settled = until_settled(
            &mut content,
            &second,
            |content, files| {
                *content += 1;
                let text = Text {
                    content: *content,
                    stamp: None,
                };
                files.iter().map(|file| (file.clone(), text)).collect()
            },
            |_, files| {
                let later = if is_later {
                    files.clone()
                } else {
                    BTreeSet::new()
                };
                Some(Untouched {
                    later,
                    ..Untouched::default()
                })
            },
        );
        session.own().settle(settled.unwrap());
    }
    session.look_again_later().unwrap();
    assert_eq!((session.unwritten.len(), session.again.paths.len()), (2, 2));
    assert_eq!((session.unwritten_at, session.again_at), (soon, soon));
    drop(explorer.close());
}

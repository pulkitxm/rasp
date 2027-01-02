mod depends;
mod findings;
mod gate;
mod handover;
mod job;
#[cfg(test)]
#[cfg(all(unix, feature = "js", feature = "python"))]
mod late;
mod open_files;
mod own;
mod python_files;
mod report;
mod runs;
mod scratch;
mod stop;
mod tree;
#[cfg(test)]
#[cfg(target_os = "linux")]
mod wake_ups;
mod writers;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail};
use clap::Args;
use notify_debouncer_mini::{
    DebounceEventResult, DebouncedEvent, DebouncedEventBatch, DebouncedEventKind,
};

pub(crate) use self::handover::{expand, read};
#[cfg(unix)]
pub(crate) use self::stop::answers;

use self::findings::{Difference, Engine, Failure, Findings};
use self::gate::Gate;
use self::job::{InTime, Job, Known, Lint, Outcome, Running, Whole, Writer};
use self::own::{Own, until_settled};
use self::report::{Screen, Summary};
use self::runs::{Answer, Runner, Target};
use self::tree::{Delta, Tree};
use crate::config;
use crate::style::plural;

const QUIET: Duration = Duration::from_millis(40);
const QUIET_AFTER_MANY: Duration = Duration::from_millis(350);
const LONGEST_BURST: Duration = Duration::from_secs(1);
const LINT_BUDGET: Duration = Duration::from_millis(110);
const SOON_AFTER: Duration = Duration::from_millis(150);
const LOOK_AGAIN: Duration = Duration::from_millis(200);
const FIRST_LOOK_AT_THE_GATE: Duration = Duration::from_millis(30);
const LAST_LOOK_AT_THE_GATE: Duration = Duration::from_secs(1);
const MOST_ECHOES: usize = 20;
const LONGEST_ECHO: Duration = Duration::from_secs(1);
const MOST_LOOKS_AGAIN: usize = 3;
const LAST_LOOK_AFTER: Duration = Duration::from_secs(1);
const MOST_LOOKS_THAT_CHANGE_SOMETHING: usize = 20;
const FORGOTTEN_EACH_SECOND: usize = 2;
const A_FEW: usize = 3;
const MANY: usize = 32;

#[derive(Debug, Args)]
pub(crate) struct WatchArgs {
    #[arg(help = "Files or directories to watch, defaults to the project root")]
    paths: Vec<PathBuf>,
    #[arg(long, help = "Apply safe fixes to the files that change")]
    fix: bool,
    #[arg(long, help = "Format the files that change")]
    fmt: bool,
    #[arg(
        long,
        help = "Exit with 1 on Ctrl-C when findings remain, or with 2 when a check has not finished"
    )]
    exit_code: bool,
    #[arg(
        long,
        value_enum,
        value_delimiter = ',',
        value_name = "CHECKS",
        help = "Run only these checks, defaults to all of them"
    )]
    only: Vec<Engine>,
}

impl WatchArgs {
    fn runs(&self, engine: Engine) -> bool {
        self.only.is_empty() || self.only.contains(&engine)
    }

    const fn writes(&self) -> bool {
        self.fix || self.fmt
    }
}

enum Message {
    Disk(DebounceEventResult),
    Fixed(Vec<Failure>),
    Done(Option<Outcome>),
    Stop,
}

enum End {
    Stopped,
    Moved,
}

#[derive(Debug, Default)]
struct Batch {
    paths: BTreeSet<PathBuf>,
    lost: bool,
}

impl Batch {
    fn is_empty(&self) -> bool {
        !self.lost && self.paths.is_empty()
    }

    fn add(&mut self, other: Self) {
        self.lost |= other.lost;
        self.paths.extend(other.paths);
    }

    fn quiet(&self, follows: bool, took: Duration) -> Duration {
        let quiet = match self.paths.len() {
            files if self.lost || files >= MANY => QUIET_AFTER_MANY,
            files if follows || files > A_FEW => QUIET,
            _ => Duration::ZERO,
        };
        quiet.min(LONGEST_BURST.saturating_sub(took))
    }

    fn gather(
        &mut self,
        follows: bool,
        receive: &Receiver<Message>,
        waiting: &mut VecDeque<Message>,
    ) {
        let started = Instant::now();
        loop {
            match receive.recv_timeout(self.quiet(follows, started.elapsed())) {
                Ok(Message::Disk(event)) => self.take(event),
                Ok(other) => {
                    let stops = matches!(other, Message::Stop);
                    waiting.push_back(other);
                    if stops {
                        return;
                    }
                }
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn take(&mut self, result: DebounceEventResult) {
        match result {
            Ok(DebouncedEventBatch::Events(events)) => {
                self.paths
                    .extend(events.into_iter().map(|event| event.path));
            }
            Ok(_) => self.lost = true,
            Err(error) => {
                self.lost = true;
                self.paths.extend(error.paths);
            }
        }
    }
}

#[derive(Debug, Default)]
struct Echo {
    path: Option<PathBuf>,
    times: usize,
    waited: bool,
}

impl Echo {
    fn holds_back(&mut self, path: Option<&PathBuf>, idle: Duration) -> bool {
        let Some(path) = path else {
            return false;
        };
        if self.path.as_ref() != Some(path) {
            *self = Self {
                path: Some(path.clone()),
                ..Self::default()
            };
            return false;
        }
        if !self.waited {
            let seconds = usize::try_from(idle.as_secs()).unwrap_or(usize::MAX);
            let forgotten = seconds.saturating_mul(FORGOTTEN_EACH_SECOND);
            self.times = self.times.saturating_sub(forgotten);
        }
        self.times = MOST_ECHOES.min(self.times + 1);
        self.waited = !self.waited && self.times == MOST_ECHOES;
        self.waited
    }
}

#[derive(Debug, Default)]
struct Looks {
    again: BTreeMap<PathBuf, usize>,
    that_changed_something: usize,
    last: BTreeSet<PathBuf>,
    last_at: Option<Instant>,
}

impl Looks {
    fn start_again(&mut self) {
        self.again.clear();
        self.that_changed_something = 0;
    }

    fn found_something(&mut self) {
        if self.that_changed_something < MOST_LOOKS_THAT_CHANGE_SOMETHING {
            self.that_changed_something += 1;
            self.again.clear();
        }
    }

    fn may_be_at(&mut self, path: &Path) -> bool {
        let looks = self.again.entry(path.to_path_buf()).or_default();
        *looks += 1;
        if *looks == MOST_LOOKS_AGAIN + 1 {
            _ = self.last.insert(path.to_path_buf());
        }
        if self.last.contains(path) {
            self.last_at = Some(Instant::now() + LAST_LOOK_AFTER);
        }
        *looks <= MOST_LOOKS_AGAIN
    }

    fn limit(&mut self, unseen: &mut BTreeSet<PathBuf>) {
        unseen.retain(|path| {
            let is_there = path.symlink_metadata().is_ok();
            self.may_be_at(path.parent().filter(|_| !is_there).unwrap_or(path))
        });
    }

    fn take_last(&mut self) -> BTreeSet<PathBuf> {
        if self.last_at.is_none_or(|at| Instant::now() < at) {
            return BTreeSet::new();
        }
        self.last_at = None;
        std::mem::take(&mut self.last)
    }
}

struct Session<'a> {
    args: &'a WatchArgs,
    cwd: PathBuf,
    named: Vec<PathBuf>,
    tree: Tree,
    identity: Option<u128>,
    findings: Findings,
    own: Arc<Mutex<Own>>,
    pending: Job,
    running: Option<Running>,
    send: Sender<Message>,
    waiting: VecDeque<Message>,
    held: Batch,
    dead_links: BTreeSet<PathBuf>,
    looks: Looks,
    last_looks: BTreeSet<PathBuf>,
    found_early: BTreeSet<PathBuf>,
    unwritten: BTreeSet<PathBuf>,
    unwritten_at: Instant,
    unwritten_pause: Duration,
    is_quiet: bool,
    again: Batch,
    again_at: Instant,
    echo: Echo,
    untold: Vec<Failure>,
    gate: Arc<Gate>,
    last_run: Option<Instant>,
    first_look: Option<Duration>,
    screen: Screen,
    shown: (usize, usize),
}

pub(crate) fn run(args: &WatchArgs) -> Result<ExitCode> {
    rasp_write::has_space_to_work("rasp watch", 64)?;
    rasp_write::start_workers(None)?;
    let (send, receive) = channel();
    let stop = send.clone();
    stop::on_request(move || drop(stop.send(Message::Stop)))?;
    let cwd = std::env::current_dir()?.canonicalize()?;
    let _scratch = scratch::open()?;
    let mut owed = BTreeSet::new();
    loop {
        let mut session = Session::open(args, cwd.clone(), send.clone())?;
        session.unwritten = owed;
        session
            .unwritten
            .retain(|path| session.tree.is_watched(path));
        let end = session.follow(&receive);
        let finished = session.is_finished();
        session.end_job(&receive);
        for failure in std::mem::take(&mut session.untold) {
            session.screen.say(&failure.message)?;
        }
        match end? {
            End::Moved => owed = session.owed(),
            End::Stopped => {
                crate::skipped::start_afresh();
                return Ok(session.exit_code(finished));
            }
        }
    }
}

impl<'a> Session<'a> {
    fn open(args: &'a WatchArgs, cwd: PathBuf, send: Sender<Message>) -> Result<Self> {
        let loaded = config::load(&cwd, None)?;
        let root = loaded.root.canonicalize().unwrap_or(loaded.root);
        let mut canonical = crate::canonical::Canonical::default();
        let named = args
            .paths
            .iter()
            .map(|path| {
                canonical
                    .path(&cwd.join(path))
                    .with_context(|| format!("no such path {}", path.display()))
            })
            .collect::<Result<Vec<_>>>()?;
        if let Some(outside) = named.iter().find(|path| !path.starts_with(&root)) {
            bail!(
                "{} is outside the project at {}",
                crate::skipped::shown(outside),
                dunce::simplified(&root).display()
            );
        }
        Self::at(args, cwd, root, named, send)
    }

    fn at(
        args: &'a WatchArgs,
        cwd: PathBuf,
        root: PathBuf,
        named: Vec<PathBuf>,
        send: Sender<Message>,
    ) -> Result<Self> {
        let starts = if named.is_empty() {
            vec![root.clone()]
        } else {
            named.clone()
        };
        let identity = identity(&root);
        let events = send.clone();
        let configs = Arc::new(config::Tree::new(&root, None)?);
        let tree = Tree::open(root, starts, configs, move |event| {
            drop(events.send(Message::Disk(event)));
        })?;
        Ok(Self {
            args,
            cwd,
            named,
            tree,
            identity,
            findings: Findings::default(),
            own: Arc::default(),
            pending: Job::default(),
            running: None,
            send,
            waiting: VecDeque::new(),
            held: Batch::default(),
            dead_links: BTreeSet::new(),
            looks: Looks::default(),
            last_looks: BTreeSet::new(),
            found_early: BTreeSet::new(),
            unwritten: BTreeSet::new(),
            unwritten_at: Instant::now(),
            unwritten_pause: FIRST_LOOK_AT_THE_GATE,
            is_quiet: false,
            again: Batch::default(),
            again_at: Instant::now(),
            echo: Echo::default(),
            untold: Vec::new(),
            gate: Arc::default(),
            last_run: None,
            first_look: None,
            screen: Screen::new(),
            shown: (0, 0),
        })
    }

    fn follow(&mut self, receive: &Receiver<Message>) -> Result<End> {
        self.screen.say(&format!(
            "watching {}, Ctrl-C stops",
            plural(self.tree.len(), "file")
        ))?;
        self.first_run()?;
        loop {
            if let Some(end) = self.turn(receive)? {
                return Ok(end);
            }
        }
    }

    fn turn(&mut self, receive: &Receiver<Message>) -> Result<Option<End>> {
        if stop::requested() {
            return Ok(Some(End::Stopped));
        }
        if self.before_waiting()? {
            return Ok(Some(End::Moved));
        }
        let Some(message) = self.next(receive)? else {
            return Ok(None);
        };
        let has_moved = match message {
            Message::Stop => return Ok(Some(End::Stopped)),
            Message::Fixed(failed) => self.hear_of_fixes(failed)?,
            Message::Done(outcome) => {
                self.finish_job(outcome)?;
                self.release_held()?
            }
            Message::Disk(event) => {
                let mut batch = Batch::default();
                batch.take(event);
                self.settle(&mut batch, receive);
                self.follow_batch(batch)?
            }
        };
        Ok(has_moved.then_some(End::Moved))
    }

    fn before_waiting(&mut self) -> Result<bool> {
        self.look_again_later()?;
        if self.follow_what_waited()? {
            return Ok(true);
        }
        self.look_again_later()?;
        self.start_job();
        Ok(false)
    }

    fn hear_of_fixes(&mut self, failed: Vec<Failure>) -> Result<bool> {
        self.untold.extend(failed);
        if let Some(running) = &mut self.running {
            let mut fixed = running.end_of_fixes();
            fixed.retain(|path| !self.own().holds(path, self.tree.content(path)));
            for path in &fixed {
                self.tree.forget_content(path);
            }
        }
        self.look_again_later()?;
        self.release_held()
    }

    fn wakes_at(&self) -> Option<Instant> {
        let wait = [
            (!self.unwritten.is_empty()).then_some(self.unwritten_at),
            (!self.again.is_empty()).then_some(self.again_at),
            self.looks.last_at,
        ];
        wait.into_iter().flatten().min()
    }

    fn next(&mut self, receive: &Receiver<Message>) -> Result<Option<Message>> {
        if let Some(message) = self.waiting.pop_front() {
            return Ok(Some(message));
        }
        let Some(next) = self.wakes_at() else {
            return Ok(Some(receive.recv()?));
        };
        let wait = next.saturating_duration_since(Instant::now());
        match receive.recv_timeout(wait) {
            Ok(message) => Ok(Some(message)),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    fn look_again_later(&mut self) -> Result<()> {
        let unsettled = self.own().take_unsettled();
        if !unsettled.later.is_empty() {
            self.unwritten_pause = FIRST_LOOK_AT_THE_GATE;
            let at = Instant::now() + self.unwritten_pause;
            self.unwritten_at = if self.unwritten.is_empty() {
                at
            } else {
                at.min(self.unwritten_at)
            };
            self.unwritten.extend(unsettled.later);
        }
        for path in &unsettled.given_up {
            self.screen.say(&format!(
                "{} keeps changing while it is fixed, so it is left as it is until the next save",
                self.tree.relative(path)
            ))?;
        }
        if !unsettled.again.is_empty() {
            for path in &unsettled.again {
                self.tree.forget_content(path);
            }
            self.look_again_in(unsettled.pause);
            self.again.paths.extend(unsettled.again);
        }
        Ok(())
    }

    fn follow_what_waited(&mut self) -> Result<bool> {
        let mut batch = if Instant::now() >= self.again_at {
            std::mem::take(&mut self.again)
        } else {
            Batch::default()
        };
        let last = self.looks.take_last();
        batch.paths.extend(last.iter().cloned());
        self.last_looks.extend(last);
        if !self.unwritten.is_empty() && Instant::now() >= self.unwritten_at {
            let ready = Gate::ready(&self.unwritten);
            for path in &ready {
                _ = self.unwritten.remove(path);
                self.tree.forget_content(path);
            }
            batch.paths.extend(ready);
            if self.unwritten_pause < LAST_LOOK_AT_THE_GATE {
                self.unwritten_pause = (self.unwritten_pause * 2).min(LAST_LOOK_AT_THE_GATE);
                if self.unwritten_pause == LAST_LOOK_AT_THE_GATE {
                    self.explain_the_wait()?;
                }
            }
            self.unwritten_at = Instant::now() + self.unwritten_pause;
        }
        if batch.is_empty() {
            return Ok(false);
        }
        self.is_quiet = true;
        let has_moved = self.follow_batch(batch);
        self.is_quiet = false;
        has_moved
    }

    fn explain_the_wait(&self) -> Result<()> {
        let until = Gate::lock_above(&self.unwritten).map_or_else(
            || "another program stops writing".to_owned(),
            |lock| format!("git removes {}", dunce::simplified(&lock).display()),
        );
        let Some(first) = self.unwritten.first() else {
            return Ok(());
        };
        let first = self.tree.relative(first);
        let files = match self.unwritten.len() {
            1 => first,
            more => format!("{first} and {}", plural(more - 1, "other file")),
        };
        self.screen
            .say(&format!("{files} will be fixed and formatted when {until}"))
    }

    fn release_held(&mut self) -> Result<bool> {
        let batch = std::mem::take(&mut self.held);
        if batch.is_empty() {
            return Ok(false);
        }
        self.follow_batch(batch)
    }

    fn follow_batch(&mut self, mut batch: Batch) -> Result<bool> {
        if let Some(running) = &self.running {
            if batch.lost && running.is_writing() {
                self.held.add(batch);
                return Ok(false);
            }
            self.held.paths.extend(batch.paths.extract_if(.., |path| {
                running.may_write(path)
                    || (depends::is_made_by_a_linter(path) && !self.tree.is_watched(path))
            }));
        }
        batch.paths.retain(|path| !self.again.paths.contains(path));
        if batch.is_empty() {
            return Ok(false);
        }
        if self.is_another_folder()? {
            return Ok(true);
        }
        if self.has_moved(&batch)? {
            self.held.add(batch);
            return Ok(true);
        }
        if self.is_an_echo(&batch) {
            return Ok(false);
        }
        self.changed(&batch)?;
        self.last_run = Some(Instant::now());
        Ok(false)
    }

    fn is_an_echo(&mut self, batch: &Batch) -> bool {
        let mut paths = batch.paths.iter().filter(|path| !path.is_dir());
        let first = paths.next();
        if first.is_none() && !batch.lost && self.echo.waited && !self.again.is_empty() {
            self.again.paths.extend(batch.paths.iter().cloned());
            return true;
        }
        let only = first.filter(|_| paths.next().is_none() && !batch.lost);
        let idle = self.last_run.map(|last| last.elapsed());
        if !self.echo.holds_back(only, idle.unwrap_or_default()) {
            return false;
        }
        self.look_again_in(LONGEST_ECHO);
        self.again.add(Batch {
            lost: false,
            paths: batch.paths.clone(),
        });
        true
    }

    fn look_again_in(&mut self, pause: Duration) {
        let at = Instant::now() + pause;
        self.again_at = if self.again.is_empty() {
            at
        } else {
            at.min(self.again_at)
        };
    }

    fn is_another_folder(&self) -> Result<bool> {
        let now = identity(&self.tree.root);
        if now.is_some() && now == self.identity {
            return Ok(false);
        }
        if now.is_none() {
            self.screen.say(&format!(
                "{} is gone, waiting for it to come back",
                dunce::simplified(&self.tree.root).display()
            ))?;
        }
        let is_back = || self.cwd.is_dir() && self.named.iter().all(|path| path.exists());
        while !is_back() && !stop::requested() {
            std::thread::sleep(LOOK_AGAIN);
        }
        Ok(true)
    }

    fn settle(&mut self, batch: &mut Batch, receive: &Receiver<Message>) {
        let follows = self
            .last_run
            .is_some_and(|last| last.elapsed() < SOON_AFTER);
        batch.gather(follows, receive, &mut self.waiting);
    }

    fn has_moved(&mut self, batch: &Batch) -> Result<bool> {
        let touched = batch.lost
            || batch.paths.iter().any(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(is_rasp_config)
                    || self.tree.has_lost_folder(path)
            });
        if !touched {
            return Ok(false);
        }
        let Ok(loaded) = config::load(&self.cwd, None) else {
            return Ok(false);
        };
        let root = loaded.root.canonicalize().unwrap_or(loaded.root);
        if root != self.tree.root {
            self.screen.say(&format!(
                "the project root is now {}",
                dunce::simplified(&root).display()
            ))?;
            return Ok(true);
        }
        let configs = config::Tree::new(&root, None)?;
        if configs.home(&root).is_ok() {
            self.tree.configs = Arc::new(configs);
        }
        Ok(false)
    }

    fn runner(&self) -> Runner<'_> {
        Runner {
            root: &self.tree.root,
            named: &self.named,
            python: &self.tree.python,
            cancelled: &stop::STOPPED,
            held: None,
        }
    }

    fn apply(&mut self, answers: Vec<Answer>, skip: &BTreeSet<String>, to: &mut Difference) {
        let nothing = BTreeSet::new();
        for mut answer in answers {
            if !answer.failed.is_empty() {
                answer.narrow_failures(&self.tree.root, &(&self.tree.names() | skip));
            }
            let skip = if answer.source.engine == Engine::Deadcode {
                &nothing
            } else {
                skip
            };
            let engine = answer.source.engine;
            answer
                .found
                .retain(|found| !self.is_gone(engine, &found.path));
            let dead_links = answer
                .found
                .iter()
                .map(|found| self.tree.root.join(&found.path))
                .filter(|path| !self.tree.is_watched(path) && !path.exists());
            self.dead_links.extend(dead_links);
            self.findings.replace(answer, skip, to);
        }
        if !to.changes_nothing() {
            self.looks.found_something();
        }
    }

    fn is_gone(&self, engine: Engine, name: &str) -> bool {
        let path = self.tree.root.join(name);
        self.tree.is_link_to_a_watched_file(name)
            || (engine != Engine::Deadcode && !self.tree.is_watched(&path) && !path.is_symlink())
    }

    fn new_files(&self, answers: &[Answer]) -> BTreeSet<PathBuf> {
        answers
            .iter()
            .flat_map(|answer| answer.found.iter().map(move |found| (answer, &found.path)))
            .filter(|(answer, name)| self.is_gone(answer.source.engine, name))
            .map(|(_, name)| self.tree.root.join(name))
            .filter(|path| path.is_file())
            .collect()
    }

    fn meet(&mut self, new: BTreeSet<PathBuf>) -> Result<()> {
        if new.is_empty() {
            return Ok(());
        }
        self.changed(&Batch {
            paths: new,
            lost: false,
        })
    }

    fn first_run(&mut self) -> Result<()> {
        let started = Instant::now();
        if self.args.runs(Engine::Check) && self.tree.len() > 0 {
            let Some(answer) =
                self.runner()
                    .report(Engine::Check, Target::Everything(&self.named), false)
            else {
                self.pending.whole = Some(Whole::First);
                return Ok(());
            };
            let new = self.new_files(std::slice::from_ref(&answer));
            let mut difference = Difference::default();
            self.apply(vec![answer], &BTreeSet::new(), &mut difference);
            self.meet(new)?;
            self.show_first(
                difference,
                format!("checked {}", plural(self.tree.len(), "file")),
                started.elapsed(),
            )?;
        }
        if self.args.runs(Engine::Lint) || self.args.runs(Engine::Deadcode) {
            self.pending.whole = Some(Whole::First);
            self.screen
                .say("running the checks that need the whole project")?;
        }
        self.start_job();
        Ok(())
    }

    fn counts(&self) -> (usize, usize) {
        (
            self.findings.remaining().len(),
            self.findings.unchecked().len(),
        )
    }

    fn show_first(&mut self, difference: Difference, what: String, took: Duration) -> Result<()> {
        let summary = Summary {
            failures: difference.failures,
            first: true,
            what,
            took,
            ..Summary::default()
        };
        let line = self.screen.show(&summary, &self.findings)?;
        self.tree.has_printed(line);
        self.shown = self.counts();
        Ok(())
    }

    fn show(
        &mut self,
        mut difference: Difference,
        follows: bool,
        what: String,
        took: Duration,
    ) -> Result<()> {
        let moves = difference.moves_findings();
        let summary = Summary {
            failures: std::mem::take(&mut difference.failures),
            changes: difference.changes(),
            first: false,
            follows,
            moves,
            what,
            took,
        };
        let line = self.screen.show(&summary, &self.findings)?;
        self.tree.has_printed(line);
        self.shown = self.counts();
        Ok(())
    }

    fn changed(&mut self, batch: &Batch) -> Result<()> {
        let started = Instant::now();
        let arrived = self.arrived(batch);
        let mut delta = self.tree.update(&batch.paths, batch.lost)?;
        let old_names = self.tree.old_names();
        self.tell_of(old_names);
        self.name_left_out()?;
        let gone = self.gone_with_findings(&batch.paths);
        if self.args.runs(Engine::Lint)
            && arrived
                .iter()
                .any(|path| depends::is_linted(path) && self.tree.is_link_to_elsewhere(path))
        {
            self.pending.whole = Some(Whole::Again);
        }
        let is_revived = self.dead_links.iter().any(|link| link.exists());
        if is_revived {
            self.dead_links.clear();
        }
        self.greet_early_files(&mut delta, &arrived, batch.lost);
        let is_awaited = !delta.is_only_unseen() || !gone.is_empty() || is_revived;
        let doubts_everything = self.limit_looks_again(&mut delta, is_awaited, batch.lost);
        if !is_awaited && delta.is_empty() && !doubts_everything {
            return Ok(());
        }
        if let Some(running) = &self.running {
            running.give_way();
        }
        if doubts_everything
            || is_revived
            || delta.every().any(|path| tree::ignores(path))
            || (self.findings.has_unchecked_projects()
                && delta
                    .every()
                    .any(|path| depends::is_config(path) || tree::shapes_the_walk(path)))
        {
            self.pending.whole = Some(Whole::Again);
        }
        let mut difference = Difference::default();
        for path in &delta.removed {
            self.own().forget(path);
            let name = self.tree.relative(path);
            self.findings.forget_file(&name, &mut difference);
        }
        for name in &gone {
            self.findings.forget_file(name, &mut difference);
        }
        let is_watched = |path: &PathBuf| self.tree.is_watched(path);
        let present: BTreeSet<PathBuf> = delta.present().into_iter().filter(is_watched).collect();
        let foreign = self.foreign(&present, &delta, &arrived, batch.lost);
        if self.args.writes() && !foreign.is_empty() {
            let Some(failed) = self.write(&foreign, &mut delta) else {
                self.pending.add(delta, foreign, BTreeSet::new());
                return Ok(());
            };
            difference.failures.extend(failed);
        }
        let lints = self.args.runs(Engine::Lint);
        let lint = Lint::start(
            self.runner(),
            if lints {
                depends::with_sourced(depends::linted_at_once(&present), self.tree.files())
            } else {
                BTreeSet::new()
            },
        );
        let mut answers = Vec::new();
        if self.args.runs(Engine::Check) {
            let check =
                depends::with_lockfiles(&present, &delta, |path| self.tree.is_watched(path));
            if !check.is_empty() {
                let target = Target::Files(&check);
                let Some(answer) = self.runner().report(Engine::Check, target, false) else {
                    self.pending.add(delta, foreign, BTreeSet::new());
                    return Ok(());
                };
                answers.push(answer);
            }
        }
        let late = match lint.within(LINT_BUDGET.saturating_sub(started.elapsed())) {
            InTime::Answered(answer) => {
                answers.extend(answer);
                BTreeSet::new()
            }
            InTime::Late(files) => files,
        };
        if stop::requested() {
            self.pending.add(delta, foreign, late);
            return Ok(());
        }
        self.apply(answers, &BTreeSet::new(), &mut difference);
        let mut what = describe(present.len(), delta.removed.len());
        let took = started.elapsed();
        if !late.is_empty() || (lints && !depends::linted_later(&present).is_empty()) {
            what = format!("still linting, {what}");
        }
        if let Some(running) = &mut self.running {
            running.touched.extend(
                delta
                    .every()
                    .map(|path| crate::engine::relative(&self.tree.root, path)),
            );
        }
        self.pending.add(delta, foreign, late);
        self.pending.is_awaited |= is_awaited;
        if self.is_worth_a_summary(&difference, is_awaited) {
            self.show(difference, false, what, took)?;
        }
        lint.finish();
        Ok(())
    }

    fn arrived<'b>(&self, batch: &'b Batch) -> BTreeSet<&'b Path> {
        batch
            .paths
            .iter()
            .map(PathBuf::as_path)
            .filter(|path| !self.tree.knows_folder(path))
            .collect()
    }

    fn owed(&mut self) -> BTreeSet<PathBuf> {
        if !self.args.writes() || identity(&self.tree.root) != self.identity {
            return BTreeSet::new();
        }
        let unsettled = self.own().take_unsettled();
        let mut owed = std::mem::take(&mut self.unwritten);
        owed.extend(unsettled.later);
        owed.extend(unsettled.again);
        if self.args.fix && self.args.runs(Engine::Lint) {
            owed.extend(self.pending.fixed_later());
        }
        let mut batch = std::mem::take(&mut self.held);
        batch.add(std::mem::take(&mut self.again));
        let arrived = self.arrived(&batch);
        if let Ok(mut delta) = self.tree.update(&batch.paths, batch.lost) {
            self.greet_early_files(&mut delta, &arrived, batch.lost);
            owed.extend(self.foreign(&delta.present(), &delta, &arrived, batch.lost));
        }
        owed
    }

    fn is_worth_a_summary(&self, difference: &Difference, is_awaited: bool) -> bool {
        if is_awaited {
            !self.is_quiet || !difference.is_empty()
        } else {
            !difference.changes_nothing()
        }
    }

    fn limit_looks_again(
        &mut self,
        delta: &mut Delta,
        something_changed: bool,
        has_lost_some: bool,
    ) -> bool {
        if something_changed {
            self.looks.start_again();
        }
        self.looks.limit(&mut delta.unseen);
        let last = std::mem::take(&mut self.last_looks);
        for path in &last {
            delta.unseen.extend(self.tree.within(path).cloned());
        }
        let passed_folders = self.tree.take_passed_folders();
        let may_have_missed_some = self.tree.was_elsewhere() || has_lost_some;
        !passed_folders.is_disjoint(&delta.unseen)
            || last.contains(&self.tree.root)
            || (may_have_missed_some
                && (something_changed
                    || !delta.unseen.is_empty()
                    || self.looks.may_be_at(&self.tree.root)))
    }

    fn gone_with_findings(&self, paths: &BTreeSet<PathBuf>) -> Vec<String> {
        paths
            .iter()
            .filter(|path| !self.tree.is_watched(path) && !path.exists())
            .map(|path| self.tree.relative(path))
            .filter(|name| self.findings.has_any_in(name))
            .collect()
    }

    fn name_left_out(&mut self) -> Result<()> {
        for path in self.tree.just_left_out() {
            self.screen.say(&format!(
                "{} holds what rasp watch prints, so it is not watched",
                self.tree.relative(&path)
            ))?;
        }
        Ok(())
    }

    fn tell_of(&mut self, gone: impl IntoIterator<Item = PathBuf>) {
        let event = |path| DebouncedEvent::new(path, DebouncedEventKind::Any);
        let events: Vec<DebouncedEvent> = gone.into_iter().map(event).collect();
        if !events.is_empty() {
            self.waiting
                .push_front(Message::Disk(Ok(DebouncedEventBatch::Events(events))));
        }
    }

    fn foreign(
        &self,
        present: &BTreeSet<PathBuf>,
        delta: &Delta,
        arrived: &BTreeSet<&Path>,
        has_lost_some: bool,
    ) -> BTreeSet<PathBuf> {
        let own = self.own();
        present
            .iter()
            .filter(|path| {
                (delta.changed.contains(*path) && !self.tree.is_moved(path))
                    || (delta.created.contains(*path)
                        && self.tree.is_recent(path)
                        && self.is_told_as_saved(path, arrived, has_lost_some))
            })
            .filter(|path| {
                let content = self.tree.content(path);
                content.is_some() && !own.holds(path, content)
            })
            .chain(
                delta
                    .unseen
                    .iter()
                    .filter(|path| own.owes(path) && !self.tree.is_moved(path)),
            )
            .cloned()
            .collect()
    }

    fn greet_early_files(
        &mut self,
        delta: &mut Delta,
        arrived: &BTreeSet<&Path>,
        has_lost_some: bool,
    ) {
        if !self.args.writes() {
            return;
        }
        let told = self
            .found_early
            .extract_if(.., |path| arrived.contains(path.as_path()));
        let told: Vec<PathBuf> = told
            .filter(|path| self.tree.is_watched(path) && self.tree.is_recent(path))
            .collect();
        delta.changed.extend(told);
        let early = delta.created.iter().filter(|path| {
            self.tree.is_recent(path) && !self.is_told_as_saved(path, arrived, has_lost_some)
        });
        let early: Vec<PathBuf> = early.cloned().collect();
        self.found_early.extend(early);
        self.found_early
            .retain(|path| !delta.removed.contains(path));
    }

    fn is_told_as_saved(
        &self,
        path: &Path,
        arrived: &BTreeSet<&Path>,
        has_lost_some: bool,
    ) -> bool {
        self.is_saved(path, arrived) || (has_lost_some && self.tree.is_new(path))
    }

    fn is_saved(&self, path: &Path, arrived: &BTreeSet<&Path>) -> bool {
        path.ancestors()
            .take_while(|folder| *folder == path || !self.tree.starts.iter().any(|s| s == folder))
            .any(|at| arrived.contains(at))
    }

    fn write(&mut self, files: &BTreeSet<PathBuf>, delta: &mut Delta) -> Option<Vec<Failure>> {
        self.unwritten.retain(|path| !files.contains(path));
        let mut failed: Vec<Failure> = Vec::new();
        let args = self.args;
        let others = self.tree.all_but(files);
        let settled = until_settled(
            self,
            files,
            |session, files| session.tree.reread(files),
            |session, files| {
                let mut writer = Writer::new(session.runner(), &session.gate, &others);
                if args.fix && args.runs(Engine::Check) {
                    writer.fix(Engine::Check, files, |_| true)?;
                }
                if args.fix && args.runs(Engine::Lint) {
                    writer.fix(Engine::Lint, files, depends::is_fixed_at_once)?;
                }
                if args.fmt {
                    writer.format(files)?;
                }
                failed.retain(Failure::must_be_told);
                for failure in writer.failed {
                    if failed.iter().all(|told| told.message != failure.message) {
                        failed.push(failure);
                    }
                }
                Some(writer.untouched)
            },
        )?;
        self.own().settle(settled);
        #[cfg(test)]
        #[cfg(target_os = "linux")]
        wake_ups::meanwhile(&self.tree.root);
        for path in delta.changed.extract_if(.., |path| !path.exists()) {
            self.tree.forget_content(&path);
        }
        Some(failed)
    }

    fn own(&self) -> MutexGuard<'_, Own> {
        self.own.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn start_job(&mut self) {
        if stop::requested() || self.pending.is_empty() {
            return;
        }
        if let Some(running) = &mut self.running {
            running.give_way();
            return;
        }
        let send = self.send.clone();
        let job = std::mem::take(&mut self.pending);
        self.running = Some(Running::start(
            job,
            &self.tree,
            &self.named,
            self.args,
            Known {
                units: self.findings.units(),
                own: Arc::clone(&self.own),
                gate: Arc::clone(&self.gate),
            },
            send,
        ));
    }

    fn finish_job(&mut self, outcome: Option<Outcome>) -> Result<()> {
        if let Some(outcome) = &outcome
            && self.running.as_ref().is_some_and(Running::is_first_look)
        {
            self.meet(self.new_files(&outcome.answers))?;
        }
        let Some(running) = self.running.take() else {
            return Ok(());
        };
        let mut touched = running.touched.clone();
        let Some(outcome) = outcome else {
            let later = std::mem::take(&mut self.pending);
            self.pending = running.join();
            self.pending.restarts += 1;
            self.pending.follow(later);
            return Ok(());
        };
        let job = running.join();
        let compared = self.tree.compare(outcome.listed);
        self.tell_of(compared.unlisted.into_iter().chain(compared.new_names));
        let named = outcome
            .named
            .iter()
            .filter(|name| !self.findings.has_any_in(name))
            .map(|name| self.tree.root.join(name));
        let seen: Vec<PathBuf> = compared.unknown.into_iter().chain(named).collect();
        let mut passed = self.tree.never_known(seen);
        touched.extend(passed.iter().map(|path| self.tree.relative(path)));
        self.looks.limit(&mut passed);
        self.pending.add_unseen(passed);
        let nothing = outcome.answers.is_empty() && outcome.failed.is_empty();
        let mut difference = Difference::default();
        difference.failures.append(&mut self.untold);
        difference.failures.extend(outcome.failed);
        self.apply(outcome.answers, &touched, &mut difference);
        if let Some(units) = &outcome.units {
            self.findings.keep_units(units, &mut difference);
        }
        if job.whole == Some(Whole::First) {
            self.first_look = Some(Duration::ZERO);
        }
        if let Some(earlier) = self.first_look {
            let took = earlier + outcome.took;
            return self.end_first_look(difference, &touched, took);
        }
        let is_announced = self.args.runs(Engine::Lint) || self.args.runs(Engine::Deadcode);
        let says_nothing = if is_announced && job.is_awaited {
            nothing && difference.is_empty()
        } else {
            difference.changes_nothing()
        };
        if says_nothing && self.shown == self.counts() {
            return Ok(());
        }
        self.show(difference, true, outcome.what, outcome.took)
    }

    fn end_first_look(
        &mut self,
        difference: Difference,
        touched: &BTreeSet<String>,
        took: Duration,
    ) -> Result<()> {
        let decides = |name: &String| {
            let path = Path::new(name);
            depends::is_linted(path) || depends::is_config(path) || tree::shapes_the_walk(path)
        };
        let is_unproven = self.pending.whole.is_some()
            || (!self.pending.is_empty() && touched.iter().any(decides));
        self.first_look = is_unproven.then_some(took);
        if !is_unproven {
            return self.show_first(difference, "checked the whole project".to_owned(), took);
        }
        if self.pending.is_awaited && !difference.is_empty() {
            let what = "still linting, checked what did not change".to_owned();
            return self.show_first(difference, what, took);
        }
        self.untold.extend(difference.failures);
        Ok(())
    }

    fn end_job(&mut self, receive: &Receiver<Message>) {
        if let Some(running) = self.running.take() {
            running.cancel();
            let later = std::mem::take(&mut self.pending);
            self.pending = running.join();
            self.pending.follow(later);
        }
        let mut stops = false;
        for message in self.waiting.drain(..).chain(receive.try_iter()) {
            match message {
                Message::Stop => stops = true,
                Message::Fixed(failed) => self.untold.extend(failed),
                Message::Disk(event) => self.held.take(event),
                Message::Done(_) => {}
            }
        }
        if stops {
            drop(self.send.send(Message::Stop));
        }
    }

    fn is_finished(&self) -> bool {
        self.running.is_none()
            && self.pending.is_empty()
            && self.untold.is_empty()
            && self.held.is_empty()
            && self.unwritten.is_empty()
            && self.again.is_empty()
            && self.looks.last_at.is_none()
            && self.own().is_settled()
            && !self
                .waiting
                .iter()
                .any(|message| matches!(message, Message::Disk(_)))
    }

    fn exit_code(&self, finished: bool) -> ExitCode {
        if !self.args.exit_code {
            return ExitCode::SUCCESS;
        }
        if !finished || !self.findings.unchecked().is_empty() {
            return ExitCode::from(2);
        }
        ExitCode::from(u8::from(!self.findings.remaining().is_empty()))
    }
}

#[cfg(unix)]
fn identity(folder: &Path) -> Option<u128> {
    use std::os::unix::fs::MetadataExt as _;
    let meta = std::fs::metadata(folder).ok()?;
    meta.is_dir()
        .then(|| (u128::from(meta.dev()) << 64) | u128::from(meta.ino()))
}

#[cfg(not(unix))]
fn identity(folder: &Path) -> Option<u128> {
    let meta = std::fs::metadata(folder).ok()?;
    let created = meta.created().ok()?;
    meta.is_dir()
        .then(|| created.duration_since(std::time::UNIX_EPOCH).ok())
        .flatten()
        .map(|age| age.as_nanos())
}

fn is_rasp_config(name: &str) -> bool {
    config::is_config_name(name, cfg!(not(target_os = "linux")))
}

fn describe(checked: usize, removed: usize) -> String {
    match (checked, removed) {
        (0, 0) => "a config changed".to_owned(),
        (0, removed) => format!("removed {}", plural(removed, "file")),
        (checked, 0) => format!("checked {}", plural(checked, "file")),
        (checked, removed) => format!(
            "checked {}, removed {}",
            plural(checked, "file"),
            plural(removed, "file")
        ),
    }
}

fn is_inside(starts: &[PathBuf], root: &Path, name: &str) -> bool {
    starts.is_empty()
        || starts
            .iter()
            .any(|start| root.join(name).starts_with(start))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runs(idle: &[u64], changes: usize) -> usize {
        let (mut echo, path) = (Echo::default(), PathBuf::from("a"));
        let idle = idle.iter().copied().cycle().take(changes);
        idle.map(Duration::from_millis)
            .filter(|idle| !echo.holds_back(Some(&path), *idle))
            .count()
    }

    #[test]
    fn a_pause_does_not_give_an_echo_all_of_its_runs_again() {
        assert_eq!(runs(&[100], 20), 20);
        assert_eq!(runs(&[100], 60), 40);
        let mut one_pause = [100; 60];
        one_pause[15] = 1100;
        assert_eq!(runs(&one_pause, 60), 41);
    }

    #[test]
    fn saves_with_a_pause_between_them_are_never_held_back() {
        assert_eq!(runs(&[1000], 500), 500);
        assert_eq!(runs(&[300, 300, 300, 2000], 500), 500);
    }

    #[test]
    fn an_echo_that_ended_is_forgotten() {
        let (mut echo, path) = (Echo::default(), PathBuf::from("a"));
        for _ in 0..1000 {
            _ = echo.holds_back(Some(&path), Duration::ZERO);
        }
        echo.waited = false;
        assert!(!echo.holds_back(Some(&path), Duration::from_secs(10)));
        assert_eq!(echo.times, 1);
    }

    #[test]
    fn another_change_does_not_give_an_echo_all_of_its_runs_again() {
        let (mut echo, path) = (Echo::default(), PathBuf::from("a"));
        let runs = (0..60)
            .filter(|round| {
                assert!(round % 7 != 0 || !echo.holds_back(None, Duration::ZERO));
                !echo.holds_back(Some(&path), Duration::ZERO)
            })
            .count();
        assert_eq!(runs, 40);
    }

    fn saved(files: std::ops::Range<usize>) -> Message {
        let event = |file| {
            DebouncedEvent::new(
                PathBuf::from(format!("f{file}.js")),
                DebouncedEventKind::Any,
            )
        };
        Message::Disk(Ok(DebouncedEventBatch::Events(files.map(event).collect())))
    }

    #[test]
    fn five_hundred_changes_at_once_are_one_gathering() {
        let (send, receive) = channel();
        for file in 0..500 {
            send.send(saved(file..file + 1)).unwrap();
        }
        let (mut batch, mut waiting) = (Batch::default(), VecDeque::new());
        batch.gather(false, &receive, &mut waiting);
        assert_eq!(batch.paths.len(), 500);
        assert!(waiting.is_empty());
        assert!(receive.try_recv().is_err());
    }

    #[test]
    fn a_large_change_that_pauses_for_a_moment_is_one_gathering() {
        const GAP: Duration = Duration::from_millis(100);
        const TOO_SLOW: Duration = Duration::from_millis(200);

        loop {
            let (send, receive) = channel();
            send.send(saved(0..250)).unwrap();
            let began = Instant::now();
            let later = std::thread::spawn(move || {
                std::thread::sleep(GAP);
                send.send(saved(250..500)).unwrap();
                began.elapsed()
            });
            let mut batch = Batch::default();
            batch.gather(false, &receive, &mut VecDeque::new());
            if later.join().unwrap() < TOO_SLOW {
                assert_eq!(batch.paths.len(), 500);
                return;
            }
        }
    }

    #[test]
    fn the_wait_for_more_grows_with_the_gathering_and_ends_after_a_second() {
        let quiet = |files: usize, follows: bool, took: u64| {
            let paths = (0..files).map(|file| PathBuf::from(file.to_string()));
            let batch = Batch {
                paths: paths.collect(),
                lost: false,
            };
            batch
                .quiet(follows, Duration::from_millis(took))
                .as_millis()
        };
        assert_eq!(
            [1, 3, 4, 31, 32, 500].map(|files| quiet(files, false, 0)),
            [0, 0, 40, 40, 350, 350]
        );
        assert_eq!(
            [1, 31, 32].map(|files| quiet(files, true, 0)),
            [40, 40, 350]
        );
        assert_eq!(
            [600, 650, 900, 1000, 5000].map(|took| quiet(32, false, took)),
            [350, 350, 100, 0, 0]
        );
        assert_eq!(
            [900, 980, 1000].map(|took| quiet(4, false, took)),
            [40, 20, 0]
        );
        let lost = Batch {
            lost: true,
            ..Batch::default()
        };
        assert_eq!(
            [0, 900].map(|took| lost.quiet(false, Duration::from_millis(took)).as_millis()),
            [350, 100]
        );
    }
}

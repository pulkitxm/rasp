mod around;
mod beyond;
mod brought;
pub(crate) mod cache;
mod called;
mod chosen;
pub(crate) mod config;
pub(crate) mod exec;
pub(crate) mod graph;
pub(crate) mod init;
mod kept;
mod machine;
mod notes;
mod own;
mod programs;
mod report;
mod repository;
mod scene;
pub(crate) mod secrets;
mod serve;
mod setup;
mod started;
mod steady;
mod step;
mod variables;
mod why;

pub(crate) use self::scene::Vigil;
pub(crate) use exec::{Rebase, parse_lint, resolve_links};
pub(crate) use steady::stdout;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, OnceLock, mpsc};
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context as _, Result, bail};
use clap::Args;
use serde_json::json;
use sha2::{Digest as _, Sha256};

use self::brought::{Beside, Brought, Machines, Setups};
use self::cache::{Cache, Content, KeyParts, Reads, Record};
use self::config::Step;
use self::exec::Finished;
use self::graph::Node;
pub(crate) use self::graph::{Graph, validate};
use self::kept::{Hashes, Steps};
use self::machine::Machine;
use self::notes::{End, Notes, Part, Source, Store, Texts, Want};
use self::own::Own;
use self::scene::{Look, Scene, Witness};
use self::secrets::Secrets;
pub(crate) use self::serve::Servers;
use self::why::{Question, Reason};
use crate::cli::git_toplevel;
use crate::style::{Style, duration, plural, visible, visible_lines};
use crate::workspaces::Upstream;
use crate::workspaces::far::{self, Direct, Place};

#[derive(Debug, Args)]
pub(crate) struct Selection {
    #[arg(
        default_value = config::DEFAULT_PIPELINE,
        help = "Task or pipeline to run, such as ci, lint or build#web"
    )]
    target: String,
    #[command(flatten)]
    options: SelectionOptions,
}

#[derive(Debug, Args)]
pub(crate) struct SelectionOptions {
    #[arg(long, num_args = 0..=1, default_missing_value = "HEAD", value_name = "REF", help = "Only run workspace tasks for packages changed since REF (default HEAD) and their dependents, and limit the built-in steps to what changed")]
    pub(crate) affected: Option<String>,
    #[arg(
        long,
        short = 'j',
        value_name = "N",
        help = "Run at most N tasks at once"
    )]
    pub(crate) parallel: Option<usize>,
    #[arg(long, help = "Path to a rasp.toml")]
    pub(crate) config: Option<PathBuf>,
}

#[derive(Debug, Default, Args)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent CLI flags map naturally to bools"
)]
pub(crate) struct RunOptions {
    #[arg(long, help = "Ignore cached results and run every task")]
    pub(crate) force: bool,
    #[arg(long, help = "Reuse and store no results")]
    pub(crate) no_cache: bool,
    #[arg(
        long,
        conflicts_with = "no_fail_fast",
        help = "Stop starting new tasks after the first failure"
    )]
    fail_fast: bool,
    #[arg(long, help = "Keep running independent tasks after a failure")]
    no_fail_fast: bool,
    #[arg(
        long = "report",
        value_name = "FORMAT=PATH",
        help = "Write a report file; FORMAT is junit, sarif, gitlab, json or markdown. Repeatable"
    )]
    reports: Vec<String>,
    #[arg(skip)]
    pub(crate) outside_git_hook: bool,
}

#[derive(Debug, Args)]
pub(crate) struct RunArgs {
    #[command(flatten)]
    selection: Selection,
    #[command(flatten)]
    options: RunOptions,
    #[arg(long, help = "Print only the final summary line per task")]
    quiet: bool,
}

#[derive(Debug, Args)]
pub(crate) struct PlanArgs {
    #[command(flatten)]
    selection: Selection,
    #[arg(long, help = "Print the plan as JSON")]
    json: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Status {
    Passed,
    Cached,
    Failed,
    Skipped,
}

impl Status {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Cached => "cached",
            Self::Failed => "failed",
            Self::Skipped => "skipped",
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Outcome {
    pub(crate) id: String,
    pub(crate) command: String,
    pub(crate) status: Status,
    pub(crate) code: Option<i32>,
    pub(crate) log: String,
    pub(crate) diagnostics: Vec<crate::diagnostic::Diagnostic>,
    pub(crate) failed: Vec<crate::engine::ToolFailure>,
    pub(crate) duration: Duration,
    pub(crate) reason: Option<String>,
    pub(crate) why: Vec<Reason>,
    pub(crate) skipped_files: bool,
}

#[derive(Debug)]
pub(crate) struct Loaded {
    pub(crate) root: PathBuf,
    pub(crate) config: crate::config::Config,
    config_text: String,
    configs: Vec<(PathBuf, Look)>,
    pub(crate) named: Option<PathBuf>,
    texts: Arc<Texts>,
    id_of_texts: String,
    store: Store,
    around: around::Around,
    far: far::Known,
    is_strict: bool,
    pub(crate) secrets: OnceLock<Secrets>,
    pub(crate) env_root: Option<PathBuf>,
    pub(crate) deploying: Option<String>,
}

impl Loaded {
    pub(crate) fn be_strict(&mut self) {
        self.is_strict = std::env::var_os(crate::strict::VARIABLE).is_none();
    }

    fn file_of_the_task(&self, task: &str) -> Option<&str> {
        let title = format!("\n[tasks.{task}]");
        let has_title =
            |text: &str| text.starts_with(title.trim_start()) || text.contains(title.as_str());
        if let [(file, text), rest @ ..] = self.texts.as_slice()
            && (rest.is_empty() || has_title(text))
        {
            return Some(file);
        }
        let inside = notes::inside_the_task(task);
        let holds = |(name, text): &&(String, String)| {
            let mut found = BTreeMap::new();
            notes::add_settings(&mut found, name.clone(), text);
            found.keys().any(|setting| setting.contains(&inside))
        };
        let file = self.texts.iter().find(holds);
        file.map(|(name, _)| name.as_str())
    }
}

fn texts_of(root: &Path, configs: &[(PathBuf, Look)]) -> Texts {
    let texts = configs
        .iter()
        .filter_map(|(path, _)| Some((place_of(root, path), rasp_write::own_text(path)?)));
    texts.collect()
}

fn joined(texts: &Texts) -> String {
    let texts: Vec<&str> = texts.iter().map(|(_, text)| text.as_str()).collect();
    texts.join("\n")
}

fn up_to_repository(folder: &Path) -> impl Iterator<Item = &Path> {
    let mut is_past = false;
    folder.ancestors().take_while(move |dir| {
        let is_wanted = !is_past;
        is_past |= dir.join(".git").exists();
        is_wanted
    })
}

pub(crate) fn load(config: Option<&Path>) -> Result<Loaded> {
    let cwd = crate::canonical::working_folder()?;
    let loaded = crate::config::load(&cwd, config)?;
    let root = loaded.root.canonicalize().unwrap_or(loaded.root);
    let names = up_to_repository(&root)
        .flat_map(|dir| crate::config::FILE_NAMES.map(|name| dir.join(name)))
        .chain(config.map(|path| cwd.join(path)));
    let configs = scene::looks(names);
    let texts = Arc::new(texts_of(&root, &configs));
    let config_text = joined(&texts);
    let is_found_anyway = |path: &Path| {
        let mut usual = crate::config::FILE_NAMES.iter();
        usual.any(|name| path.ends_with(name))
    };
    let given = config.filter(|path| !is_found_anyway(path));
    Ok(Loaded {
        named: given.map(|path| cwd.join(path)),
        around: around::Around::new(&root),
        far: far::Known::new(&root),
        config: loaded.config,
        id_of_texts: notes::id_of_texts(&texts),
        config_text,
        configs,
        store: Store::new(&Cache::new(&root), &root),
        texts,
        root,
        is_strict: false,
        secrets: OnceLock::new(),
        env_root: None,
        deploying: None,
    })
}

pub(crate) fn pipeline_tasks(config: &crate::config::Config, name: &str) -> Vec<String> {
    graph::pipeline_spec(config, name).map_or_default(|pipeline| pipeline.tasks)
}

pub(crate) fn build(
    loaded: &Loaded,
    target: &str,
    only: &[String],
    options: &SelectionOptions,
    fail_fast: Option<bool>,
) -> Result<Graph> {
    graph::build(&graph::Options {
        root: &loaded.root,
        config: &loaded.config,
        target,
        only,
        affected: options.affected.as_deref(),
        parallel: options.parallel,
        fail_fast,
    })
}

impl RunOptions {
    pub(crate) fn outside_git_hook() -> Self {
        Self {
            outside_git_hook: true,
            ..Self::default()
        }
    }

    pub(crate) const fn stops_early(&self) -> Option<bool> {
        if self.fail_fast {
            Some(true)
        } else if self.no_fail_fast {
            Some(false)
        } else {
            None
        }
    }
}

fn parsed(root: &Path, args: &[&str]) -> Option<String> {
    let top = git_toplevel(root).unwrap_or_else(|_| root.to_path_buf());
    crate::hooks::git::look(&top, &[&["rev-parse"], args].concat())
        .ok()
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned())
        .filter(|found| !found.is_empty())
}

fn commit_of(root: &Path, name: &str) -> Option<String> {
    parsed(root, &["--verify", "-q", &format!("{name}^{{commit}}")])
}

fn commits_of_range(root: &Path, range: &str) -> Option<String> {
    parsed(root, &["--revs-only", range])
}

fn resolve_base(root: &Path, base: &str) -> Result<String> {
    if let Some(commit) = commit_of(root, base) {
        return Ok(commit);
    }
    let top = git_toplevel(root).unwrap_or_else(|_| root.to_path_buf());
    drop(
        crate::selection::touched(&top, base)
            .with_context(|| format!("cannot tell what changed since `{base}`"))?,
    );
    Ok(commits_of_range(root, base).unwrap_or_else(|| base.to_owned()))
}

fn inputs_for(node: &Node) -> Option<Vec<String>> {
    if node.spec.cache == Some(false) || node.spec.serves.is_some() {
        return None;
    }
    if node.spec.setup && node.spec.inputs.is_none() {
        return Some(vec!["**".to_owned()]);
    }
    match (&node.spec.inputs, node.spec.step, &node.spec.run) {
        (Some(inputs), _, _) => Some(inputs.clone()),
        (None, Some(Step::Audit), None) if node.spec.cache != Some(true) => None,
        (None, Some(_), None) => Some(vec!["**".to_owned()]),
        (None, None, None) => Some(Vec::new()),
        (None, _, Some(_)) => (node.spec.cache == Some(true)).then(|| vec!["**".to_owned()]),
    }
}

#[derive(Debug)]
struct Computed {
    keys: Vec<Option<String>>,
    setups: Setups,
    hashes: Hashes,
    unread: BTreeMap<usize, String>,
}

fn affected_base(graph: &Graph, loaded: &Loaded) -> Result<Option<String>> {
    graph
        .affected
        .as_ref()
        .map(|scope| resolve_base(&loaded.root, &scope.base))
        .transpose()
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Hashed {
    dir: PathBuf,
    inputs: Vec<String>,
    outputs: Vec<String>,
    listing: Listing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Listing {
    Own,
    OwnOrIgnored,
    WithoutManifests,
}

impl Hashed {
    fn of(node: &Node) -> Option<Self> {
        let mut inputs = inputs_for(node)?;
        if !inputs.is_empty() && step_of(node).is_some() {
            inputs.extend(step::named(node));
        }
        Some(Self {
            dir: node.dir.clone(),
            inputs,
            outputs: node.spec.outputs.clone(),
            listing: Listing::Own,
        })
    }

    fn chosen_elsewhere(node: &Node) -> Option<Vec<String>> {
        let mut inputs = inputs_for(node).unwrap_or_default();
        inputs.retain(|input| !cache::leads_outside(input));
        let has_any = inputs.iter().any(|input| !input.starts_with('!'));
        has_any.then_some(inputs)
    }

    fn upstream(node: &Node) -> Vec<Self> {
        let Some(inputs) = Self::chosen_elsewhere(node) else {
            return Vec::new();
        };
        let of = |package: &Arc<Upstream>| Self {
            dir: package.dir.clone(),
            inputs: inputs.iter().chain(&package.others).cloned().collect(),
            outputs: node.spec.outputs.clone(),
            listing: Listing::Own,
        };
        node.upstream.iter().map(of).collect()
    }

    fn far(&self, content: &Content, loaded: &Loaded, workspace: Option<&Path>) -> Arc<Direct> {
        loaded.far.of(&self.dir, &content.manifests, workspace)
    }

    fn of_a_place(node: &Node, chosen: &[String], place: &Place) -> Self {
        Self {
            dir: place.dir.clone(),
            inputs: chosen.iter().chain(&place.others).cloned().collect(),
            outputs: node.spec.outputs.clone(),
            listing: if place.is_a_guess {
                Listing::Own
            } else {
                Listing::OwnOrIgnored
            },
        }
    }

    fn around(node: &Node, loaded: &Loaded, files: &[String]) -> Vec<Self> {
        let kinds = kinds_outside(node, loaded, files);
        let outside = loaded.around.wanted(&kinds).map(|(wanted, _)| wanted);
        let project = Self::project(node, loaded, files);
        outside.into_iter().chain(project).collect()
    }

    fn project(node: &Node, loaded: &Loaded, files: &[String]) -> Option<Self> {
        let step = step_of(node).filter(|step| step::reads_the_project(*step))?;
        let around = (step == Step::Deadcode).then(|| crate::deadcode::root_around(&node.dir));
        let root = around
            .filter(|around| loaded.root.starts_with(around))
            .unwrap_or_else(|| loaded.root.clone());
        if node.dir == root || node.spec.inputs.is_some() || kinds_beside(step, files).is_some() {
            return None;
        }
        let mut inputs = vec!["**".to_owned()];
        if step::has_signs(step) {
            inputs.push(format!("!**/{}*", step::SIGN));
        }
        Some(Self {
            dir: root,
            inputs,
            outputs: node.spec.outputs.clone(),
            listing: Listing::Own,
        })
    }
}

#[derive(Debug, Default)]
struct Marks(Vec<bool>);

impl Marks {
    fn insert(&mut self, number: usize) -> bool {
        if number >= self.0.len() {
            self.0.resize(number + 1, false);
        }
        let mark = self.0.get_mut(number);
        mark.is_some_and(|mark| !std::mem::replace(mark, true))
    }
}

#[derive(Debug, Default)]
struct Beyond {
    read: Vec<Read>,
    of_the_workspace: usize,
    far: Option<String>,
    files: BTreeSet<PathBuf>,
    direct: Vec<Arc<Direct>>,
    doubt: Option<String>,
}

fn steps_from(
    node: &Node,
    loaded: &Loaded,
    (wanted, content): (&Hashed, &Arc<Content>),
    hashes: &mut Hashes,
    workspace: Option<&Path>,
) -> Arc<Steps> {
    let direct = hashes.direct(&wanted.dir, workspace, content, || {
        wanted.far(content, loaded, workspace)
    });
    let chosen = Hashed::chosen_elsewhere(node).unwrap_or_default();
    let named = place_of(&loaded.root, &wanted.dir);
    hashes.steps(named, direct, |place| {
        Hashed::of_a_place(node, &chosen, place)
    })
}

fn steps_of(
    (node, task): (&Node, usize),
    loaded: &Loaded,
    (wanted, content): &Read,
    hashes: &mut Hashes,
    workspace: Option<&Path>,
) -> Arc<Steps> {
    let asked = (Arc::as_ptr(wanted).addr(), workspace.is_some(), task);
    hashes.known_steps(asked).unwrap_or_else(|| {
        let steps = steps_from(node, loaded, (wanted, content), hashes, workspace);
        hashes.keep_steps(asked, &steps);
        steps
    })
}

impl Beyond {
    fn of(
        (index, node): (usize, &Node),
        steps: &[(Step, &Node)],
        loaded: &Loaded,
        own: (&Hashed, &Arc<Content>),
        hashes: &mut Hashes,
        keeps: bool,
    ) -> Result<Self> {
        let read = hashes.upstream(index, keeps, || Hashed::upstream(node))?;
        let mut found = Self {
            of_the_workspace: read.len(),
            ..Self::default()
        };
        if never_look_far(steps) {
            found.read = read;
            return Ok(found);
        }
        let chosen = Hashed::chosen_elsewhere(node);
        let follows = chosen.is_some();
        let chosen = chosen.map_or(0, |chosen| chosen.len());
        let task = (node, hashes.number(Path::new(&node.task)));
        let mut seen = Marks::default();
        let mut whole = Marks::default();
        for read in std::iter::once(own.0).chain(read.iter().map(|(read, _)| &**read)) {
            let folder = hashes.number(dunce::simplified(&read.dir));
            _ = seen.insert(folder);
            if read.inputs.len() <= chosen {
                _ = whole.insert(folder);
            }
        }
        let own_folder = dunce::simplified(&node.dir);
        let workspace = node.workspace.as_deref();
        let mut left = vec![steps_from(node, loaded, own, hashes, workspace)];
        for read in &read {
            left.push(steps_of(task, loaded, read, hashes, workspace));
        }
        let mut seen_files = Marks::default();
        let mut files = Vec::new();
        let mut beyond = Vec::new();
        while !left.is_empty() {
            let mut wanted = Vec::new();
            for steps in &left {
                found.doubt = found.doubt.take().or_else(|| steps.doubt.clone());
                let new = steps.files.iter().filter(|file| seen_files.insert(**file));
                files.extend(new.copied());
                for next in steps.next.iter().filter(|_| follows) {
                    let is_first = seen.insert(next.folder);
                    let is_new = if next.is_whole {
                        whole.insert(next.folder)
                    } else {
                        is_first
                    };
                    if is_new && !hashes.is_below(next.folder, own_folder) {
                        wanted.push(next.place);
                    }
                }
                found.direct.push(Arc::clone(&steps.direct));
            }
            left.clear();
            for read in hashes.read_at(&wanted, keeps)? {
                let steps = steps_of(task, loaded, &read, hashes, None);
                left.push(Arc::clone(&steps));
                beyond.push((steps, read));
            }
        }
        beyond.sort_by(|(one, _), (other, _)| one.named.cmp(&other.named));
        let mut far = String::new();
        for (steps, (_, content)) in &beyond {
            for part in [steps.named.as_str(), "\0", content.hash.as_str(), "\0"] {
                far.push_str(part);
            }
        }
        found.far = (!far.is_empty()).then(|| cache::hash_of_text(&far));
        found.read = read;
        found.read.extend(beyond.into_iter().map(|(_, read)| read));
        let files = files.into_iter().filter_map(|file| hashes.path(file));
        let files = files.filter(|path| !path.starts_with(own_folder));
        found.files = files.cloned().collect();
        if node.spec.inputs.is_some() || node.spec.run.is_none() || !steps.is_empty() {
            found.doubt = None;
        }
        Ok(found)
    }

    fn content_of_files(&self, root: &Path) -> Result<Option<Arc<Content>>> {
        let root = dunce::simplified(root);
        let named = |path: &PathBuf| (crate::workspaces::seen_from(root, path), path.clone());
        let mut files: Vec<(String, PathBuf)> = self.files.iter().map(named).collect();
        files.sort();
        (!files.is_empty())
            .then(|| cache::content_of(&files).map(Arc::new))
            .transpose()
    }

    fn note(&self, root: &Path, files: Option<&Arc<Content>>, notes: &mut Notes) {
        for (at, (wanted, content)) in self.read.iter().enumerate() {
            let part = if at < self.of_the_workspace {
                Part::Upstream
            } else {
                Part::Far
            };
            notes.content(part, place_of(root, &wanted.dir), content);
        }
        if let Some(files) = files {
            notes.content(Part::Named, ".".to_owned(), files);
        }
        for (path, manifest) in self.direct.iter().flat_map(|direct| &direct.named_by) {
            notes.named_by(place_of(root, path), place_of(root, manifest));
        }
    }
}

fn kinds_beside(step: Step, files: &[String]) -> Option<Vec<around::Kind>> {
    (step == Step::Lint)
        .then(|| around::kinds_beside(files))
        .flatten()
}

fn kinds_outside(node: &Node, loaded: &Loaded, files: &[String]) -> Vec<around::Kind> {
    let (kinds, inner) = match step_of(node).filter(|_| node.spec.inputs.is_none()) {
        Some(Step::Lint) => around::kinds_beside(files).map_or_else(
            || (around::kinds_read_together(&node.dir, files), &loaded.root),
            |kinds| (kinds, &node.dir),
        ),
        Some(Step::Schema) => (vec![around::SCHEMAS], &loaded.root),
        _ => return Vec::new(),
    };
    if loaded.around.starts_at(inner) {
        return Vec::new();
    }
    kinds
}

fn step_of(node: &Node) -> Option<Step> {
    node.spec.step.filter(|_| node.spec.run.is_none())
}

fn steps_behind<'a>(node: &'a Node, own: Option<&'a Own>) -> Vec<(Step, &'a Node)> {
    let step = step_of(node).map(|step| (step, node));
    let own = own.into_iter().flat_map(|own| &own.steps);
    step.into_iter()
        .chain(own.map(|(step, node)| (*step, node)))
        .collect()
}

fn never_look_far(steps: &[(Step, &Node)]) -> bool {
    !steps.is_empty()
        && steps
            .iter()
            .all(|(step, _)| !step::reads_the_project(*step))
}

fn read_sql(steps: &[(Step, &Node)]) -> bool {
    steps.iter().any(|(step, _)| step::has_signs(*step))
}

fn global_files(node: &Node) -> Vec<(String, PathBuf)> {
    let root = node.workspace.as_deref();
    root.map_or_default(crate::workspaces::global_files)
}

#[derive(Debug, Clone, Copy)]
struct Keyring<'a> {
    graph: &'a Graph,
    loaded: &'a Loaded,
    secrets: &'a Secrets,
    cache: &'a Cache,
    base: Option<&'a String>,
    brought: &'a [&'a Brought],
    system: Option<&'static str>,
}

fn shared_by_packages(node: &Node, hashes: &mut Hashes) -> Result<Option<Arc<Content>>> {
    let Some(root) = node.workspace.as_deref() else {
        return Ok(None);
    };
    let shared = Hashed {
        dir: root.to_path_buf(),
        inputs: Vec::new(),
        outputs: Vec::new(),
        listing: Listing::WithoutManifests,
    };
    if let Some(known) = hashes.fresh(&shared) {
        return Ok(Some(Arc::clone(known)));
    }
    let content = Arc::new(cache::content_of(&global_files(node))?);
    hashes.insert(shared, Arc::clone(&content));
    Ok(Some(content))
}

fn around_step(
    ring: Keyring<'_>,
    node: &Node,
    step: Step,
    files: &[String],
    hashes: &mut Hashes,
    notes: &mut Notes,
) -> Result<Option<Vec<String>>> {
    let loaded = ring.loaded;
    let parts = step::surroundings(node, step, loaded, files, ring.brought, notes)?;
    let Some(mut parts) = parts else {
        return Ok(None);
    };
    let kinds = kinds_outside(node, loaded, files);
    parts.extend(loaded.around.beside(&kinds, hashes, notes)?);
    if step == Step::Lint && !kinds.is_empty() {
        parts.extend(around::targets_outside(
            &loaded.root,
            &node.dir,
            files,
            notes,
        ));
    }
    if let Some(project) = Hashed::project(node, loaded, files) {
        let place = place_of(&loaded.root, &project.dir);
        let content = hashes.of(project, false)?;
        notes.content(Part::Project, place, &content);
        parts.push(content.hash.clone());
    }
    Ok(Some(parts))
}

fn compared(
    node: &Node,
    loaded: &Loaded,
    content: &Content,
) -> Result<Vec<crate::tools::proto_breaking::Compared>> {
    if step_of(node) != Some(Step::Lint) {
        return Ok(Vec::new());
    }
    crate::tools::proto_breaking::states(&loaded.root, &node.dir, &content.files)
}

fn compared_files(node: &Node, loaded: &Loaded, content: &Content) -> Result<Vec<PathBuf>> {
    if step_of(node) != Some(Step::Lint) {
        return Ok(Vec::new());
    }
    crate::tools::proto_breaking::compared_files(&loaded.root, &node.dir, &content.files)
}

type Read = (Arc<Hashed>, Arc<Content>);

#[derive(Debug, Default)]
struct Reading {
    content: Arc<Content>,
    own: Option<Own>,
    beyond: Beyond,
}

fn look_anew_after_a_change(loaded: &Loaded, hashes: &Hashes) {
    if hashes.is_empty() {
        loaded.around.forget();
        loaded.far.forget();
    }
}

fn read_by(
    wanted: &Hashed,
    (index, node): (usize, &Node),
    loaded: &Loaded,
    hashes: &mut Hashes,
) -> Result<Reading> {
    let needs_names = node.spec.run.is_some();
    let content = if wanted.inputs.is_empty() {
        Arc::default()
    } else {
        hashes.of(wanted.clone(), needs_names)?
    };
    let own = Own::of(node, loaded, &content.files);
    let steps = steps_behind(node, own.as_ref());
    let read = (wanted, &content);
    let beyond = Beyond::of((index, node), &steps, loaded, read, hashes, needs_names)?;
    Ok(Reading {
        content,
        own,
        beyond,
    })
}

fn look_at_the_machine(
    ring: Keyring<'_>,
    (node, own): (&Node, Option<&Own>),
    content: &Content,
    upstream: &[Read],
    notes: &mut Notes,
) -> Option<Machine> {
    let beyond = upstream
        .iter()
        .map(|(wanted, read)| (wanted.dir.as_path(), &**read));
    let read: Vec<(&Path, &Content)> = std::iter::once((node.dir.as_path(), content))
        .chain(beyond)
        .collect();
    let task = (node, own);
    let brought = (ring.brought, ring.system.is_some());
    Machine::look(ring.cache, ring.loaded, task, &read, brought, notes)
}

fn node_key(
    ring: Keyring<'_>,
    index: usize,
    keys: &[Option<String>],
    hashes: &mut Hashes,
    notes: &mut Notes,
) -> Result<Option<String>> {
    let Some(node) = ring.graph.nodes.get(index) else {
        return Ok(None);
    };
    let Some(wanted) = Hashed::of(node) else {
        return Ok(None);
    };
    let has_secrets = !node.spec.env_file.is_empty() || !node.spec.needs_env.is_empty();
    let fingerprint = ring.secrets.fingerprint(node, ring.cache);
    if has_secrets && fingerprint.is_none() {
        return Ok(None);
    }
    let step = step_of(node);
    if step.is_some() && step::is_outside_the_files(node) {
        return Ok(None);
    }
    let dep_keys: Option<Vec<String>> = node
        .deps
        .iter()
        .map(|dep| keys.get(*dep).cloned().flatten())
        .collect();
    let Some(dep_keys) = dep_keys else {
        return Ok(None);
    };
    look_anew_after_a_change(ring.loaded, hashes);
    if let Some(why) = cache::why_never(&node.spec) {
        return Err(std::io::Error::other(why).into());
    }
    let reading = read_by(&wanted, (index, node), ring.loaded, hashes)?;
    let Reading {
        content,
        own,
        beyond,
    } = reading;
    if let Some(why) = beyond.doubt {
        return Err(std::io::Error::other(why).into());
    }
    let named_files = beyond.content_of_files(&ring.loaded.root)?;
    let shared = shared_by_packages(node, hashes)?;
    let near = beyond.of_the_workspace;
    let upstream = &beyond.read;
    let steps = steps_behind(node, own.as_ref());
    let signs = read_sql(&steps)
        .then(|| crate::tools::signs_of_sql_dialects(&node.dir, &content.files))
        .flatten();
    let mut around = Vec::new();
    for (step, node) in steps {
        let Some(found) = around_step(ring, node, step, &content.files, hashes, notes)? else {
            return Ok(None);
        };
        around.extend(found);
        let compared = compared(node, ring.loaded, &content)?;
        note_compared(&ring.loaded.root, &compared, notes);
        around.extend(compared.into_iter().map(|one| one.state));
    }
    let machine = if node.spec.run.is_some() {
        let task = (node, own.as_ref());
        let Some(machine) = look_at_the_machine(ring, task, &content, upstream, notes) else {
            return Ok(None);
        };
        Some(machine.fingerprint())
    } else {
        None
    };
    if notes.are_wanted() {
        let root = &ring.loaded.root;
        note(ring, node, &dep_keys, notes);
        notes.content(Part::Inputs, place_of(root, &node.dir), &content);
        beyond.note(root, named_files.as_ref(), notes);
        if let Some(shared) = &shared
            && let Some(top) = &node.workspace
        {
            notes.content(Part::Workspace, place_of(root, top), shared);
        }
        if let Some(text) = &signs {
            let name = "the choice of the SQL dialect";
            notes.add(Part::Compared, name, text.as_bytes());
        }
        if notes.are_all() {
            return Ok(None);
        }
    }
    Ok(Some(cache::key(&KeyParts {
        node,
        dep_keys,
        inputs: content.hash.clone(),
        config: ring.loaded.config_text.clone(),
        extra: std::iter::once(relative_dir(&ring.loaded.root, &node.dir))
            .chain(shared.map(|shared| shared.hash.clone()))
            .chain(upstream.iter().take(near).flat_map(|(wanted, content)| {
                let dir = place_of(&ring.loaded.root, &wanted.dir);
                [dir, content.hash.clone()]
            }))
            .chain(beyond.far)
            .chain(named_files.map(|files| files.hash.clone()))
            .chain(ring.base.filter(|_| node.follows_affected()).cloned())
            .chain(ring.loaded.is_strict.then(|| "strict".to_owned()))
            .chain(fingerprint)
            .chain(signs)
            .chain(around)
            .chain(machine)
            .chain(ring.system.map(ToOwned::to_owned))
            .collect(),
    })?))
}

fn note_compared(
    root: &Path,
    compared: &[crate::tools::proto_breaking::Compared],
    notes: &mut Notes,
) {
    for one in compared {
        let base = place_of(root, &one.base);
        let against = place_of_a_text(root, &one.against);
        let compared = if base == "." || one.against != against {
            String::new()
        } else {
            format!(" {base}")
        };
        let name = format!("`{against}`, which `buf breaking` compares{compared} with,");
        notes.add(Part::Compared, &name, one.state.as_bytes());
    }
}

const BASE: &str = "the commit of `--affected`";
const STRICT: &str = "`--strict`";

fn note(ring: Keyring<'_>, node: &Node, dep_keys: &[String], notes: &mut Notes) {
    let loaded = ring.loaded;
    notes.task(&node.spec);
    let folder = relative_dir(&loaded.root, &node.dir);
    notes.add(Part::Task, "folder", folder.as_bytes());
    let source = Source::Settings(Arc::clone(&loaded.texts));
    notes.list(Part::Settings, ".".to_owned(), &loaded.id_of_texts, source);
    cache::note_variables(node, notes);
    for (name, value) in ring.secrets.of(node) {
        notes.without(Part::Variables, name);
        notes.add(Part::Secrets, name, value.as_bytes());
    }
    if let Some(base) = ring.base.filter(|_| node.follows_affected()) {
        notes.add(Part::Compared, BASE, base.as_bytes());
    }
    if loaded.is_strict {
        notes.add(Part::Compared, STRICT, b"");
    }
    let deps = node
        .deps
        .iter()
        .filter_map(|dep| ring.graph.nodes.get(*dep));
    for (dep, key) in deps.zip(dep_keys) {
        notes.add(Part::Dependencies, &dep.id, key.as_bytes());
    }
}

fn usable_key(
    ring: Keyring<'_>,
    index: usize,
    keys: &[Option<String>],
    hashes: &mut Hashes,
    cache: &Cache,
) -> Result<Option<String>> {
    let node = ring.graph.nodes.get(index);
    if ring.base.is_some()
        && let Some(node) = node.filter(|node| node.follows_affected())
    {
        let whole = node_key(
            Keyring { base: None, ..ring },
            index,
            keys,
            hashes,
            &mut Notes::none(),
        )?;
        let is_fitting = |key: &String| cache.fitting(node, key).is_some();
        if whole.as_ref().is_some_and(is_fitting) {
            return Ok(whole);
        }
    }
    node_key(ring, index, keys, hashes, &mut Notes::none())
}

type HowToFind =
    fn(Keyring<'_>, usize, &[Option<String>], &mut Hashes, &Cache) -> Result<Option<String>>;

fn own_key(
    ring: Keyring<'_>,
    index: usize,
    keys: &[Option<String>],
    hashes: &mut Hashes,
    _: &Cache,
) -> Result<Option<String>> {
    node_key(ring, index, keys, hashes, &mut Notes::none())
}

fn without_unreadable(key: Result<Option<String>>) -> Result<(Option<String>, Option<String>)> {
    match key {
        Ok(key) => Ok((key, None)),
        Err(error) if error.downcast_ref::<std::io::Error>().is_some() => {
            Ok((None, Some(format!("{error:#}"))))
        }
        Err(error) => Err(error),
    }
}

fn compute_keys(ring: Keyring<'_>) -> Result<Computed> {
    let (graph, cache) = (ring.graph, ring.cache);
    let mut hashes = Hashes::default();
    let mut keys: Vec<Option<String>> = vec![None; graph.nodes.len()];
    let mut early = keys.clone();
    let mut setups = Setups::new(graph);
    let mut unread = BTreeMap::new();
    crate::tools::forget_sql_folders();
    for index in graph.levels.iter().flatten().copied() {
        let key = usable_key(ring, index, &keys, &mut hashes, cache);
        let (mut key, why) = without_unreadable(key)?;
        if let Some(why) = why {
            drop(unread.insert(index, why));
        }
        let mut before = key.clone();
        if setups.are_in_front_of(index) {
            let system = Some(machine::system());
            let ring = Keyring { system, ..ring };
            let found = usable_key(ring, index, &early, &mut hashes, cache);
            (before, _) = without_unreadable(found)?;
            let node = graph.nodes.get(index).filter(|node| !node.spec.setup);
            let kept = |key: &Option<String>| cache.fitting(node?, key.as_ref()?);
            if kept(&key).is_none()
                && let Some(record) = kept(&before)
            {
                key = Some(record.key);
                setups.found_without(index);
            }
        }
        if let Some(node) = graph.nodes.get(index) {
            drop(setups.owed_to(index, &node.deps));
        }
        for (all, key) in [(&mut keys, key), (&mut early, before)] {
            if let Some(slot) = all.get_mut(index) {
                *slot = key;
            }
        }
    }
    Ok(Computed {
        keys,
        setups,
        hashes,
        unread,
    })
}

fn whys(ring: Keyring<'_>, statuses: &[&str], keys: &mut Computed) -> Result<Vec<Vec<Reason>>> {
    let planned = ring.graph.nodes.iter().zip(statuses);
    let mut told = why::Told::default();
    planned
        .enumerate()
        .map(|(index, (node, status))| {
            if *status == "cached" {
                return Ok(Vec::new());
            }
            let mut notes = Notes::none();
            let key = keys.keys.get(index).cloned().flatten();
            let last = key.as_ref().and_then(|_| ring.loaded.store.load(node));
            if last.is_some() {
                notes = ring.loaded.store.notes_to_compare(Want::Notes);
                let again = node_key(ring, index, &keys.keys, &mut keys.hashes, &mut notes);
                drop(without_unreadable(again)?);
            }
            let question = Question {
                ring,
                node,
                keys: &keys.keys,
                unread: keys.unread.get(&index).map(String::as_str),
                is_told: false,
                last,
            };
            let mut reasons = question.answer(key.as_deref(), &notes);
            why::say_once(&mut reasons, &mut told);
            Ok(reasons)
        })
        .collect()
}

fn place_of(root: &Path, dir: &Path) -> String {
    let (root, dir) = (dunce::simplified(root), dunce::simplified(dir));
    if dir.starts_with(root) {
        relative_dir(root, dir)
    } else {
        crate::workspaces::seen_from(root, dir)
    }
}

fn place_of_a_text(root: &Path, text: &str) -> String {
    if Path::new(text).is_absolute() {
        place_of(root, Path::new(text))
    } else {
        text.to_owned()
    }
}

fn shown(root: &Path, path: &Path) -> String {
    let is_below = |top: &Path| dunce::simplified(path).starts_with(dunce::simplified(top));
    if path.is_relative() || is_below(root) {
        return place_of_a_text(root, &path.to_string_lossy());
    }
    let home = std::env::home_dir().filter(|home| is_below(home));
    home.map_or_else(
        || programs::name_of(path),
        |home| format!("~/{}", place_of(&home, path)),
    )
}

fn relative_dir(root: &Path, dir: &Path) -> String {
    let relative = crate::engine::relative(root, dir);
    if relative.is_empty() {
        ".".to_owned()
    } else {
        relative
    }
}

fn planned(graph: &Graph, keys: &Computed, cache: &Cache, index: usize) -> &'static str {
    if graph.nodes.get(index).is_some_and(|node| node.spec.setup) {
        let mut users = graph
            .nodes
            .iter()
            .enumerate()
            .filter(|(user, node)| node.deps.contains(&index) || keys.setups.is_owed(index, *user))
            .map(|(user, _)| planned(graph, keys, cache, user) == "cached")
            .peekable();
        if users.peek().is_some() && users.all(|is_cached| is_cached) {
            return "cached";
        }
    }
    match keys.keys.get(index).cloned().flatten() {
        None => "uncached",
        Some(key)
            if graph.nodes.get(index).is_some_and(|node| {
                if node.spec.setup {
                    setup::is_current(cache, node, &key)
                } else {
                    cache.fitting(node, &key).is_some()
                }
            }) =>
        {
            "cached"
        }
        Some(_) => "run",
    }
}

fn secrets_or_none(graph: &Graph, loaded: &Loaded) -> Secrets {
    Secrets::gather(&graph.nodes, loaded).unwrap_or_else(|error| {
        let shown = format!("{error:#}");
        drop(writeln!(
            std::io::stderr(),
            "rasp: {}",
            visible_lines(&shown)
        ));
        Secrets::default()
    })
}

pub(crate) fn plan(args: &PlanArgs) -> Result<ExitCode> {
    let options = &args.selection.options;
    let loaded = load(options.config.as_deref())?;
    let graph = build(&loaded, &args.selection.target, &[], options, None)?;
    let cache = Cache::new(&loaded.root);
    let secrets = secrets_or_none(&graph, &loaded);
    let base = affected_base(&graph, &loaded)?;
    let ring = Keyring {
        graph: &graph,
        loaded: &loaded,
        secrets: &secrets,
        cache: &cache,
        base: base.as_ref(),
        brought: &[],
        system: None,
    };
    let mut keys = compute_keys(ring)?;
    loaded.around.keep_what_was_learned(&cache);
    let statuses = (0..graph.nodes.len()).map(|index| planned(&graph, &keys, &cache, index));
    let statuses: Vec<&str> = statuses.collect();
    let whys = whys(ring, &statuses, &mut keys)?;
    let planned = Planned {
        graph: &graph,
        loaded: &loaded,
        keys: &keys.keys,
        statuses: &statuses,
        whys: &whys,
    };
    let mut out = std::io::stdout().lock();
    if args.json {
        writeln!(out, "{}", serde_json::to_string_pretty(&planned.json())?)?;
    } else {
        planned.print(&mut out)?;
    }
    Ok(ExitCode::SUCCESS)
}

#[derive(Debug, Clone, Copy)]
struct Planned<'a> {
    graph: &'a Graph,
    loaded: &'a Loaded,
    keys: &'a [Option<String>],
    statuses: &'a [&'static str],
    whys: &'a [Vec<Reason>],
}

impl Planned<'_> {
    fn status(self, index: usize) -> &'static str {
        self.statuses.get(index).copied().unwrap_or("uncached")
    }

    fn json(self) -> serde_json::Value {
        let Self {
            graph,
            loaded,
            keys,
            whys,
            ..
        } = self;
        let nodes: Vec<_> = graph
        .levels
        .iter()
        .enumerate()
        .flat_map(|(level, bucket)| bucket.iter().map(move |index| (level, *index)))
        .filter_map(|(level, index)| graph.nodes.get(index).map(|node| (level, index, node)))
        .map(|(level, index, node)| {
            json!({
                "id": node.id,
                "task": node.task,
                "package": node.package,
                "dir": relative_dir(&loaded.root, &node.dir),
                "command": node.spec.command_label(),
                "kind": if node.spec.run.is_some() { "run" } else if node.spec.step.is_some() { "step" } else { "group" },
                "deps": node.deps.iter().filter_map(|d| graph.nodes.get(*d)).map(|d| d.id.clone()).collect::<Vec<_>>(),
                "level": level + 1,
                "inputs": inputs_for(node),
                "outputs": node.spec.outputs,
                "envFile": node.spec.env_file,
                "needsEnv": node.spec.needs_env,
                "serves": node.spec.serves,
                "key": keys.get(index).cloned().flatten(),
                "status": self.status(index),
                "why": whys.get(index),
            })
        })
        .collect();
        json!({
            "target": graph.name,
            "kind": graph.kind.label(),
            "description": graph.description,
            "parallel": graph.parallel,
            "failFast": graph.fail_fast,
            "affected": graph.affected.as_ref().map(|scope| json!({
                "base": scope.base,
                "all": scope.all,
                "packages": scope.packages,
            })),
            "levels": graph.levels.len(),
            "nodes": nodes,
        })
    }

    fn print(self, out: &mut dyn std::io::Write) -> Result<()> {
        let Self { graph, whys, .. } = self;
        let style = Style::stdout();
        let would_run = (0..graph.nodes.len())
            .filter(|i| self.status(*i) != "cached")
            .count();
        crate::footer::say(format!("Planned {}", plural(graph.nodes.len(), "task")));
        writeln!(
            out,
            "{} {}{}: {}, {} would run, {} cached, up to {} at once",
            style.bold(graph.kind.label()),
            style.bold(&visible(&graph.name)),
            graph
                .description
                .as_deref()
                .map_or_default(|d| format!(" {}", style.dim(&format!("({})", visible_lines(d))))),
            plural(graph.nodes.len(), "task"),
            would_run,
            graph.nodes.len() - would_run,
            graph.parallel
        )?;
        if let Some(scope) = &graph.affected {
            let packages: Vec<&str> = scope.packages.iter().map(String::as_str).collect();
            writeln!(
                out,
                "affected since {}: {}",
                scope.base,
                if scope.all {
                    "every package (a workspace-wide file changed)".to_owned()
                } else if packages.is_empty() {
                    "no workspace packages".to_owned()
                } else {
                    visible(&packages.join(", ")).into_owned()
                }
            )?;
        }
        let waiting = whys.iter().filter(|why| why::in_short(why).is_some());
        let are_all_new =
            waiting.clone().count() > 1 && waiting.clone().all(|why| why::is_first(why));
        if are_all_new {
            writeln!(out, "{}", style.dim(ALL_NEW))?;
        }
        let width = graph.nodes.iter().map(|n| n.id.len()).max().unwrap_or(0);
        for (level, bucket) in graph.levels.iter().enumerate() {
            writeln!(out, "{}", style.dim(&format!("level {}", level + 1)))?;
            for index in bucket {
                let Some(node) = graph.nodes.get(*index) else {
                    continue;
                };
                let state = match self.status(*index) {
                    "cached" => style.green("cached  "),
                    "run" => style.yellow("run     "),
                    _ => style.cyan("uncached"),
                };
                let mut line = format!(
                    "  {:width$}  {state}  {}",
                    visible(&node.id),
                    style.dim(&visible_lines(&node.spec.command_label()))
                );
                if !node.deps.is_empty() {
                    let deps: Vec<&str> = node
                        .deps
                        .iter()
                        .filter_map(|d| graph.nodes.get(*d))
                        .map(|d| d.id.as_str())
                        .collect();
                    _ = write!(line, "  <- {}", visible(&deps.join(", ")));
                }
                writeln!(out, "{}", line.trim_end())?;
                let why = whys
                    .get(*index)
                    .filter(|why| !are_all_new || !why::is_first(why));
                if let Some(why) = why.and_then(|why| why::in_short(why)) {
                    writeln!(out, "    {}", style.dim(&format!("because {why}")))?;
                }
            }
        }
        Ok(())
    }
}

#[derive(Debug)]
struct Message {
    index: usize,
    result: Result<Finished>,
}

#[derive(Debug, Clone, Copy)]
struct Printer {
    style: Style,
    detail: Detail,
    grouped: bool,
    says_it_is_new: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Detail {
    Everything,
    Failures,
    Nothing,
}

impl Printer {
    fn print(self, out: &mut dyn std::io::Write, outcome: &Outcome) -> Result<()> {
        let style = self.style;
        let mark = match outcome.status {
            Status::Passed | Status::Cached => {
                style.passed(outcome.skipped_files || !outcome.failed.is_empty())
            }
            Status::Failed => style.red("✗"),
            Status::Skipped => style.dim("-"),
        };
        let detail = match outcome.status {
            Status::Cached => style.dim(outcome.reason.as_deref().unwrap_or("cached")),
            Status::Skipped => style.dim(outcome.reason.as_deref().unwrap_or("skipped")),
            Status::Failed => {
                let verdict = if outcome.failed.is_empty() {
                    "failed".to_owned()
                } else {
                    format!("incomplete: {}", crate::engine::describe(&outcome.failed))
                };
                style.red(&outcome.code.map_or_else(
                    || format!("{verdict}, {}", duration(outcome.duration)),
                    |code| format!("{verdict}, exit {code}, {}", duration(outcome.duration)),
                ))
            }
            Status::Passed if !outcome.failed.is_empty() => style.yellow(&format!(
                "incomplete: {}, {}",
                crate::engine::describe(&outcome.failed),
                duration(outcome.duration)
            )),
            Status::Passed => style.dim(&duration(outcome.duration)),
        };
        let wanted = match self.detail {
            Detail::Everything => outcome.status != Status::Skipped,
            Detail::Failures => {
                outcome.status == Status::Failed
                    || !outcome.diagnostics.is_empty()
                    || !outcome.failed.is_empty()
            }
            Detail::Nothing => false,
        };
        let body = wanted && (!outcome.log.trim().is_empty() || !outcome.diagnostics.is_empty());
        if self.grouped && body {
            writeln!(out, "::group::{} {}", outcome.id, outcome.status.label())?;
        }
        writeln!(
            out,
            "{mark} {} {}",
            style.bold(&visible(&outcome.id)),
            detail
        )?;
        if self.detail != Detail::Nothing
            && (self.says_it_is_new || !why::is_first(&outcome.why))
            && let Some(line) = why::line(&outcome.why)
        {
            writeln!(out, "  {}", style.dim(&line))?;
        }
        if body {
            for line in outcome.log.trim_end().lines() {
                writeln!(out, "  {line}")?;
            }
            for d in &outcome.diagnostics {
                let line = crate::output::diagnostic_line(d);
                writeln!(out, "  {}", visible_lines(&line))?;
            }
        }
        if self.grouped && body {
            writeln!(out, "::endgroup::")?;
        }
        Ok(())
    }
}

fn parse_reports(raw: &[String]) -> Result<Vec<(report::Kind, PathBuf)>> {
    raw.iter()
        .map(|item| {
            let (format, path) = item.split_once('=').with_context(|| {
                format!("--report takes FORMAT=PATH, like junit=rasp.xml, not `{item}`")
            })?;
            Ok((report::Kind::parse(format)?, PathBuf::from(path)))
        })
        .collect()
}

#[derive(Debug)]
struct Scheduler<'a> {
    graph: &'a Graph,
    loaded: &'a Loaded,
    secrets: &'a Secrets,
    cache: Cache,
    base: Option<String>,
    use_cache: bool,
    force: bool,
    printer: Printer,
    keys: Vec<Option<String>>,
    early: Vec<Option<String>>,
    put_off: Option<BTreeSet<usize>>,
    readings: BTreeMap<usize, BTreeMap<usize, Reading>>,
    setups: Setups,
    hashes: Hashes,
    patterns: HashMap<Arc<Hashed>, Arc<Reads>>,
    unread: BTreeMap<usize, String>,
    outcomes: Vec<Option<Outcome>>,
    started: Vec<bool>,
    demanded: Vec<bool>,
    stopped: bool,
    refused: Option<String>,
    running: usize,
    files: Files,
    witness: Witness,
    scenes: BTreeMap<usize, Vec<(Arc<Hashed>, Scene)>>,
    made: BTreeMap<usize, Vec<PathBuf>>,
    notes: BTreeMap<usize, Notes>,
    whys: BTreeMap<usize, Vec<Reason>>,
    told: why::Told,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Files {
    Known,
    Changed,
}

#[derive(Debug, Clone, Copy)]
enum Next {
    Wait,
    Done,
    Start,
    Demanded,
}

const ALL_NEW: &str = "no earlier run of any of them is in the cache";
const UP_TO_DATE: &str = "up to date";
const NOT_NEEDED: &str = "not needed, every task that uses it is cached";

impl Scheduler<'_> {
    fn is_setup(&self, index: usize) -> bool {
        self.graph
            .nodes
            .get(index)
            .is_some_and(|node| node.spec.setup)
    }

    fn is_demanded(&self, index: usize) -> bool {
        self.demanded.get(index).copied().unwrap_or(false)
    }

    fn demand(&mut self, indexes: &[usize]) {
        for index in indexes {
            if let Some(slot) = self.demanded.get_mut(*index) {
                *slot = true;
            }
        }
    }

    fn prepare(&mut self) {
        for index in 0..self.graph.nodes.len() {
            let is_on_demand =
                self.is_setup(index) && self.graph.nodes.iter().any(|n| n.deps.contains(&index));
            if !is_on_demand {
                self.demand(&[index]);
            }
        }
    }

    fn waits_behind(&self, setups: &[usize]) -> bool {
        let mut queue = setups.to_vec();
        let mut seen = BTreeSet::new();
        while let Some(index) = queue.pop() {
            for dep in self
                .graph
                .nodes
                .get(index)
                .into_iter()
                .flat_map(|n| &n.deps)
            {
                if self.is_setup(*dep) {
                    if seen.insert(*dep) {
                        queue.push(*dep);
                    }
                } else if self.outcomes.get(*dep).is_none_or(Option::is_none) {
                    return true;
                }
            }
        }
        false
    }

    fn blocked_by<'b>(&self, mut deps: impl Iterator<Item = &'b usize>) -> Option<String> {
        let has_no_result =
            |outcome: &&Outcome| matches!(outcome.status, Status::Failed | Status::Skipped);
        deps.find_map(|dep| self.outcomes.get(*dep)?.as_ref().filter(has_no_result))
            .map(|outcome| outcome.id.clone())
    }

    fn with_deps(&self, first: &[usize], follow: impl Fn(usize) -> bool) -> Vec<usize> {
        let mut wanted: BTreeSet<usize> = first.iter().copied().collect();
        let mut queue = first.to_vec();
        while let Some(next) = queue.pop() {
            for dep in self
                .graph
                .nodes
                .get(next)
                .into_iter()
                .flat_map(|node| &node.deps)
            {
                if follow(*dep) && wanted.insert(*dep) {
                    queue.push(*dep);
                }
            }
        }
        let in_order = self.graph.levels.iter().flatten().copied();
        in_order.filter(|index| wanted.contains(index)).collect()
    }

    fn refresh(&mut self, setups: &[usize]) -> Result<()> {
        let wanted = self.with_deps(setups, |dep| self.is_setup(dep) && !self.is_demanded(dep));
        for index in wanted {
            let key = self.key(index)?;
            self.learn(index, key, usable_key)?;
        }
        Ok(())
    }

    fn list_again_beside_a_task(&mut self) {
        if self.running > 0 {
            self.hashes.forget_the_list();
        }
    }

    fn key(&mut self, index: usize) -> Result<Option<String>> {
        self.list_again_beside_a_task();
        let ring = Keyring {
            graph: self.graph,
            loaded: self.loaded,
            secrets: self.secrets,
            cache: &self.cache,
            base: self.base.as_ref(),
            brought: &[],
            system: None,
        };
        let key = usable_key(ring, index, &self.keys, &mut self.hashes, &self.cache);
        without_unreadable(key).map(|(key, why)| {
            if let Some(why) = why {
                drop(self.unread.insert(index, why));
            }
            key
        })
    }

    fn own_key(&mut self, index: usize) -> Result<Option<String>> {
        self.key_with(index, self.base.clone().as_ref(), &mut Notes::none())
    }

    fn noted_key(&mut self, index: usize) -> Result<Option<String>> {
        let mut notes = self.loaded.store.notes_to_keep(Want::Both);
        let key = self.key_with(index, self.base.clone().as_ref(), &mut notes)?;
        drop(self.notes.insert(index, notes));
        Ok(key)
    }

    fn note_a_hit(&mut self, index: usize, node: &Node, key: &str) -> Result<()> {
        let store = &self.loaded.store;
        if !store.has_to_learn(node, key) {
            return Ok(());
        }
        let base = self.base.clone().filter(|_| node.follows_affected());
        let bases = std::iter::once(None).chain(base.as_ref().map(Some));
        for base in bases {
            let mut notes = store.notes_to_keep(Want::Both);
            if self.key_with(index, base, &mut notes)?.as_deref() == Some(key) {
                let folder = relative_dir(&self.loaded.root, &node.dir);
                store.keep(node, folder, key, End::Kept, &notes);
                break;
            }
        }
        Ok(())
    }

    fn explain(&mut self, index: usize, node: &Node) -> Vec<Reason> {
        if !self.use_cache {
            return Reason::option("--no-cache");
        }
        if self.force {
            return Reason::option("--force");
        }
        let question = Question {
            ring: Keyring {
                graph: self.graph,
                loaded: self.loaded,
                secrets: self.secrets,
                cache: &self.cache,
                base: self.base.as_ref(),
                brought: &[],
                system: None,
            },
            node,
            keys: &self.keys,
            unread: self.unread.get(&index).map(String::as_str),
            is_told: true,
            last: self.loaded.store.load(node),
        };
        let key = self.keys.get(index).and_then(Option::as_deref);
        let nothing = Notes::none();
        let mut reasons = question.answer(key, self.notes.get(&index).unwrap_or(&nothing));
        why::say_once(&mut reasons, &mut self.told);
        reasons
    }

    fn keep_last_run(&mut self, index: usize, node: &Node, key: Option<&str>, end: End) {
        if let Some((key, notes)) = key.zip(self.notes.remove(&index)) {
            let folder = relative_dir(&self.loaded.root, &node.dir);
            self.loaded.store.keep(node, folder, key, end, &notes);
        }
    }

    fn key_with(
        &mut self,
        index: usize,
        base: Option<&String>,
        notes: &mut Notes,
    ) -> Result<Option<String>> {
        self.list_again_beside_a_task();
        let ring = Keyring {
            graph: self.graph,
            loaded: self.loaded,
            secrets: self.secrets,
            cache: &self.cache,
            base,
            brought: &[],
            system: None,
        };
        let key = node_key(ring, index, &self.keys, &mut self.hashes, notes);
        without_unreadable(key).map(|(key, _)| key)
    }

    fn early_key(
        &mut self,
        index: usize,
        base: Option<&String>,
        find: HowToFind,
    ) -> Result<Option<String>> {
        self.list_again_beside_a_task();
        let brought = self.setups.have_brought(index);
        let ring = Keyring {
            graph: self.graph,
            loaded: self.loaded,
            secrets: self.secrets,
            cache: &self.cache,
            base,
            brought: &brought,
            system: Some(machine::system()),
        };
        let key = find(ring, index, &self.early, &mut self.hashes, &self.cache);
        without_unreadable(key).map(|(key, _)| key)
    }

    fn learn(&mut self, index: usize, key: Option<String>, find: HowToFind) -> Result<()> {
        let is_behind = key.is_some() && self.setups.are_in_front_of(index);
        self.remember(index, key);
        if !is_behind {
            return Ok(());
        }
        if let Some(put_off) = &mut self.put_off {
            _ = put_off.insert(index);
            return Ok(());
        }
        self.learn_early(index, find)
    }

    fn learn_early(&mut self, index: usize, find: HowToFind) -> Result<()> {
        let early = self.early_key(index, self.base.clone().as_ref(), find)?;
        if let Some(slot) = self.early.get_mut(index) {
            *slot = early;
        }
        Ok(())
    }

    fn before_a_change(&mut self) -> Result<()> {
        let Some(put_off) = self.put_off.take().filter(|all| !all.is_empty()) else {
            return Ok(());
        };
        for index in self.graph.levels.iter().flatten().copied() {
            if put_off.contains(&index) && self.keys.get(index).is_some_and(Option::is_some) {
                self.learn_early(index, usable_key)?;
            }
        }
        Ok(())
    }

    fn early_of(&self, index: usize) -> Option<String> {
        let early = self.early.get(index).cloned().flatten();
        early.filter(|_| self.setups.are_in_front_of(index))
    }

    fn known_by_itself(&mut self, index: usize, after: Option<&String>) -> Result<Option<String>> {
        self.list_again_beside_a_task();
        let before = self.keys.get(index).cloned().flatten();
        if !self.setups.are_in_front_of(index) || after.is_none() || after == before.as_ref() {
            return Ok(None);
        }
        let brought = self.setups.brought_by(index);
        let ring = Keyring {
            graph: self.graph,
            loaded: self.loaded,
            secrets: self.secrets,
            cache: &self.cache,
            base: self.base.as_ref(),
            brought: &brought,
            system: None,
        };
        let hashes = &mut self.hashes;
        let key = node_key(ring, index, &self.keys, hashes, &mut Notes::none());
        if key.ok().flatten() != before {
            return Ok(None);
        }
        if !self.is_setup(index) {
            return Ok(before);
        }
        drop(self.noted_key(index)?);
        self.learn(index, after.cloned(), own_key)?;
        Ok(after.cloned())
    }

    fn store(&self, index: usize, node: &Node, record: &mut Record) -> Result<()> {
        if node.spec.setup {
            return setup::remember(&self.cache, node, &record.key);
        }
        self.cache.store(node, record, self.force)?;
        match self
            .early_of(index)
            .filter(|_| self.setups.have_run_for(index))
        {
            Some(early) => self.cache.point(&early, &record.key),
            None => Ok(()),
        }
    }

    fn reading(&mut self, index: usize) -> Option<Reading> {
        let node = self.graph.nodes.get(index)?;
        look_anew_after_a_change(self.loaded, &self.hashes);
        let Some(wanted) = Hashed::of(node) else {
            return Some(Reading::default());
        };
        self.list_again_beside_a_task();
        let reading = read_by(&wanted, (index, node), self.loaded, &mut self.hashes);
        reading
            .ok()
            .filter(|reading| reading.beyond.doubt.is_none())
    }

    fn machine(&self, index: usize, reading: &Reading) -> Option<Machine> {
        let Reading {
            content,
            own,
            beyond,
        } = reading;
        let node = self.graph.nodes.get(index)?;
        let ring = Keyring {
            graph: self.graph,
            loaded: self.loaded,
            secrets: self.secrets,
            cache: &self.cache,
            base: None,
            brought: &[],
            system: None,
        };
        if let Some(step) = step_of(node) {
            let tools = step::tools(step, self.loaded, &node.dir, &content.files, &[])?;
            return Some(Machine::holding(tools));
        }
        let (task, notes) = ((node, own.as_ref()), &mut Notes::none());
        let mut machine = look_at_the_machine(ring, task, content, &beyond.read, notes)?;
        for (step, node) in own.iter().flat_map(|own| &own.steps) {
            let tools = step::tools(*step, self.loaded, &node.dir, &content.files, &[])?;
            machine.tools.extend(tools);
        }
        Some(machine)
    }

    fn machines(&self, readings: &BTreeMap<usize, Reading>) -> Machines {
        let readings = readings.iter();
        readings
            .filter_map(|(index, reading)| Some((*index, self.machine(*index, reading)?)))
            .collect()
    }

    fn start(&mut self, index: usize, node: &Node) {
        let is_tracked = self.setups.are_in_front_of(index) && Hashed::of(node).is_some();
        let seen = is_tracked.then(|| {
            let users = self.setups.users_of(index).into_iter();
            let readings = users
                .filter_map(|user| Some((user, self.reading(user)?)))
                .collect();
            let seen = self.machines(&readings);
            drop(self.readings.insert(index, readings));
            seen
        });
        self.setups.start(index, seen);
    }

    fn end(&mut self, index: usize, has_passed: bool) {
        let readings = self.readings.remove(&index).unwrap_or_default();
        let seen = self.setups.end(index).filter(|_| has_passed);
        let Some((before, beside)) = seen else {
            return;
        };
        let after = self.machines(&readings);
        let mut setups = std::mem::take(&mut self.setups);
        setups.compare(self.graph, index, &before, &after, || {
            let beside = beside.iter().map(|other| {
                let reading = self.reading(*other);
                Beside {
                    is_setup: self.is_setup(*other),
                    machine: reading.and_then(|reading| self.machine(*other, &reading)),
                }
            });
            beside.collect()
        });
        self.setups = setups;
    }

    fn content(&self, wanted: &Hashed) -> Option<Arc<Content>> {
        if wanted.inputs.is_empty() {
            return Some(Arc::default());
        }
        self.hashes.get(wanted).map(Arc::clone)
    }

    fn watch(&mut self, index: usize, node: &Node) -> Result<()> {
        self.list_again_beside_a_task();
        if self.running == 0 {
            self.witness.rest();
        }
        let Some((wanted, content)) =
            self.keys.get(index).and_then(Option::as_ref).and_then(|_| {
                let wanted = Hashed::of(node)?;
                let content = self.content(&wanted)?;
                Some((wanted, content))
            })
        else {
            return Ok(());
        };
        let own = Own::of(node, self.loaded, &content.files);
        let steps = steps_behind(node, own.as_ref());
        let chooses_sql = read_sql(&steps);
        let reads = Reads::new(&wanted.inputs, &wanted.outputs, chooses_sql)?;
        let mut others = self.loaded.configs.clone();
        if chooses_sql {
            others.extend(content.choosers.iter().cloned());
        }
        let outputs = Reads::new(&wanted.outputs, &[], false)?;
        let made = self
            .with_deps(&[index], |_| true)
            .into_iter()
            .filter_map(|dep| self.made.get(&dep))
            .flatten()
            .filter(|path| {
                let name = path.strip_prefix(&node.dir);
                !name.is_ok_and(|name| outputs.file(&name.to_string_lossy().replace('\\', "/")))
            });
        others.extend(scene::looks(made.cloned()));
        let mut beside = global_files(node);
        let mut beyond = Vec::new();
        for (step, node) in &steps {
            let around = step::files_around(node, *step, self.loaded, &content.files);
            let compared = compared_files(node, self.loaded, &content);
            let (Ok(around), Ok(compared)) = (around, compared) else {
                self.remember(index, None);
                return Ok(());
            };
            beside.extend(around);
            others.extend(scene::looks(compared));
            beyond.extend(Hashed::around(node, self.loaded, &content.files));
        }
        others.extend(scene::looks(beside.into_iter().map(|(_, path)| path)));
        let read = (&wanted, &content);
        let task = (index, node);
        let named = Beyond::of(task, &steps, self.loaded, read, &mut self.hashes, false)?;
        others.extend(scene::looks(named.files));
        let top = node.workspace.as_deref();
        let top = top.filter(|_| !node.upstream.is_empty());
        let scene = self.witness.begin(&node.dir, top, content, reads, others);
        let mut scenes = vec![(Arc::new(wanted), scene)];
        for project in beyond {
            let Some(content) = self.content(&project) else {
                continue;
            };
            let reads = Arc::new(Reads::new(&project.inputs, &project.outputs, false)?);
            let scene =
                self.witness
                    .begin_with_the_last(&project.dir, top, content, reads, Vec::new());
            scenes.push((Arc::new(project), scene));
        }
        for (wanted, content) in named.read {
            let reads = self.reads_of(&wanted)?;
            let scene = self
                .witness
                .begin_upstream(&wanted.dir, top, content, reads);
            scenes.push((wanted, scene));
        }
        drop(self.scenes.insert(index, scenes));
        Ok(())
    }

    fn content_if_its_reads_count(&self, node: &Node) -> Option<Arc<Content>> {
        let content = self.content(&Hashed::of(node)?)?;
        let own = Own::of(node, self.loaded, &content.files);
        let steps = steps_behind(node, own.as_ref());
        let counts = steps.iter().any(|(_, node)| beyond::counts(node));
        counts.then_some(content)
    }

    fn task(&self, index: usize, node: &Node) -> (usize, bool) {
        (index, self.content_if_its_reads_count(node).is_some())
    }

    fn beyond(&self, node: &Node, finished: &Finished) -> Result<beyond::Digests, String> {
        let Some(content) = self.content_if_its_reads_count(node) else {
            return Ok(beyond::Digests::new());
        };
        beyond::of(&node.dir, &content, finished.reads.clone(), finished.since)
            .map_err(|path| crate::engine::relative(&self.loaded.root, &path))
    }

    fn doubt(&mut self, index: usize, passing: &[PathBuf]) -> Option<String> {
        let scenes = self.scenes.remove(&index)?;
        let found = scenes.iter().filter_map(|(wanted, scene)| {
            let now = self.hashes.get(wanted).map(Arc::clone);
            Some((
                scene,
                now.or_else(|| wanted.inputs.is_empty().then(Arc::default))?,
            ))
        });
        self.witness.first_doubt(found, passing)
    }

    fn reads_of(&mut self, wanted: &Arc<Hashed>) -> Result<Arc<Reads>> {
        if let Some(known) = self.patterns.get(wanted) {
            return Ok(Arc::clone(known));
        }
        let reads = Arc::new(Reads::new(&wanted.inputs, &wanted.outputs, false)?);
        drop(self.patterns.insert(Arc::clone(wanted), Arc::clone(&reads)));
        Ok(reads)
    }

    fn note_outputs(&mut self, index: usize, node: &Node, record: &Record) {
        let outputs = record.outputs.iter().chain(record.links.keys());
        let outputs = outputs.map(|path| node.dir.join(path));
        drop(self.made.insert(index, outputs.collect()));
    }

    fn keys_to_drop(&mut self, index: usize) -> Vec<String> {
        if !self.use_cache {
            for next in self.with_deps(&[index], |dep| dep != index) {
                if next != index && self.keys.get(next).is_none_or(Option::is_none) {
                    let key = self.key(next).ok().flatten();
                    drop(self.learn(next, key, usable_key));
                }
            }
        }
        let started_with = self.keys.get(index).cloned().flatten();
        let own = self.own_key(index).ok().flatten();
        let whole = self.key_with(index, None, &mut Notes::none());
        let mut keys = vec![started_with, own, whole.ok().flatten()];
        if self.setups.are_in_front_of(index) {
            keys.push(self.early_of(index));
            for base in [self.base.clone(), None] {
                let early = self.early_key(index, base.as_ref(), own_key);
                keys.push(early.ok().flatten());
            }
        }
        keys.into_iter().flatten().collect()
    }

    fn warn(&self, out: &mut dyn std::io::Write, text: &str) -> Result<()> {
        let style = self.printer.style;
        Ok(writeln!(
            out,
            "{} {}",
            style.yellow("!"),
            style.dim(&visible_lines(text))
        )?)
    }

    fn remember(&mut self, index: usize, key: Option<String>) {
        if let Some(slot) = self.early.get_mut(index) {
            slot.clone_from(&key);
        }
        if let Some(slot) = self.keys.get_mut(index) {
            *slot = key;
        }
    }

    fn settle(&mut self, out: &mut dyn std::io::Write) -> Result<()> {
        let graph = self.graph;
        for (index, node) in graph.nodes.iter().enumerate() {
            if !self.started.get(index).copied().unwrap_or(true) {
                let every_user_is_cached = self
                    .outcomes
                    .iter()
                    .flatten()
                    .all(|o| o.status != Status::Skipped);
                let skipped = Self::skipped(node, None);
                let outcome = if every_user_is_cached {
                    Outcome {
                        status: Status::Cached,
                        reason: Some(NOT_NEEDED.to_owned()),
                        ..skipped
                    }
                } else {
                    skipped
                };
                self.finish(out, index, outcome)?;
            }
        }
        Ok(())
    }

    fn finish(
        &mut self,
        out: &mut dyn std::io::Write,
        index: usize,
        outcome: Outcome,
    ) -> Result<()> {
        self.printer.print(out, &outcome)?;
        if let Some(slot) = self.started.get_mut(index) {
            *slot = true;
        }
        if let Some(slot) = self.outcomes.get_mut(index) {
            *slot = Some(outcome);
        }
        Ok(())
    }

    fn skipped(node: &Node, blocked_by: Option<String>) -> Outcome {
        let reason = blocked_by.map_or_else(
            || "skipped after an earlier failure".to_owned(),
            |dep| format!("skipped, {dep} did not pass"),
        );
        Outcome {
            id: node.id.clone(),
            command: node.spec.command_label(),
            status: Status::Skipped,
            code: None,
            log: String::new(),
            diagnostics: Vec::new(),
            failed: Vec::new(),
            duration: Duration::ZERO,
            reason: Some(reason),
            why: Vec::new(),
            skipped_files: false,
        }
    }

    fn cached(
        &mut self,
        index: usize,
        node: &Node,
        key: Option<&String>,
        out: &mut dyn std::io::Write,
    ) -> Result<Option<Outcome>> {
        let Some(key) = key.filter(|_| !self.force) else {
            return Ok(None);
        };
        let Some(mut record) = self.cache.fitting(node, key) else {
            return Ok(None);
        };
        if !node.spec.outputs.is_empty() {
            self.before_a_change()?;
        }
        loop {
            match self.cache.restore(node, &record) {
                Ok(0) => break,
                Ok(_) => {
                    self.hashes.clear();
                    break;
                }
                Err(error) => {
                    self.hashes.clear();
                    if let Some(newer) = self.cache.fitting(node, key)
                        && newer.folder != record.folder
                    {
                        record = newer;
                        continue;
                    }
                    writeln!(
                        out,
                        "{} {}",
                        self.printer.style.yellow("!"),
                        self.printer
                            .style
                            .dim(&visible_lines(&format!("{}: {error:#}", node.id)))
                    )?;
                    return Ok(None);
                }
            }
        }
        self.note_outputs(index, node, &record);
        if record.key != *key {
            self.setups.found_without(index);
            if let Some(slot) = self.keys.get_mut(index) {
                *slot = Some(record.key);
            }
        }
        self.secrets.hide(&mut record.log);
        self.secrets.hide_in(&mut record.diagnostics, &mut []);
        Ok(Some(Outcome {
            id: node.id.clone(),
            command: node.spec.command_label(),
            status: Status::Cached,
            code: Some(0),
            log: record.log,
            diagnostics: record.diagnostics,
            failed: Vec::new(),
            duration: Duration::from_millis(u64::try_from(record.duration_ms).unwrap_or(u64::MAX)),
            reason: None,
            why: Vec::new(),
            skipped_files: record.skipped,
        }))
    }

    fn next(&mut self, index: usize, out: &mut dyn std::io::Write) -> Result<Next> {
        let graph = self.graph;
        let Some(node) = graph.nodes.get(index) else {
            return Ok(Next::Wait);
        };
        if self.started.get(index).copied().unwrap_or(true) || !self.is_demanded(index) {
            return Ok(Next::Wait);
        }
        let missing: Vec<usize> = node
            .deps
            .iter()
            .copied()
            .filter(|dep| self.outcomes.get(*dep).is_none_or(Option::is_none))
            .collect();
        let mut owed = self.setups.owed_to(index, &node.deps);
        let blocked_by = self.blocked_by(node.deps.iter().chain(&owed));
        if blocked_by.is_some() || self.stopped {
            let outcome = Self::skipped(node, blocked_by);
            self.finish(out, index, outcome)?;
            return Ok(Next::Done);
        }
        owed.retain(|setup| self.outcomes.get(*setup).is_none_or(Option::is_none));
        let mut undemanded: Vec<usize> = missing
            .iter()
            .copied()
            .filter(|dep| !self.is_demanded(*dep))
            .collect();
        if missing.len() > undemanded.len()
            || owed.iter().any(|setup| self.is_demanded(*setup))
            || missing.is_empty() && self.running >= graph.parallel
        {
            return Ok(Next::Wait);
        }
        if self.files == Files::Changed {
            crate::tools::forget_sql_folders();
        }
        if self.running == 0 {
            self.files = Files::Known;
        }
        if !undemanded.is_empty() {
            if self.waits_behind(&undemanded) {
                return Ok(Next::Wait);
            }
            if self.use_cache {
                self.refresh(&undemanded)?;
            }
        }
        undemanded.extend(owed);
        if node.spec.setup {
            if !undemanded.is_empty() {
                self.demand(&undemanded);
                return Ok(Next::Demanded);
            }
            programs::forget();
            if self.use_cache {
                let key = self.key(index)?;
                self.learn(index, key.clone(), usable_key)?;
                if !self.force
                    && let Some(key) = &key
                    && setup::is_current(&self.cache, node, key)
                {
                    let outcome = Outcome {
                        status: Status::Cached,
                        reason: Some(UP_TO_DATE.to_owned()),
                        ..Self::skipped(node, None)
                    };
                    self.finish(out, index, outcome)?;
                    return Ok(Next::Done);
                }
                drop(self.noted_key(index)?);
            }
            self.before_a_change()?;
            setup::forget(&self.cache, node);
        } else {
            let key = if self.use_cache {
                self.key(index)?
            } else {
                None
            };
            self.learn(index, key.clone(), usable_key)?;
            if !node.spec.outputs.is_empty() {
                self.files = Files::Changed;
            }
            let mut found = self.cached(index, node, key.as_ref(), out)?;
            if found.is_none() {
                self.before_a_change()?;
                let early = self.early_of(index);
                found = self.cached(index, node, early.as_ref(), out)?;
            }
            if let Some(outcome) = found {
                if let Some(key) = &key {
                    self.note_a_hit(index, node, key)?;
                }
                self.finish(out, index, outcome)?;
                return Ok(Next::Done);
            }
            if !undemanded.is_empty() {
                self.demand(&undemanded);
                return Ok(Next::Demanded);
            }
            if self.use_cache {
                let key = self.noted_key(index)?;
                self.learn(index, key, own_key)?;
            }
        }
        let why = self.explain(index, node);
        drop(self.whys.insert(index, why));
        if let Some(slot) = self.started.get_mut(index) {
            *slot = true;
        }
        if let Some(why) = self.unread.remove(&index) {
            self.warn(out, &format!("{} is not cached: {why}", node.id))?;
        }
        self.start(index, node);
        self.watch(index, node)?;
        self.running += 1;
        self.hashes.forget_the_list();
        self.files = Files::Changed;
        Ok(Next::Start)
    }

    fn complete_all(&mut self, out: &mut dyn std::io::Write, finished: Vec<Message>) -> Result<()> {
        self.hashes.clear();
        crate::tools::forget_sql_folders();
        finished
            .into_iter()
            .try_for_each(|message| self.complete(out, message))
    }

    fn has_failed(&self) -> bool {
        let mut outcomes = self.outcomes.iter().flatten();
        outcomes.any(|outcome| outcome.status == Status::Failed)
    }

    fn could_not_run(&self, error: &anyhow::Error) -> Finished {
        Finished {
            success: false,
            code: None,
            log: self.secrets.mask(&format!("{error:#}")).into_owned(),
            diagnostics: Vec::new(),
            failed: Vec::new(),
            waits: false,
            skipped: false,
            duration: Duration::ZERO,
            background: exec::Background::Quiet,
            passing: Vec::new(),
            reads: Vec::new(),
            since: SystemTime::now(),
        }
    }

    fn complete(&mut self, out: &mut dyn std::io::Write, message: Message) -> Result<()> {
        self.running -= 1;
        let Some(node) = self.graph.nodes.get(message.index) else {
            return Ok(());
        };
        if self.setups.are_in_front_of(message.index) {
            programs::forget();
        }
        if let Err(error) = &message.result
            && let Some(why) = refusal(error)
        {
            self.stopped = true;
            _ = self
                .refused
                .get_or_insert_with(|| format!("cannot run {}: {why}", node.id));
        }
        let finished = message
            .result
            .unwrap_or_else(|error| self.could_not_run(&error));
        let before = self.keys.get(message.index).cloned().flatten();
        let is_done = finished.success && finished.background == exec::Background::Quiet;
        let after = if is_done && before.is_some() {
            self.own_key(message.index).ok().flatten()
        } else {
            None
        };
        let may_have_brought = node.spec.setup || after != before;
        self.end(message.index, is_done && may_have_brought);
        let beyond = if after.is_some() {
            self.beyond(node, &finished)
        } else {
            Ok(beyond::Digests::new())
        };
        let doubt = self
            .doubt(message.index, &finished.passing)
            .or_else(|| beyond.as_ref().err().cloned());
        let after = after.filter(|_| doubt.is_none());
        let (before, after) = self
            .known_by_itself(message.index, after.as_ref())?
            .map_or((before, after), |key| (Some(key.clone()), Some(key)));
        let mut end = match finished.success {
            false => End::Failed,
            true if is_done && after != before => End::FilesChanged,
            true => End::NotKept,
        };
        if finished.success && after != before {
            self.remember(message.index, None);
            if is_done {
                self.warn(
                    out,
                    &format!(
                        "{} is not cached: files it reads changed during the run{}",
                        node.id,
                        doubt.map_or_default(|path| format!(" ({path})"))
                    ),
                )?;
            }
        }
        if finished.success
            && !finished.waits
            && finished.failed.is_empty()
            && after == before
            && let Some(key) = after
        {
            let mut record = Record {
                key,
                id: node.id.clone(),
                duration_ms: finished.duration.as_millis(),
                log: finished.log.clone(),
                diagnostics: finished.diagnostics.clone(),
                outputs: Vec::new(),
                links: BTreeMap::new(),
                empty_folders: Vec::new(),
                skipped: finished.skipped,
                folder: None,
                beyond: beyond.unwrap_or_default(),
            };
            let stored = self.store(message.index, node, &mut record);
            self.note_outputs(message.index, node, &record);
            match stored {
                Ok(()) => end = End::Kept,
                Err(error) => {
                    self.warn(out, &format!("cannot cache {}: {error:#}", node.id))?;
                }
            }
        }
        if !finished.success {
            for key in self.keys_to_drop(message.index) {
                self.cache.forget(&key);
            }
            self.stopped |= self.graph.fail_fast;
        }
        self.keep_last_run(message.index, node, before.as_deref(), end);
        let outcome = Outcome {
            id: node.id.clone(),
            command: node.spec.command_label(),
            status: if finished.success {
                Status::Passed
            } else {
                Status::Failed
            },
            code: finished.code,
            log: finished.log,
            diagnostics: finished.diagnostics,
            failed: finished.failed,
            duration: finished.duration,
            reason: None,
            why: self.whys.remove(&message.index).unwrap_or_default(),
            skipped_files: finished.skipped,
        };
        self.finish(out, message.index, outcome)
    }
}

fn write_reports(
    reports: &[(report::Kind, PathBuf)],
    graph: &Graph,
    outcomes: &[Outcome],
    elapsed: Duration,
) -> Result<()> {
    for (kind, path) in reports {
        let path = if path.is_absolute() {
            path.clone()
        } else {
            std::env::current_dir()?.join(path)
        };
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = report::render(*kind, graph, outcomes, elapsed)?;
        crate::write::replace(&path, text)
            .with_context(|| format!("cannot write {}", path.display()))?;
    }
    Ok(())
}

fn github_report(
    out: &mut dyn std::io::Write,
    title: &str,
    graph: &Graph,
    outcomes: &[Outcome],
    elapsed: Duration,
) -> Result<()> {
    let mut diagnostics: Vec<_> = outcomes
        .iter()
        .flat_map(|o| o.diagnostics.clone())
        .collect();
    diagnostics.sort();
    let summary = report::markdown(graph, outcomes, elapsed);
    crate::github::annotate(
        out,
        title,
        &diagnostics,
        &std::env::current_dir()?,
        &summary,
        outcomes.iter().any(|o| o.status == Status::Failed),
    )?;
    for outcome in outcomes.iter().filter(|o| o.status == Status::Failed) {
        crate::output::annotation(
            out,
            "error",
            &format!("rasp task {} failed", outcome.id),
            &report::tail(&outcome.log, 20),
        )?;
    }
    crate::output::append_step_summary(&summary)
}

fn refusal(error: &anyhow::Error) -> Option<String> {
    let mut causes = error.chain().filter_map(|cause| cause.downcast_ref());
    causes
        .any(rasp_write::is_refused)
        .then(|| format!("{error:#}"))
}

fn worker<'a>(
    (index, notes_reads): (usize, bool),
    node: &'a Node,
    ctx: &'a exec::Context<'a>,
    sender: mpsc::Sender<Message>,
) -> impl FnOnce() + Send + 'a {
    move || {
        drop(sender.send(Message {
            index,
            result: exec::run(node, ctx, notes_reads),
        }));
    }
}

pub(crate) fn run(args: &RunArgs) -> Result<ExitCode> {
    let options = &args.selection.options;
    let loaded = load(options.config.as_deref())?;
    let graph = build(
        &loaded,
        &args.selection.target,
        &[],
        options,
        args.options.stops_early(),
    )?;
    let detail = if args.quiet {
        Detail::Nothing
    } else {
        Detail::Everything
    };
    let title = format!("rasp run {}", graph.name);
    let finished = execute(&title, &graph, &loaded, &args.options, detail)?;
    let style = Style::stdout();
    let mark = if finished.failed() > 0 {
        style.red("✗")
    } else {
        style.passed(finished.has_skipped_files())
    };
    writeln!(stdout(), "{mark} {}", finished.summary(&graph))?;
    finished.report(&title, &graph, &args.options)?;
    Ok(finished.exit_code())
}

#[derive(Debug)]
pub(crate) struct Done {
    pub(crate) outcomes: Vec<Outcome>,
    pub(crate) elapsed: Duration,
}

impl Done {
    fn count(&self, status: Status) -> usize {
        self.outcomes.iter().filter(|o| o.status == status).count()
    }

    pub(crate) fn failed(&self) -> usize {
        self.count(Status::Failed)
    }

    pub(crate) fn passed(&self) -> bool {
        self.failed() == 0 && self.count(Status::Skipped) == 0
    }

    pub(crate) fn has_skipped_files(&self) -> bool {
        self.outcomes
            .iter()
            .any(|outcome| outcome.skipped_files || !outcome.failed.is_empty())
    }

    pub(crate) fn exit_code(&self) -> ExitCode {
        ExitCode::from(u8::from(!self.passed()))
    }

    pub(crate) fn summary(&self, graph: &Graph) -> String {
        format!(
            "{} {}: {} passed ({} cached), {} failed, {} skipped in {}",
            graph.kind.label(),
            visible(&graph.name),
            self.count(Status::Passed) + self.count(Status::Cached),
            self.count(Status::Cached),
            self.failed(),
            self.count(Status::Skipped),
            duration(self.elapsed)
        )
    }

    pub(crate) fn report(&self, title: &str, graph: &Graph, options: &RunOptions) -> Result<()> {
        if crate::variables::is_on("GITHUB_ACTIONS") {
            github_report(&mut stdout(), title, graph, &self.outcomes, self.elapsed)?;
        }
        let reports = parse_reports(&options.reports)?;
        write_reports(&reports, graph, &self.outcomes, self.elapsed)
    }
}

const DEEPEST: usize = 5;

fn running(graph: &Graph, loaded: &Loaded) -> Result<String> {
    let mut hasher = Sha256::new();
    hasher.update(loaded.root.to_string_lossy().as_bytes());
    for part in std::iter::once(&graph.name).chain(graph.nodes.iter().map(|node| &node.id)) {
        hasher.update([0]);
        hasher.update(part.as_bytes());
    }
    let own = crate::output::hex(&hasher.finalize());
    let outer = std::env::var(exec::RUNNING).unwrap_or_default();
    if outer.lines().filter(|line| *line == own).count() >= DEEPEST {
        bail!(
            "{} {} is running already and one of its tasks starts it again; take that command out of the task",
            graph.kind.label(),
            graph.name
        );
    }
    let deploying = loaded.deploying.iter().map(|id| format!("{id}\n"));
    Ok(format!("{outer}{}{own}\n", deploying.collect::<String>()))
}

fn say_title(
    out: &mut dyn std::io::Write,
    title: &str,
    graph: &Graph,
    style: Style,
    says_all_new: bool,
) -> Result<()> {
    writeln!(
        out,
        "{} {}: {}, up to {} at once",
        style.bold(&visible(title)),
        style.dim(graph.kind.label()),
        plural(graph.nodes.len(), "task"),
        graph.parallel
    )?;
    if says_all_new {
        writeln!(out, "{}", style.dim(ALL_NEW))?;
    }
    Ok(())
}

fn are_all_new(graph: &Graph, store: &Store) -> bool {
    let nodes = || graph.nodes.iter();
    nodes().filter(|node| inputs_for(node).is_some()).count() > 1
        && !store.has_results()
        && !nodes().any(|node| store.has(node))
}

pub(crate) fn execute(
    title: &str,
    graph: &Graph,
    loaded: &Loaded,
    options: &RunOptions,
    detail: Detail,
) -> Result<Done> {
    drop(parse_reports(&options.reports)?);
    #[cfg(unix)]
    crate::child::expect_tasks();
    let running = running(graph, loaded)?;
    let gathered = if loaded.secrets.get().is_some() {
        Secrets::default()
    } else {
        Secrets::gather(&graph.nodes, loaded)?
    };
    let secrets = loaded.secrets.get().unwrap_or(&gathered);
    let cache = Cache::new(&loaded.root);
    if !secrets.is_empty() && !options.no_cache {
        drop(cache.make_salt());
    }
    let servers = Servers::default();
    let started = Instant::now();
    let style = Style::stdout();
    let ctx = exec::Context {
        root: &loaded.root,
        config: loaded.named.as_deref(),
        affected: graph
            .affected
            .as_ref()
            .map(|scope| format!("{}={}", scope.flag, scope.base)),
        running,
        is_strict: loaded.is_strict,
        forget_git: options.outside_git_hook && crate::hooks::git::finds_the_same(&loaded.root),
        secrets,
        servers: &servers,
        says: None,
    };
    let are_all_new = !options.no_cache && !options.force && are_all_new(graph, &loaded.store);
    let mut scheduler = Scheduler {
        graph,
        loaded,
        secrets,
        cache,
        base: affected_base(graph, loaded)?,
        use_cache: !options.no_cache,
        force: options.force,
        printer: Printer {
            style,
            detail,
            grouped: crate::variables::is_on("GITHUB_ACTIONS"),
            says_it_is_new: !are_all_new,
        },
        keys: vec![None; graph.nodes.len()],
        early: vec![None; graph.nodes.len()],
        put_off: Some(BTreeSet::new()),
        readings: BTreeMap::new(),
        setups: Setups::new(graph),
        hashes: Hashes::default(),
        patterns: HashMap::new(),
        unread: BTreeMap::new(),
        outcomes: vec![None; graph.nodes.len()],
        started: vec![false; graph.nodes.len()],
        demanded: vec![false; graph.nodes.len()],
        stopped: false,
        refused: None,
        running: 0,
        files: Files::Changed,
        witness: Witness::default(),
        scenes: BTreeMap::new(),
        made: BTreeMap::new(),
        notes: BTreeMap::new(),
        whys: BTreeMap::new(),
        told: why::Told::default(),
    };
    let mut out = stdout();
    let says_all_new = are_all_new && detail != Detail::Nothing;
    say_title(&mut out, title, graph, style, says_all_new)?;
    scheduler.prepare();
    let mut work = crate::ci::work::Guard::new(&loaded.root);
    std::thread::scope(|scope| -> Result<()> {
        let (sender, receiver) = mpsc::channel::<Message>();
        loop {
            let mut progressed = true;
            while progressed {
                progressed = false;
                for index in 0..graph.nodes.len() {
                    let next = scheduler.next(index, &mut out)?;
                    progressed |= !matches!(next, Next::Wait);
                    if !matches!(next, Next::Start) {
                        continue;
                    }
                    let node = graph.nodes.get(index).context("missing task")?;
                    work.before(node.spec.source.as_deref(), &mut out)?;
                    let work = || worker(scheduler.task(index, node), node, &ctx, sender.clone());
                    let thread = std::thread::Builder::new();
                    if thread.spawn_scoped(scope, work()).is_err() {
                        work()();
                    }
                }
            }
            if scheduler.running == 0 {
                return scheduler.settle(&mut out);
            }
            let first = receiver
                .recv()
                .context("a task worker stopped unexpectedly")?;
            let finished = std::iter::once(first).chain(receiver.try_iter());
            scheduler.complete_all(&mut out, finished.collect())?;
        }
    })?;
    if scheduler.use_cache {
        loaded.around.keep_what_was_learned(&scheduler.cache);
        let knows = |task: &str| graph::task_spec(&loaded.config, task).is_some();
        loaded.store.tidy(&loaded.root, knows);
    }
    for said in servers.end(scheduler.has_failed()) {
        writeln!(out, "{}", secrets.mask(&said))?;
    }
    work.compare(&mut out)?;
    if let Some(why) = scheduler.refused {
        bail!(why);
    }
    Ok(Done {
        outcomes: scheduler.outcomes.into_iter().flatten().collect(),
        elapsed: started.elapsed(),
    })
}

pub(crate) fn cache_dir(root: &Path) -> PathBuf {
    Cache::new(root).dir
}

pub(crate) fn prepared_cache(root: &Path) -> Result<PathBuf> {
    let cache = Cache::new(root);
    cache.prepare()?;
    Ok(cache.dir)
}

pub(crate) fn is_inside_a_run() -> bool {
    std::env::var_os(exec::RUNNING).is_some_and(|value| !value.is_empty())
}

pub(crate) fn clean(root: &Path) -> Result<(PathBuf, bool)> {
    let cache = Cache::new(root);
    let removed = cache.clean()?;
    Ok((cache.dir, removed))
}

pub(crate) fn catalog(config: &crate::config::Config) -> Vec<serde_json::Value> {
    let (pipelines, tasks) = graph::known_targets(config);
    let pipelines = pipelines.into_iter().filter_map(|name| {
        let spec = graph::pipeline_spec(config, &name)?;
        Some(json!({
            "name": name,
            "kind": "pipeline",
            "description": spec.description.unwrap_or_else(|| spec.tasks.join(", ")),
        }))
    });
    let tasks = tasks.into_iter().filter_map(|name| {
        let spec = graph::task_spec(config, &name)?;
        let label = spec.command_label();
        Some(json!({
            "name": name,
            "kind": "task",
            "description": spec.description.unwrap_or(label),
        }))
    });
    pipelines.chain(tasks).collect()
}

pub(crate) fn list() -> Result<ExitCode> {
    let cwd = crate::canonical::working_folder()?;
    let loaded = crate::config::load(&cwd, None)?;
    let (pipelines, tasks) = graph::known_targets(&loaded.config);
    let style = Style::stdout();
    let mut out = std::io::stdout().lock();
    writeln!(out, "{}", style.bold("pipelines"))?;
    for name in &pipelines {
        let spec = graph::pipeline_spec(&loaded.config, name);
        let detail = spec.map_or_default(|p| p.tasks.join(", "));
        writeln!(
            out,
            "  {:16} {}",
            visible(name),
            style.dim(&visible(&detail))
        )?;
    }
    writeln!(out, "{}", style.bold("tasks"))?;
    let described: BTreeMap<String, String> = tasks
        .iter()
        .filter_map(|name| {
            graph::task_spec(&loaded.config, name).map(|t| {
                (
                    name.clone(),
                    t.description.clone().unwrap_or_else(|| t.command_label()),
                )
            })
        })
        .collect();
    for (name, detail) in described {
        writeln!(
            out,
            "  {:16} {}",
            visible(&name),
            style.dim(&visible(&detail))
        )?;
    }
    if pipelines.is_empty() && tasks.is_empty() {
        bail!("nothing to list");
    }
    crate::footer::say(format!(
        "Listed {} and {}",
        plural(tasks.len(), "task"),
        plural(pipelines.len(), "pipeline")
    ));
    Ok(ExitCode::SUCCESS)
}

mod actions;
mod commands;
mod expr;
mod folders;
mod github;
mod gitlab;
mod intent;
mod known;
mod lost;
mod merge;
mod places;
mod rewrites;
mod risk;
mod runners;
mod script;
mod shell;
mod targets;
mod verdict;
mod yaml;

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::Path;
use std::process::ExitCode;

use anyhow::{Result, bail};
use clap::{Args, ValueEnum};

use self::commands::Install;
use self::risk::Root;
use self::script::Step;
use crate::pipeline::config::{DEFAULT_PIPELINE, Step as BuiltIn, Task};
use crate::style::{plural, visible_lines};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, ValueEnum)]
pub(crate) enum Origin {
    Github,
    Gitlab,
    Make,
    Just,
    Task,
    Npm,
}

impl Origin {
    const HOSTED: &[Self] = &[Self::Github, Self::Gitlab];
    const RUNNERS: &[Self] = &[Self::Make, Self::Just, Self::Task, Self::Npm];

    fn find(self, root: &Root) -> Result<Found> {
        match self {
            Self::Github => github::find(root),
            Self::Gitlab => gitlab::find(root),
            Self::Make => targets::make(root),
            Self::Just => targets::just(root),
            Self::Task => targets::taskfile(root),
            Self::Npm => targets::npm(root),
        }
    }

    fn made(self, source: &str) -> bool {
        let file = source.split('#').next().unwrap_or_default();
        let is = |suffix: &str| file.to_ascii_lowercase().ends_with(suffix);
        match self {
            Self::Github => file.starts_with(".github/"),
            Self::Gitlab => file == ".gitlab-ci.yml",
            Self::Make => is("makefile"),
            Self::Just => is("justfile"),
            Self::Task => file.to_ascii_lowercase().starts_with("taskfile."),
            Self::Npm => file == "package.json",
        }
    }
}

#[derive(Debug, Args)]
pub(crate) struct ImportArgs {
    #[arg(
        long,
        help = "Print the change to rasp.toml as a diff and write nothing"
    )]
    dry_run: bool,
    #[arg(
        long,
        value_enum,
        value_delimiter = ',',
        value_name = "ORIGIN",
        help = "Read only these: github, gitlab, make, just, task or npm; without it, the hosted CI files, or the first task runner file that checks something when they have no job rasp can import"
    )]
    from: Vec<Origin>,
}

#[derive(Debug, Default)]
struct Job {
    source: String,
    defined: String,
    name: String,
    description: Option<String>,
    installs: Vec<Install>,
    steps: Vec<Step>,
    env: BTreeMap<String, String>,
    pass_env: Vec<String>,
    needs: Vec<String>,
    takes: Vec<String>,
    downloads: bool,
    gives_without: Option<String>,
    outputs: Vec<String>,
    uncached: bool,
    toolchain: Option<String>,
    outside: Option<String>,
}

impl Job {
    fn does_as(&self, other: &Self) -> bool {
        let needs_differ = self.downloads && self.needs != other.needs;
        !needs_differ
            && self.defined == other.defined
            && self.steps == other.steps
            && self.env == other.env
            && self.installs == other.installs
            && self.outputs == other.outputs
            && self.pass_env == other.pass_env
            && self.outside == other.outside
            && self.downloads == other.downloads
    }
}

#[derive(Debug, PartialEq, Eq)]
struct LeftOut {
    job: String,
    what: String,
    why: String,
}

#[derive(Debug, Default)]
struct Found {
    files: Vec<String>,
    jobs: Vec<Job>,
    left_out: Vec<LeftOut>,
    tools: BTreeMap<String, BTreeSet<String>>,
    notes: Vec<String>,
    read: Vec<Origin>,
    calls: Vec<(String, Vec<String>)>,
    computed: BTreeMap<String, BTreeSet<String>>,
    versions: BTreeMap<(String, String), BTreeSet<String>>,
    defined: BTreeMap<String, BTreeSet<String>>,
    waits: BTreeMap<String, Vec<String>>,
    downloads: BTreeSet<(String, String)>,
    gives: BTreeSet<String>,
    called: BTreeSet<String>,
}

impl Found {
    fn leave_out(&mut self, job: &str, what: impl Into<String>, why: impl Into<String>) {
        let item = LeftOut {
            job: job.to_owned(),
            what: what.into(),
            why: why.into(),
        };
        if !self.left_out.contains(&item) {
            self.left_out.push(item);
        }
    }

    fn has_left_out(&self, job: &str) -> bool {
        self.left_out.iter().any(|item| item.job == job)
    }

    fn note(&mut self, note: impl Into<String>) {
        let note = note.into();
        if !self.notes.contains(&note) {
            self.notes.push(note);
        }
    }

    fn tool(&mut self, tool: String, version: Option<String>) {
        let versions = self.tools.entry(tool).or_default();
        versions.extend(version.filter(|version| !version.is_empty()));
    }

    fn join(&mut self, other: Self) {
        self.files.extend(other.files);
        self.jobs.extend(other.jobs);
        self.left_out.extend(other.left_out);
        self.notes.extend(other.notes);
        self.waits.extend(other.waits);
        self.gives.extend(other.gives);
        for (tool, versions) in other.tools {
            self.tools.entry(tool).or_default().extend(versions);
        }
    }
}

fn slug(text: &str) -> String {
    let mut slug = String::new();
    for c in text.chars() {
        if c.is_alphanumeric() || matches!(c, '_' | '.') {
            slug.push(c);
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    slug.trim_matches(['-', '.']).to_owned()
}

const MOST_LEGS: usize = 8;

const GENERATED: &[&str] = &[
    "build",
    "coverage",
    "dist",
    "htmlcov",
    "node_modules",
    "out",
    "output",
    "public",
    "_site",
    "site",
    "target",
    "test-results",
    "playwright-report",
    ".next",
    ".nuxt",
    ".output",
    ".svelte-kit",
];

fn outputs<'a>(root: &Root, paths: impl Iterator<Item = &'a str>) -> (Vec<String>, bool) {
    let mut found: Vec<String> = Vec::new();
    let mut loses = false;
    for line in paths.map(str::trim) {
        let relative = line.trim_start_matches("./").trim_end_matches('/');
        if line.is_empty() || line.starts_with('!') {
            continue;
        }
        let base = relative
            .split('*')
            .next()
            .unwrap_or_default()
            .trim_end_matches('/');
        let is_ours = !base.is_empty()
            && !base.starts_with(['/', '~', '$'])
            && !base.contains("..")
            && !line.contains("${{")
            && base.split('/').any(|part| GENERATED.contains(&part))
            && root.ignores(base);
        if is_ours {
            if !found.iter().any(|known| known == relative) {
                found.push(relative.to_owned());
            }
        } else {
            loses = true;
        }
    }
    (found, loses)
}

#[derive(Debug, Default)]
struct Imported {
    tasks: Vec<(String, Task)>,
    pipeline: Vec<String>,
    one_at_a_time: bool,
}

struct Names<'a> {
    taken: &'a BTreeSet<String>,
    used: BTreeSet<String>,
}

impl Names<'_> {
    fn pick(&mut self, wanted: &str, source: &str) -> String {
        let wanted = match wanted {
            "" => "job",
            DEFAULT_PIPELINE => "ci-job",
            other => other,
        };
        let file = source.split('#').next().unwrap_or_default();
        let stem = file.rsplit('/').next().unwrap_or_default();
        let stem = slug(
            stem.trim_start_matches('.')
                .split('.')
                .next()
                .unwrap_or_default(),
        );
        let numbered = (2..).map(|n| format!("{wanted}-{n}"));
        let name = [
            wanted.to_owned(),
            format!("ci-{wanted}"),
            format!("{stem}-{wanted}"),
        ]
        .into_iter()
        .chain(numbered)
        .find(|name| {
            BuiltIn::from_name(name).is_none()
                && !self.taken.contains(name)
                && !self.used.contains(name)
        })
        .unwrap_or_else(|| wanted.to_owned());
        _ = self.used.insert(name.clone());
        name
    }
}

#[derive(Debug)]
struct Setup {
    install: Install,
    name: String,
    task: Task,
}

fn in_dir(install: &Install) -> String {
    install.dir.as_ref().map_or_else(
        || install.command.clone(),
        |dir| {
            format!(
                "cd {} && {}",
                crate::hooks::run::quote(dir),
                install.command
            )
        },
    )
}

fn runs_own_scripts(root: &Path, prefix: &str) -> bool {
    let package = rasp_write::own_text(&root.join(format!("{prefix}package.json")))
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok());
    let scripts = package.as_ref().and_then(|package| package.get("scripts"));
    scripts.is_some_and(|scripts| {
        ["preinstall", "install", "postinstall", "prepare"]
            .iter()
            .any(|name| scripts.get(name).is_some())
    })
}

fn made_by(root: &Path, install: &Install) -> (Option<Vec<String>>, Vec<String>) {
    let prefix = install
        .dir
        .as_ref()
        .map_or_else(String::new, |dir| format!("{}/", dir.trim_end_matches('/')));
    let has = |file: &str| root.join(format!("{prefix}{file}")).exists();
    let program = install
        .command
        .split_whitespace()
        .next()
        .unwrap_or_default();
    let (lock, made) = match program {
        "npm" => ("package-lock.json", "node_modules/.package-lock.json"),
        "pnpm" => ("pnpm-lock.yaml", "node_modules/.modules.yaml"),
        "yarn" if has(".yarnrc.yml") => ("yarn.lock", "node_modules/.yarn-state.yml"),
        "yarn" => ("yarn.lock", "node_modules/.yarn-integrity"),
        "composer" => ("composer.lock", "vendor/composer/installed.json"),
        _ => return (None, Vec::new()),
    };
    let updates = commands::is_an_update(&install.command);
    if !has(lock) && !updates {
        return (None, Vec::new());
    }
    let made = vec![format!("{prefix}{made}")];
    if updates {
        return (Some(vec![format!("{prefix}composer.json")]), made);
    }
    if program != "composer" && runs_own_scripts(root, &prefix) {
        return (None, Vec::new());
    }
    let manifests: &[&str] = if program == "composer" {
        &["composer.json"]
    } else {
        &["**/package.json", "!**/node_modules/**"]
    };
    let mut inputs: Vec<String> = manifests
        .iter()
        .chain(&[lock])
        .map(|name| {
            name.strip_prefix('!').map_or_else(
                || format!("{prefix}{name}"),
                |rest| format!("!{prefix}{rest}"),
            )
        })
        .collect();
    inputs.extend(
        [".npmrc", ".yarnrc.yml", ".yarnrc", "pnpm-workspace.yaml"]
            .into_iter()
            .filter(|file| program != "composer" && has(file))
            .map(|file| format!("{prefix}{file}")),
    );
    (Some(inputs), made)
}

fn setup_name(install: &Install) -> String {
    let words: Vec<&str> = install.command.split_whitespace().collect();
    let verb = words
        .iter()
        .filter(|word| !matches!(**word, "python" | "python3" | "-m"))
        .take(2)
        .copied()
        .collect::<Vec<_>>()
        .join("-");
    let list = words
        .iter()
        .skip_while(|word| **word != "-r")
        .nth(1)
        .and_then(|file| Path::new(file).file_stem()?.to_str())
        .filter(|stem| *stem != "requirements")
        .map_or_default(|stem| format!("-{stem}"));
    let place = install
        .dir
        .as_deref()
        .map_or_default(|dir| format!("-{dir}"));
    slug(&format!("{verb}{place}{list}"))
}

fn uses_pip(install: &Install) -> bool {
    install
        .command
        .split_whitespace()
        .any(|word| matches!(word, "pip" | "pip3"))
}

fn runs_pip(step: &Step) -> bool {
    shell::commands(&step.run)
        .iter()
        .filter_map(|command| command.words.first())
        .any(|word| matches!(shell::program(word), "pip" | "pip3"))
}

fn setup_env(install: &Install) -> BTreeMap<String, String> {
    let mut env = install.env.clone();
    _ = env
        .entry("CI".to_owned())
        .or_insert_with(|| "true".to_owned());
    if uses_pip(install) {
        drop(env.insert("PIP_REQUIRE_VIRTUALENV".to_owned(), "true".to_owned()));
    }
    env
}

fn is_additive(install: &Install) -> bool {
    matches!(install.family, "python" | "go" | "cargo")
}

fn packages(install: &Install) -> BTreeMap<String, &str> {
    install
        .command
        .split_whitespace()
        .skip_while(|word| *word != "install")
        .skip(1)
        .filter(|word| !word.starts_with('-'))
        .filter_map(|word| {
            let name = word
                .split(['=', '<', '>', '~', '!', '[', ';', '@'])
                .next()?;
            Some((name.to_ascii_lowercase(), word))
        })
        .collect()
}

fn contradict(one: &Install, other: &Install) -> bool {
    if one.family != other.family || one.dir != other.dir {
        return false;
    }
    match one.family {
        "ruby" => one.env != other.env,
        "python" if one != other => {
            let sets_everything = |install: &Install| {
                let manager = install.command.split_whitespace().next();
                manager.is_some_and(|name| matches!(name, "uv" | "poetry" | "pdm" | "pipenv"))
            };
            let theirs = packages(other);
            sets_everything(one) && sets_everything(other)
                || packages(one)
                    .iter()
                    .any(|(name, word)| theirs.get(name).is_some_and(|given| given != word))
        }
        _ => false,
    }
}

fn keep_apart(found: &mut Found) {
    let all: Vec<Install> = found
        .jobs
        .iter()
        .flat_map(|job| job.installs.iter().cloned())
        .collect();
    let is_shared = |install: &Install| !all.iter().any(|other| contradict(install, other));
    let mut apart = Vec::new();
    for job in &mut found.jobs {
        if job.installs.iter().all(is_shared) {
            continue;
        }
        let (own, shared): (Vec<Install>, Vec<Install>) = std::mem::take(&mut job.installs)
            .into_iter()
            .partition(|install| matches!(install.family, "python" | "ruby"));
        job.installs = shared;
        let steps = own.into_iter().map(|install| Step {
            dir: install.dir,
            env: install.env,
            ..Step::plain(install.command)
        });
        drop(job.steps.splice(0..0, steps));
        apart.push(job.name.clone());
    }
    if !apart.is_empty() {
        found.note(format!(
            "{} install different versions into one environment, so each installs its own when it runs",
            apart.join(", ")
        ));
    }
}

fn whole(command: &str) -> String {
    let mut words = command.split_whitespace();
    let mut kept = Vec::new();
    while let Some(word) = words.next() {
        match word {
            "--only" | "--omit" | "--without" => _ = words.next(),
            "--prod" | "--production" | "--no-dev" | "-P" => {}
            _ if ["--only=", "--omit=", "--without="]
                .iter()
                .any(|flag| word.starts_with(flag)) => {}
            _ => kept.push(word),
        }
    }
    kept.join(" ")
}

fn one_install_per_folder(found: &mut Found) {
    let all: Vec<Install> = found
        .jobs
        .iter()
        .flat_map(|job| job.installs.iter().cloned())
        .filter(|install| !is_additive(install))
        .collect();
    let mut notes = BTreeSet::new();
    for install in found.jobs.iter_mut().flat_map(|job| &mut job.installs) {
        let others = || {
            all.iter()
                .filter(|other| other.family == install.family && other.dir == install.dir)
        };
        let is_alone = others().all(|other| other.command == install.command);
        let simplest = others()
            .map(|other| Install {
                command: if is_alone {
                    other.command.clone()
                } else {
                    whole(&other.command)
                },
                ..other.clone()
            })
            .min_by_key(|other| {
                (
                    other.command.split_whitespace().count(),
                    other.command.clone(),
                )
            });
        if let Some(simplest) = simplest
            && simplest != *install
        {
            if simplest.command == install.command {
                *install = simplest;
                continue;
            }
            _ = notes.insert(format!(
                "`{}` and `{}` install into the same folder; every task uses `{}`",
                install.command, simplest.command, simplest.command
            ));
            *install = simplest;
        }
    }
    for note in notes {
        found.note(note);
    }
}

fn setups(root: &Path, jobs: &[Job], names: &mut Names<'_>) -> Vec<Setup> {
    let mut setups: Vec<Setup> = Vec::new();
    for job in jobs {
        for install in &job.installs {
            if setups.iter().any(|setup| setup.install == *install) {
                continue;
            }
            let (inputs, creates) = made_by(root, install);
            let name = names.pick(&setup_name(install), &job.source);
            let deps = setups
                .iter()
                .rev()
                .find(|other| other.shares_a_folder(install))
                .map(|other| other.name.clone())
                .into_iter()
                .collect();
            setups.push(Setup {
                install: install.clone(),
                task: Task {
                    source: job.source.split('#').next().map(str::to_owned),
                    run: Some(in_dir(install)),
                    setup: true,
                    env: setup_env(install),
                    deps,
                    inputs,
                    creates,
                    ..Task::default()
                },
                name,
            });
        }
    }
    setups
}

impl Setup {
    fn shares_a_folder(&self, install: &Install) -> bool {
        self.install.family == install.family
            && (install.family != "npm" || self.install.dir == install.dir)
    }
}

fn keep_own(found: &mut Found, own: &BTreeSet<String>) -> BTreeMap<String, String> {
    let mut kept = BTreeMap::new();
    let jobs = std::mem::take(&mut found.jobs);
    for job in jobs {
        if own.contains(&job.name) {
            found.left_out.push(LeftOut {
                job: job.name.clone(),
                what: String::new(),
                why: "rasp.toml has its own task of this name in the ci pipeline".to_owned(),
            });
            drop(kept.insert(job.source, job.name));
        } else {
            found.jobs.push(job);
        }
    }
    kept
}

fn note_needs_outside(found: &mut Found) {
    let mut outside: BTreeMap<&str, (BTreeSet<&str>, BTreeSet<&str>)> = BTreeMap::new();
    for need in found.jobs.iter().filter(|job| job.outside.is_some()) {
        let waiting = found
            .jobs
            .iter()
            .filter(|job| job.outside.is_none() && job.needs.contains(&need.source))
            .map(|job| job.name.as_str());
        for name in waiting {
            let (needs, names) = outside.entry(&need.source).or_default();
            _ = needs.insert(&need.name);
            _ = names.insert(name);
        }
    }
    let notes: Vec<String> = outside
        .into_values()
        .map(|(needs, names)| {
            let needs = Vec::from_iter(needs);
            let first = needs.first().copied().unwrap_or_default();
            format!(
                "without {}, which is not in the ci pipeline: {}; when they need what it makes, run `rasp ci --job {first}` first",
                needs.join(", "),
                Vec::from_iter(names).join(", ")
            )
        })
        .collect();
    for note in notes {
        found.note(note);
    }
}

fn own_needs(job: &Job, waits: &BTreeMap<String, Vec<String>>) -> Vec<String> {
    let named = waits.get(&job.source).into_iter().flatten();
    job.needs.iter().chain(named).cloned().collect()
}

fn all_needs(job: &Job, waits: &BTreeMap<String, Vec<String>>) -> BTreeSet<String> {
    let mut all = BTreeSet::new();
    let mut queue = own_needs(job, waits);
    while let Some(need) = queue.pop() {
        if need != job.source && !all.contains(&need) {
            queue.extend(waits.get(&need).into_iter().flatten().cloned());
            _ = all.insert(need);
        }
    }
    all
}

fn without_what_it_needs(
    job: &Job,
    needs: &BTreeSet<String>,
    runs: &BTreeSet<String>,
    found: (&BTreeSet<String>, &BTreeMap<String, Vec<String>>),
    without: &BTreeMap<String, String>,
) -> Option<String> {
    let (gives, waits) = found;
    let lacks = |need: &&String| !runs.contains(*need);
    let named = |need: &String| {
        need.split_once('#')
            .map_or(need.as_str(), |(_, name)| name)
            .to_owned()
    };
    let is_known = needs.iter().any(|need| gives.contains(need));
    let gave = needs
        .iter()
        .filter(|need| job.downloads && (!is_known || gives.contains(*need)))
        .chain(job.takes.iter().filter(|need| gives.contains(*need)));
    let mut gave: Vec<&String> = gave.collect();
    if let Some((need, label)) = gave.iter().find_map(|need| without.get_key_value(*need)) {
        return Some(format!(
            "uses what {} makes, where `{label}` is left out",
            named(need)
        ));
    }
    gave.retain(lacks);
    if let Some(need) = gave.first() {
        return Some(format!(
            "uses what {} makes, which is not in the ci pipeline",
            named(need)
        ));
    }
    let direct = own_needs(job, waits);
    let need = direct.iter().find(lacks)?;
    let only_reports = job
        .steps
        .iter()
        .all(|step| commands::only_reports(&step.run));
    only_reports.then(|| {
        format!(
            "only reports on other jobs, and {} is not in the ci pipeline",
            named(need)
        )
    })
}

fn leave_out_what_lacks_its_needs(found: &mut Found, own: &BTreeMap<String, String>) {
    let mut runs: BTreeSet<String> = found.jobs.iter().map(|job| job.source.clone()).collect();
    for job in found.jobs.iter().filter(|job| job.outside.is_some()) {
        _ = runs.remove(&job.source);
    }
    runs.extend(own.keys().cloned());
    let needs: Vec<BTreeSet<String>> = found
        .jobs
        .iter()
        .map(|job| all_needs(job, &found.waits))
        .collect();
    let without: BTreeMap<String, String> = found
        .jobs
        .iter()
        .filter_map(|job| Some((job.source.clone(), job.gives_without.clone()?)))
        .collect();
    let mut has_changed = true;
    while has_changed {
        has_changed = false;
        for (job, needs) in found.jobs.iter_mut().zip(&needs) {
            if job.outside.is_some() {
                continue;
            }
            let given = (&found.gives, &found.waits);
            if let Some(why) = without_what_it_needs(job, needs, &runs, given, &without) {
                if !own.contains_key(&job.source) {
                    _ = runs.remove(&job.source);
                }
                job.outside = Some(why);
                job.uncached = true;
                has_changed = true;
            }
        }
    }
}

fn leave_out_what_swaps_versions(found: &mut Found) {
    let in_the_pipeline = found.jobs.iter().filter(|job| job.outside.is_none());
    if in_the_pipeline.count() < 2 {
        return;
    }
    for job in found.jobs.iter_mut().filter(|job| job.outside.is_none()) {
        let mut comes_later = !job.installs.is_empty();
        let swapped = job.steps.iter().find_map(|step| {
            let found = commands::swaps_versions(&step.run, comes_later);
            comes_later = true;
            found
        });
        job.outside = swapped.map(|name| {
            format!("installs `{name}` over what the other jobs use in the same environment")
        });
    }
}

fn wait_past_what_is_left_out(found: &mut Found, own: &BTreeMap<String, String>) {
    let runs: BTreeSet<String> = found
        .jobs
        .iter()
        .filter(|job| job.outside.is_none())
        .map(|job| job.source.clone())
        .chain(own.keys().cloned())
        .collect();
    let waits = &found.waits;
    for job in &mut found.jobs {
        let mut seen = BTreeSet::new();
        let mut queue = job.needs.clone();
        while let Some(need) = queue.pop() {
            if !seen.insert(need.clone()) {
                continue;
            }
            if !runs.contains(&need) {
                queue.extend(waits.get(&need).into_iter().flatten().cloned());
            } else if !job.needs.contains(&need) && need != job.source {
                job.needs.push(need);
            }
        }
    }
}

fn note_missing_needs(found: &mut Found, own: &BTreeMap<String, String>) {
    let mut left: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let missing: Vec<(String, String)> = found
        .jobs
        .iter()
        .flat_map(|job| job.needs.iter().map(move |need| (job, need)))
        .filter(|(_, need)| {
            !own.contains_key(*need) && !found.jobs.iter().any(|other| other.source == **need)
        })
        .filter_map(|(job, need)| Some((job.name.clone(), need.split_once('#')?.1.to_owned())))
        .collect();
    for (name, need) in missing {
        left.entry(need).or_default().push(name);
    }
    for (need, mut names) in left {
        names.dedup();
        found.note(format!(
            "without {need}, which stays on hosted CI: {}",
            names.join(", ")
        ));
    }
}

fn assemble(root: &Root, found: &mut Found, target: &merge::Target) -> Imported {
    let own = keep_own(found, &target.own());
    folders::keep_builds_apart(found, root);
    leave_out_what_swaps_versions(found);
    leave_out_what_lacks_its_needs(found, &own);
    wait_past_what_is_left_out(found, &own);
    keep_apart(found);
    one_install_per_folder(found);
    let taken = target.taken();
    let mut names = Names {
        taken,
        used: BTreeSet::new(),
    };
    for job in &mut found.jobs {
        job.name = names.pick(&job.name, &job.source);
    }
    let setups = setups(root, &found.jobs, &mut names);
    if setups.iter().any(|setup| uses_pip(&setup.install)) {
        found.note("pip installs into the active virtual environment and stops when there is none; activate the project's before `rasp ci`");
    }
    let in_the_pipeline = found.jobs.iter().filter(|job| job.outside.is_none());
    let is_more_than_one = in_the_pipeline.count() > 1;
    if is_more_than_one {
        found.note("on hosted CI each job has a machine of its own; here they share one folder, so `parallel = 1` runs them one at a time. Raise it when they do not write the same files or use the same port");
    }
    note_missing_needs(found, &own);
    note_needs_outside(found);
    let compares = |job: &Job| {
        job.steps
            .iter()
            .any(|step| step.run.contains("git diff") || step.run.contains("git status"))
    };
    let comparing: Vec<String> = found
        .jobs
        .iter()
        .filter(|job| compares(job))
        .map(|job| job.name.clone())
        .collect();
    if !comparing.is_empty() {
        found.note(format!(
            "{} looks for changes with git, so it fails while you have changes that are not staged",
            comparing.join(", ")
        ));
    }
    let mut imported = Imported {
        one_at_a_time: is_more_than_one,
        ..Imported::default()
    };
    for setup in &setups {
        imported
            .tasks
            .push((setup.name.clone(), setup.task.clone()));
    }
    for job in &found.jobs {
        let mut deps: Vec<String> = setups
            .iter()
            .filter(|setup| {
                job.installs
                    .iter()
                    .any(|install| setup.shares_a_folder(install))
            })
            .map(|setup| setup.name.clone())
            .collect();
        deps.extend(
            found
                .jobs
                .iter()
                .filter(|other| other.source != job.source && job.needs.contains(&other.source))
                .filter(|other| other.outside.is_none())
                .map(|other| other.name.clone()),
        );
        deps.extend(
            own.iter()
                .filter(|(source, _)| job.needs.contains(source))
                .map(|(_, name)| name.clone()),
        );
        let is_stable = !job.uncached
            && !job.steps.iter().any(|step| {
                risk::reads_more_than_files(
                    &step.run,
                    &risk::Project::at(root, step.dir.as_deref()),
                )
            });
        let mut env = job.env.clone();
        if job.steps.iter().any(runs_pip) {
            _ = env
                .entry("PIP_REQUIRE_VIRTUALENV".to_owned())
                .or_insert_with(|| "true".to_owned());
        }
        _ = env
            .entry("CI".to_owned())
            .or_insert_with(|| "true".to_owned());
        imported.tasks.push((
            job.name.clone(),
            Task {
                description: job.description.clone(),
                source: Some(job.source.clone()),
                deps,
                env,
                pass_env: job.pass_env.clone(),
                outputs: job.outputs.clone(),
                cache: is_stable.then_some(true),
                ..script::compose(&job.steps)
            },
        ));
        if job.outside.is_none() {
            imported.pipeline.push(job.name.clone());
        }
    }
    imported
}

fn search(root: &Root, origins: &[Origin]) -> Result<Found> {
    let gather = |origins: &[Origin]| -> Result<Found> {
        let mut found = Found::default();
        for origin in origins {
            found.join(origin.find(root)?);
            found.read.push(*origin);
        }
        Ok(found)
    };
    if !origins.is_empty() {
        return gather(origins);
    }
    let hosted = gather(Origin::HOSTED)?;
    if !hosted.jobs.is_empty() {
        return Ok(hosted);
    }
    let mut hosted = hosted;
    for origin in Origin::RUNNERS {
        let mut found = origin.find(root)?;
        if found.jobs.is_empty() {
            hosted.left_out.append(&mut found.left_out);
            hosted.files.append(&mut found.files);
            hosted.read.push(*origin);
        }
        if !found.jobs.is_empty() {
            drop(found.left_out.splice(0..0, hosted.left_out));
            drop(found.notes.splice(0..0, hosted.notes));
            found.read = hosted.read;
            found.read.push(*origin);
            return Ok(found);
        }
    }
    Ok(hosted)
}

pub(crate) fn run(args: &ImportArgs) -> Result<ExitCode> {
    let cwd = crate::canonical::current_folder()?;
    let root = crate::cli::git_toplevel(&cwd).unwrap_or(cwd);
    import(&root, &args.from, args.dry_run)
}

pub(crate) fn has_a_file(root: &Path) -> Result<bool> {
    let allow = merge::Target::read(root, &[])?.allow();
    Ok(!search(&Root::new(root, &allow), &[])?.files.is_empty())
}

fn checks_nothing(found: &Found) -> bool {
    let is_small = |step: &Step| {
        step.lang != script::Lang::Python
            && (commands::only_prepares(&step.run) || commands::only_reports(&step.run))
    };
    let mut in_the_pipeline = found.jobs.iter().filter(|job| job.outside.is_none());
    in_the_pipeline.all(|job| job.steps.iter().all(is_small))
}

struct Shown<W>(W);

impl<W: std::io::Write> Shown<W> {
    fn write_fmt(&mut self, text: std::fmt::Arguments<'_>) -> std::io::Result<()> {
        let text = text.to_string();
        self.0.write_all(visible_lines(&text).as_bytes())
    }
}

pub(crate) fn shown_diff(diff: &str) -> String {
    let lines: Vec<_> = diff.split("\r\n").map(visible_lines).collect();
    lines.join("\r\n")
}

pub(crate) fn import(root: &Path, origins: &[Origin], dry_run: bool) -> Result<ExitCode> {
    let allow = merge::Target::read(root, &[])?.allow();
    let root = &Root::new(root, &allow);
    let mut found = search(root, origins)?;
    let target = merge::Target::read(root, &found.read)?;
    let jobs = found.jobs.len();
    let imported = assemble(root, &mut found, &target);
    let kept_own = jobs - found.jobs.len();
    let mut out = Shown(std::io::stdout().lock());
    if imported.tasks.is_empty() && kept_own > 0 && !target.has_owned() {
        report(root, &found, &mut out)?;
        writeln!(
            out,
            "nothing to import: rasp.toml has its own task for each job"
        )?;
        return Ok(ExitCode::SUCCESS);
    }
    if imported.tasks.is_empty() && !target.has_owned() {
        report(root, &found, &mut out)?;
        if found.files.is_empty() {
            bail!(
                "found no CI to import; rasp reads .github/workflows, .gitlab-ci.yml, Makefile, justfile, Taskfile.yml and package.json scripts"
            );
        }
        bail!(
            "{} {} nothing rasp can run on this machine",
            found.files.join(", "),
            if found.files.len() == 1 {
                "has"
            } else {
                "have"
            }
        );
    }
    let change = target.with(&imported)?;
    if dry_run {
        out.0.write_all(shown_diff(&change.diff()).as_bytes())?;
    } else {
        change.write()?;
    }
    if imported.pipeline.is_empty() {
        writeln!(
            out,
            "note: no task can go into the ci pipeline on this machine"
        )?;
    } else if checks_nothing(&found) {
        writeln!(
            out,
            "note: no task in the ci pipeline tests, lints or builds, so a green `rasp ci` says nothing about the code"
        )?;
    }
    let tasks = plural(found.jobs.len(), "task");
    let files = found.files.join(", ");
    let file = change.shown();
    if change.is_empty() {
        writeln!(out, "{file} already has {tasks} from {files}")?;
    } else if dry_run {
        writeln!(out, "would import {tasks} from {files} into {file}")?;
    } else {
        writeln!(out, "imported {tasks} from {files} into {file}")?;
    }
    for name in &imported.pipeline {
        writeln!(out, "  {name}")?;
    }
    for job in found.jobs.iter().filter(|job| job.outside.is_some()) {
        writeln!(
            out,
            "  {} (not in the ci pipeline: {}; run it with `rasp ci --job {}`)",
            job.name,
            job.outside.as_deref().unwrap_or_default(),
            job.name
        )?;
    }
    report(root, &found, &mut out)?;
    writeln!(
        out,
        "{}",
        if change.is_empty() {
            "nothing changed"
        } else if dry_run {
            "nothing was written; run it again without --dry-run"
        } else {
            "next: read the tasks, then run `rasp ci`"
        }
    )?;
    crate::footer::say(format!(
        "{} {}",
        if dry_run || change.is_empty() {
            "Read"
        } else {
            "Imported"
        },
        tasks
    ));
    Ok(ExitCode::SUCCESS)
}

fn report<W: std::io::Write>(root: &Path, found: &Found, out: &mut Shown<W>) -> Result<()> {
    if !found.left_out.is_empty() {
        writeln!(out, "left out, these stay on your hosted CI:")?;
        for item in &found.left_out {
            let step = if item.what.is_empty() {
                String::new()
            } else {
                format!(" / {}", item.what)
            };
            writeln!(out, "  {}{step}: {}", item.job, item.why)?;
        }
    }
    for (tool, versions) in &found.tools {
        let set_up = if versions.is_empty() {
            "one".to_owned()
        } else {
            versions.iter().cloned().collect::<Vec<_>>().join(", ")
        };
        writeln!(
            out,
            "note: uses {tool} from your machine; hosted CI sets up {set_up}"
        )?;
    }
    for note in &found.notes {
        writeln!(out, "note: {note}")?;
    }
    if let Some(text) = crate::deploy::suggest::advice(root) {
        write!(out, "{text}")?;
    }
    Ok(())
}

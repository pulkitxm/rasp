use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::Result;
use serde_yaml_ng::Value as Yaml;

use super::actions::{self, Action};
use super::expr::{self, Scope, Values};
use super::lost::Lost;
use super::places::filled;
use super::rewrites;
use super::risk::{self, Project, Root};
use super::script::{self, Lang, Step, System};
use super::verdict::{self, Verdict, always_fails, can_fail, set_by_a_step};
use super::{Found, Job, LeftOut, MOST_LEGS, commands, shell, slug, yaml};

const DIR: &str = ".github/workflows";
const MOST_COMBINATIONS: usize = 256;
const DEEPEST: usize = 4;

pub(super) fn find(root: &Root) -> Result<Found> {
    let mut found = Found::default();
    let mut files: Vec<String> = rasp_write::own_folder(&root.join(DIR))
        .into_iter()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| {
            Path::new(name)
                .extension()
                .is_some_and(|ext| ext == "yml" || ext == "yaml")
        })
        .collect();
    files.sort_unstable();
    let repository = repository(root);
    let mut only_called = Vec::new();
    for name in files {
        let file = format!("{DIR}/{name}");
        let Some(text) = yaml::read(root, &file)? else {
            continue;
        };
        let workflow = yaml::parse(&text, &file)?;
        if let Some(why) = not_ci(&workflow) {
            if why.is_empty() {
                only_called.push(file);
            } else {
                found.leave_out(&file, "", why);
            }
            continue;
        }
        found.files.push(file.clone());
        let mut reader = Reader {
            root,
            origin: file.clone(),
            file,
            workflow: &workflow,
            repository: repository.clone(),
            inputs: typed_by_hand(&workflow),
            prefix: String::new(),
            depth: 0,
            skipped: Vec::new(),
            found: &mut found,
        };
        reader.jobs()?;
    }
    for file in only_called {
        if !found.called.contains(&file) {
            let why = "runs only when another workflow calls it, and none that is imported does";
            found.leave_out(&file, "", why);
        }
    }
    once_each(&mut found);
    for ((tool, expression), jobs) in std::mem::take(&mut found.versions) {
        let (gets, its, it, runs) = if jobs.len() == 1 {
            ("gets", "its", "it", "runs")
        } else {
            ("get", "their", "they", "run")
        };
        found.note(format!(
            "{} {gets} {its} {tool} version from {expression}, which only GitHub knows; here {it} {runs} with the {tool} you have, so a pass does not prove that version",
            Vec::from_iter(jobs).join(", ")
        ));
    }
    for (names, jobs) in std::mem::take(&mut found.computed) {
        let verb = if jobs.len() == 1 { "gets" } else { "get" };
        found.note(format!(
            "{} {verb} {names} from an expression rasp cannot work out; here it is only set when your own environment sets it",
            Vec::from_iter(jobs).join(", ")
        ));
    }
    for (job, path) in std::mem::take(&mut found.downloads) {
        let place = if path.is_empty() {
            "the project folder"
        } else {
            &path
        };
        let writes_it = |job: &&Job| {
            job.outputs
                .iter()
                .any(|output| output.trim_end_matches("/**").trim_end_matches('/') == path)
        };
        let makers: Vec<String> = found
            .jobs
            .iter()
            .filter(writes_it)
            .map(|job| job.name.clone())
            .collect();
        if makers.len() > 1 {
            found.note(format!(
                "{} each write {place}, and {job} reads it; here it gets what the last of them wrote",
                makers.join(", ")
            ));
        }
        if makers.is_empty()
            && found
                .jobs
                .iter()
                .any(|kept| kept.source.ends_with(&format!("#{job}")))
        {
            found.note(format!(
                "{job} gets the files of an earlier job in {place} on hosted CI; here they stay where that job writes them, so change the paths in its task"
            ));
        }
    }
    for (call, made) in std::mem::take(&mut found.calls).into_iter().rev() {
        for job in &mut found.jobs {
            if job.needs.contains(&call) && !made.is_empty() {
                job.needs.retain(|need| *need != call);
                job.needs.extend(made.iter().cloned());
            }
        }
        let inside = found.waits.get(&call).cloned().unwrap_or_default();
        for waits in found.waits.values_mut() {
            if waits.contains(&call) && !inside.is_empty() {
                waits.retain(|need| *need != call);
                waits.extend(inside.iter().cloned());
            }
        }
    }
    Ok(found)
}

fn merge_twins(found: &mut Found) -> bool {
    let mut groups: BTreeMap<&str, Vec<&Job>> = BTreeMap::new();
    for job in &found.jobs {
        groups.entry(&job.source).or_default().push(job);
    }
    let is_same = |one: &[&Job], other: &[&Job]| {
        one.len() == other.len() && one.iter().zip(other).all(|(one, other)| one.does_as(other))
    };
    let rank = |jobs: &[&Job]| {
        let name = jobs.first().map_or("", |job| job.source.as_str());
        (name.len(), name.to_owned())
    };
    let mut gone: BTreeMap<String, String> = BTreeMap::new();
    let mut renamed: Vec<(String, String)> = Vec::new();
    for (source, jobs) in &groups {
        let twins = groups.values().filter(|other| is_same(jobs, other));
        let Some(first) = twins.min_by_key(|other| rank(other)) else {
            continue;
        };
        let Some(kept) = first.first().filter(|kept| kept.source != *source) else {
            continue;
        };
        drop(gone.insert((*source).to_owned(), kept.source.clone()));
        let pairs = jobs.iter().zip(first);
        renamed.extend(pairs.map(|(job, kept)| (job.name.clone(), kept.name.clone())));
    }
    found.jobs.retain(|job| !gone.contains_key(&job.source));
    let renew = |needs: &mut Vec<String>| {
        for need in needs {
            if let Some(kept) = gone.get(need) {
                need.clone_from(kept);
            }
        }
    };
    found.jobs.iter_mut().for_each(|job| renew(&mut job.needs));
    found.waits.values_mut().for_each(renew);
    found.calls.iter_mut().for_each(|(_, made)| renew(made));
    found.gives.retain(|source| !gone.contains_key(source));
    for (name, kept) in &renamed {
        if name == kept {
            continue;
        }
        for jobs in found
            .versions
            .values_mut()
            .chain(found.computed.values_mut())
        {
            _ = jobs.remove(name);
        }
        found.downloads.retain(|(job, _)| job != name);
        let all = found.notes.clone();
        found.notes.retain(|note| {
            let rest = note.strip_prefix(name.as_str());
            rest.is_none_or(|rest| !all.contains(&format!("{kept}{rest}")))
        });
    }
    !gone.is_empty()
}

fn once_each(found: &mut Found) {
    while merge_twins(found) {}
    let defined = &found.defined;
    let rank = |index: usize, job: &str| (job.len(), index);
    let is_told_by = |one: (usize, &LeftOut), other: (usize, &LeftOut)| {
        let places = |item: &LeftOut| defined.get(&item.job);
        other.1.what == one.1.what
            && other.1.why == one.1.why
            && rank(other.0, &other.1.job) < rank(one.0, &one.1.job)
            && places(one.1)
                .zip(places(other.1))
                .is_some_and(|(one, other)| !one.is_disjoint(other))
    };
    let listed = || found.left_out.iter().enumerate();
    let told: BTreeSet<usize> = listed()
        .filter(|one| listed().any(|other| is_told_by(*one, other)))
        .map(|(index, _)| index)
        .collect();
    let mut place = 0..;
    found
        .left_out
        .retain(|_| place.next().is_none_or(|index| !told.contains(&index)));
}

fn unknown_version(uses: &str, step: &Yaml, scope: &Scope) -> Option<String> {
    let given = actions::version_keys(uses)
        .iter()
        .find_map(|key| actions::with(step, key))?;
    match expr::fill(&given, scope) {
        Ok(text) => text.contains(script::OPEN).then(|| one_line(&given)),
        Err(expression) => Some(expression),
    }
}

fn repository(root: &Path) -> Option<String> {
    let url = crate::hooks::git::config(root, "remote.origin.url")?;
    crate::ci::repository_of(&url).map(|(_, name)| name)
}

fn typed_by_hand(workflow: &Yaml) -> Values {
    let on = workflow
        .get("on")
        .or_else(|| workflow.get(Yaml::Bool(true)));
    let declared = on
        .and_then(|on| on.get("workflow_dispatch"))
        .and_then(|by_hand| by_hand.get("inputs"));
    yaml::entries(declared)
        .into_iter()
        .map(|(name, _)| (name, String::new()))
        .collect()
}

fn not_ci(workflow: &Yaml) -> Option<String> {
    let on = workflow
        .get("on")
        .or_else(|| workflow.get(Yaml::Bool(true)));
    let events: Vec<(String, Option<&Yaml>)> = match on {
        Some(Yaml::Mapping(_)) => yaml::entries(on)
            .into_iter()
            .map(|(name, value)| (name, Some(value)))
            .collect(),
        other => yaml::strings(other)
            .into_iter()
            .map(|name| (name, None))
            .collect(),
    };
    let only_tags = |settings: Option<&Yaml>| {
        settings.is_some_and(|settings| {
            settings.get("tags").is_some()
                && settings.get("branches").is_none()
                && settings.get("branches-ignore").is_none()
        })
    };
    let is_ci = events.iter().any(|(name, settings)| match name.as_str() {
        "pull_request" | "merge_group" => true,
        "push" => !only_tags(*settings),
        _ => false,
    });
    if is_ci {
        return None;
    }
    if events.iter().all(|(name, _)| name == "workflow_call") {
        return Some(String::new());
    }
    let names: Vec<&str> = events
        .iter()
        .map(|(name, _)| {
            if name == "push" {
                "a pushed tag"
            } else {
                name.as_str()
            }
        })
        .collect();
    Some(format!(
        "runs on {}, not on a push or a pull request",
        names.join(", ")
    ))
}

struct Reader<'a> {
    root: &'a Root,
    origin: String,
    file: String,
    workflow: &'a Yaml,
    repository: Option<String>,
    inputs: Values,
    prefix: String,
    depth: usize,
    skipped: Vec<(String, String)>,
    found: &'a mut Found,
}

#[derive(Debug, Default)]
struct Environment {
    known: BTreeMap<String, String>,
    live: BTreeMap<String, String>,
    missing: BTreeMap<String, String>,
}

impl Environment {
    fn add(&mut self, value: Option<&Yaml>, scope: &mut Scope) {
        for (name, value) in yaml::entries(value) {
            let Some(text) = yaml::scalar(value).filter(|_| is_name(&name)) else {
                continue;
            };
            drop(self.known.remove(&name));
            drop(self.live.remove(&name));
            drop(self.missing.remove(&name));
            match expr::fill(&text, scope) {
                Ok(text) => {
                    drop(scope.env.insert(name.clone(), text.clone()));
                    if text.contains(script::OPEN) {
                        drop(self.live.insert(name, text));
                    } else {
                        drop(self.known.insert(name, text));
                    }
                }
                Err(expression) => {
                    drop(scope.env.remove(&name));
                    drop(self.missing.insert(name, unknown(&expression)));
                }
            }
        }
    }
}

fn unknown(expression: &str) -> String {
    let inner = expression
        .trim_start_matches("${{")
        .trim_end_matches("}}")
        .trim();
    if inner == "github.token" {
        return "needs the secret GITHUB_TOKEN".to_owned();
    }
    if let Some((_, rest)) = inner.split_once("secrets.") {
        let name: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        return format!("needs the secret {name}");
    }
    format!("uses {expression}, which only GitHub knows")
}

#[derive(Debug, Default)]
struct Built {
    installs: Vec<commands::Install>,
    steps: Vec<Step>,
    outputs: Vec<String>,
    loses_outputs: bool,
    is_past_setup: bool,
    toolchain: Option<String>,
    versions: BTreeSet<(String, String)>,
    unchecked: Option<String>,
    lost: Lost,
    downloads: bool,
    gives_without: Option<String>,
}

#[derive(Clone, Copy)]
struct Place<'a> {
    scope: &'a Scope,
    job: &'a str,
    env: &'a Environment,
    shell: Option<&'a str>,
    dir: Option<&'a str>,
    system: System,
    depth: usize,
    given: &'a Values,
    refused: Option<&'a str>,
    may_fail: bool,
    only_on: Option<(System, bool)>,
}

fn in_folder(folder: &str, file: &str) -> String {
    let folder = folder.trim_end_matches('/');
    if folder.is_empty() {
        file.to_owned()
    } else {
        format!("{folder}/{file}")
    }
}

fn of_the_repository(uses: &str) -> Option<&str> {
    uses.strip_prefix("./").or_else(|| uses.strip_prefix("$/"))
}

fn gives_artifacts(root: &Root, steps: Option<&Yaml>, depth: usize) -> bool {
    yaml::steps(steps).into_iter().any(|step| {
        let uses = yaml::text(step, "uses").unwrap_or_default();
        let Some(folder) = of_the_repository(&uses).filter(|_| depth < DEEPEST) else {
            return uses.contains("upload-artifact");
        };
        ["action.yml", "action.yaml"].iter().any(|file| {
            let shown = in_folder(folder, file);
            let text = yaml::read(root, &shown).ok().flatten();
            let action = text.and_then(|text| yaml::parse(&text, &shown).ok());
            action.is_some_and(|action| {
                let steps = action.get("runs").and_then(|runs| runs.get("steps"));
                gives_artifacts(root, steps, depth + 1)
            })
        })
    })
}

fn names_in(uses: &str, step: &Yaml) -> String {
    let wrapped = step.get("with").and_then(|with| yaml::text(with, "action"));
    format!("{uses} {}", wrapped.unwrap_or_default())
}

fn nearest(systems: &[System]) -> System {
    [System::Linux, System::Macos, System::Windows]
        .into_iter()
        .find(|wanted| systems.contains(wanted))
        .unwrap_or(System::Linux)
}

fn is_for_tags(condition: &str) -> bool {
    let bare = condition.trim().trim_start_matches("${{").trim_start();
    let after = bare
        .strip_prefix("startsWith(github.ref, 'refs/tags/")
        .and_then(|rest| rest.split_once("')"))
        .map(|(_, rest)| rest)
        .or_else(|| bare.strip_prefix("github.ref_type == 'tag'"));
    let is_whole = |rest: &str| {
        let rest = rest.trim_start();
        rest.is_empty() || rest.starts_with("}}") || rest.starts_with("&&")
    };
    !condition.contains("||") && after.is_some_and(is_whole)
}

fn commands_in(step: &Yaml) -> Vec<String> {
    let with = |key: &str| yaml::text(step.get("with")?, key);
    let given = ["args", "build", "command", "run"].into_iter();
    let script = with("script").unwrap_or_default();
    given
        .filter_map(with)
        .chain(rewrites::runs_in_script(&script))
        .chain(
            script
                .to_ascii_lowercase()
                .contains("write")
                .then(|| script.clone()),
        )
        .collect()
}

impl Reader<'_> {
    fn jobs(&mut self) -> Result<()> {
        let workflow = self.workflow;
        for (id, job) in yaml::entries(workflow.get("jobs")) {
            let needs = yaml::strings(job.get("needs"))
                .into_iter()
                .map(|need| format!("{}#{}{need}", self.file, self.prefix))
                .collect();
            let source = format!("{}#{}{id}", self.file, self.prefix);
            if gives_artifacts(self.root, job.get("steps"), 0) || job.get("uses").is_some() {
                _ = self.found.gives.insert(source.clone());
            }
            drop(self.found.waits.insert(source, needs));
            self.job(&id, job)?;
        }
        Ok(())
    }

    fn whole(&self) -> String {
        serde_yaml_ng::to_string(self.workflow).unwrap_or_default()
    }

    fn scope(&self) -> Scope {
        Scope {
            repository: self.repository.clone(),
            inputs: self.inputs.clone(),
            root: self.root.to_path_buf(),
            ..Scope::default()
        }
    }

    fn refuse_job(id: &str, job: &Yaml) -> Option<String> {
        if let Some(place) = job.get("environment") {
            let name = yaml::scalar(place)
                .or_else(|| yaml::text(place, "name"))
                .unwrap_or_else(|| "an environment".to_owned());
            return Some(format!("deploys to {name}"));
        }
        risk::is_release(id).then(|| "publishes or deploys, going by its name".to_owned())
    }

    fn job(&mut self, id: &str, job: &Yaml) -> Result<()> {
        let shown = format!("{}{id}", self.prefix);
        let defined = self.found.defined.entry(shown.clone()).or_default();
        _ = defined.insert(format!("{}#{id}", self.origin));
        if let Some(why) = Self::refuse_job(id, job) {
            self.found.leave_out(&shown, "", why);
            return Ok(());
        }
        if let Some(uses) = yaml::text(job, "uses") {
            return self.reusable(&shown, &uses, job);
        }
        let services: Vec<String> = yaml::entries(job.get("services"))
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        if let Some(container) = job.get("container") {
            let image = yaml::scalar(container)
                .or_else(|| yaml::text(container, "image"))
                .unwrap_or_default();
            self.found.note(format!(
                "{shown} runs in the container {image} on hosted CI and directly on your machine here"
            ));
        }
        let Some(legs) = legs(job.get("strategy")) else {
            self.found
                .leave_out(&shown, "", "its matrix is computed while the workflow runs");
            return Ok(());
        };
        if legs.is_empty() {
            self.found
                .leave_out(&shown, "", "its matrix has no combination to run");
            return Ok(());
        }
        let home = self.home(job, &legs);
        let mut built: Vec<(Values, System, Job)> = Vec::new();
        let mut undecided = None;
        let mut refused = None;
        let mut never: Option<Vec<(String, String)>> = None;
        for leg in &legs {
            let mut scope = self.scope();
            scope.matrix.clone_from(leg);
            if let Some(text) = job.get("if").and_then(yaml::scalar) {
                match expr::condition(&text, &scope) {
                    Some(true) => {}
                    Some(false) => {
                        refused = Some(text);
                        continue;
                    }
                    None => {
                        undecided = Some(text);
                        continue;
                    }
                }
            }
            let system = system(job.get("runs-on"), &scope);
            let named = self.found.left_out.len();
            let mut leg_job = self.leg(&shown, job, &mut scope, system)?;
            if system != home {
                self.found.left_out.truncate(named);
            }
            let skipped = std::mem::take(&mut self.skipped);
            if let Some(never) = &mut never {
                never.retain(|step| skipped.contains(step));
            } else {
                never = Some(skipped);
            }
            leg_job.outside = outside(&services, job, &scope).or(leg_job.outside);
            built.push((leg.clone(), system, leg_job));
        }
        if built.is_empty() {
            if let Some(text) = undecided.or(refused) {
                self.found.leave_out(&shown, "", only_if(&text));
            }
            return Ok(());
        }
        for (label, why) in never.unwrap_or_default() {
            self.found.leave_out(&shown, label, why);
        }
        self.keep(&shown, id, job, built);
        Ok(())
    }

    fn home(&self, job: &Yaml, legs: &[Values]) -> System {
        let mut systems = Vec::new();
        for leg in legs {
            let mut scope = self.scope();
            scope.matrix.clone_from(leg);
            let condition = job.get("if").and_then(yaml::scalar);
            if condition.is_none_or(|text| expr::condition(&text, &scope) == Some(true)) {
                systems.push(system(job.get("runs-on"), &scope));
            }
        }
        nearest(&systems)
    }

    fn keep(&mut self, shown: &str, id: &str, job: &Yaml, built: Vec<(Values, System, Job)>) {
        let total = built.len();
        let systems: Vec<System> = built.iter().map(|(_, system, _)| *system).collect();
        let home = nearest(&systems);
        let elsewhere: BTreeSet<&str> = built
            .iter()
            .filter(|(_, system, _)| *system != home)
            .map(|(_, system, _)| system.name())
            .collect();
        if !elsewhere.is_empty() {
            let names: Vec<&str> = elsewhere.into_iter().collect();
            self.found.leave_out(
                shown,
                "",
                format!("its {} runs need that system", names.join(" and ")),
            );
        }
        let toolchains: BTreeSet<Option<String>> = built
            .iter()
            .filter(|(_, system, _)| *system == home)
            .map(|(_, _, job)| job.toolchain.clone())
            .collect();
        let mut built = built;
        if toolchains.len() > 1 {
            built.sort_by_key(|(_, _, job)| job.toolchain.as_deref() != Some("stable"));
        }
        let mut kept: Vec<(Values, Job)> = Vec::new();
        for (leg, system, mut candidate) in built {
            if let Some(version) = candidate.toolchain.take()
                && toolchains.len() == 1
                && version != "stable"
            {
                _ = candidate
                    .env
                    .entry("RUSTUP_TOOLCHAIN".to_owned())
                    .or_insert(version);
            }
            let same = kept.iter_mut().find(|(_, other)| {
                other.steps == candidate.steps
                    && other.env == candidate.env
                    && other.installs == candidate.installs
            });
            let is_new = same.is_none();
            if system == home
                && candidate.outside.is_none()
                && let Some((_, other)) = same
            {
                other.outside = None;
            }
            if system == home && !candidate.steps.is_empty() && is_new {
                kept.push((leg, candidate));
            }
        }
        if kept.is_empty() {
            let of_this_job = format!("{shown} checks out ");
            self.found
                .notes
                .retain(|note| !note.starts_with(&of_this_job));
            let is_explained = self.found.left_out.iter().any(|item| item.job == shown);
            if !is_explained {
                self.found
                    .leave_out(shown, "", "has no command to run on this machine");
            }
            return;
        }
        if total > kept.len() && kept.len() == 1 && total > 1 {
            self.found.note(format!(
                "{shown} has {total} matrix runs that differ only in the machine or the version they set up; one runs here, with what is installed"
            ));
        }
        if kept.len() > MOST_LEGS {
            self.found.leave_out(
                shown,
                "",
                format!(
                    "{} of its {} matrix runs, only the first is imported",
                    kept.len() - 1,
                    kept.len()
                ),
            );
            kept.truncate(1);
        }
        let suffixes = suffixes(&kept);
        let needs: Vec<String> = yaml::strings(job.get("needs"))
            .into_iter()
            .map(|need| format!("{}#{}{need}", self.file, self.prefix))
            .collect();
        for ((_, mut candidate), suffix) in kept.into_iter().zip(suffixes) {
            candidate.name = slug(&format!("{shown}-{suffix}"));
            candidate.source = format!("{}#{}{id}", self.file, self.prefix);
            candidate.defined = format!("{}#{id}", self.origin);
            candidate.needs.clone_from(&needs);
            if home != System::Linux && candidate.outside.is_none() {
                candidate.outside = Some(format!("needs {}", home.name()));
            }
            self.found.jobs.push(candidate);
        }
    }

    fn leg(&mut self, shown: &str, job: &Yaml, scope: &mut Scope, system: System) -> Result<Job> {
        let mut env = Environment::default();
        env.add(self.workflow.get("env"), scope);
        let container = job
            .get("container")
            .and_then(|container| container.get("env"));
        env.add(container, scope);
        env.add(job.get("env"), scope);
        let default = |key: &str| {
            [job, self.workflow]
                .into_iter()
                .find_map(|owner| yaml::text(owner.get("defaults")?.get("run")?, key))
        };
        let (shell, dir) = (default("shell"), default("working-directory"));
        let place = Place {
            scope,
            job: shown,
            env: &env,
            shell: shell.as_deref(),
            dir: dir.as_deref(),
            system,
            depth: 0,
            given: &Values::new(),
            refused: None,
            may_fail: false,
            only_on: None,
        };
        let mut built = Built::default();
        self.steps(job.get("steps"), &place, &mut built)?;
        for (name, value) in yaml::entries(job.get("outputs")) {
            let judged = yaml::scalar(value)
                .and_then(|value| verdict::outcome_in(&value))
                .filter(|_| self.whole().contains(&format!(".outputs.{name}")));
            let is_kept = |id: &String| built.steps.iter().any(|step| step.id.as_ref() == Some(id));
            if let Some(id) = judged.filter(is_kept) {
                built.unchecked = Some(format!("another job looks at the result of `{id}`"));
            }
        }
        let unset: Vec<&str> = env
            .missing
            .iter()
            .filter(|(_, why)| why.contains("secret"))
            .map(|(name, _)| name.as_str())
            .collect();
        if !unset.is_empty() && !built.steps.is_empty() {
            self.found.note(format!(
                "{shown} gets {} from a secret on hosted CI; here it is only set when your own environment sets it",
                unset.join(", ")
            ));
        }
        let computed: Vec<&str> = env
            .missing
            .iter()
            .filter(|(_, why)| !why.contains("secret"))
            .map(|(name, _)| name.as_str())
            .collect();
        if !computed.is_empty() && !built.steps.is_empty() {
            _ = self
                .found
                .computed
                .entry(computed.join(", "))
                .or_default()
                .insert(shown.to_owned());
        }
        for version in std::mem::take(&mut built.versions) {
            if !built.steps.is_empty() {
                let jobs = self.found.versions.entry(version).or_default();
                _ = jobs.insert(shown.to_owned());
            }
        }
        self.without_powershell(shown, &mut built.steps);
        let is_empty = |step: &Step| commands::only_prepares_or_downloads(&step.run);
        let works_out = |step: &Step| commands::only_works_out(&step.run);
        let is_for_others = job.get("outputs").is_some()
            && built.steps.iter().any(works_out)
            && built
                .steps
                .iter()
                .all(|step| is_empty(step) || works_out(step));
        if is_for_others {
            built.steps.clear();
            let why = "only works out values for other jobs";
            self.found.leave_out(shown, "", why);
        } else if self.found.has_left_out(shown) && built.steps.iter().all(is_empty) {
            let installs = built.installs.iter().map(|install| install.command.clone());
            let steps = std::mem::take(&mut built.steps);
            for label in installs.chain(steps.iter().map(Step::label)) {
                self.found.leave_out(
                    shown,
                    label,
                    "only prepares for the steps that are left out",
                );
            }
        }
        let settings = commands::settings(&env.known);
        for install in &mut built.installs {
            install.env.clone_from(&settings);
            install
                .env
                .extend(commands::read_by_a_gemfile(self.root, install, &env.known));
        }
        let name = yaml::text(job, "name").and_then(|name| expr::fill(&name, scope).ok());
        Ok(Job {
            description: name
                .map(|name| script::in_script(&name))
                .filter(|name| name != shown),
            installs: built.installs,
            steps: built.steps,
            pass_env: env
                .missing
                .into_keys()
                .filter(|name| is_name(name))
                .collect(),
            env: env.known,
            outputs: built.outputs,
            uncached: built.loses_outputs,
            downloads: built.downloads,
            gives_without: built.gives_without,
            toolchain: built.toolchain,
            outside: built.unchecked,
            ..Job::default()
        })
    }

    fn without_powershell(&mut self, shown: &str, steps: &mut Vec<Step>) {
        steps.retain(|step| {
            step.lang != Lang::Pwsh
                || step
                    .only_on
                    .is_none_or(|(system, wanted)| (system == System::Windows) == wanted)
        });
        if steps.iter().all(|step| step.lang == Lang::Pwsh) {
            return;
        }
        for step in steps.iter().filter(|step| step.lang == Lang::Pwsh) {
            self.found.leave_out(
                shown,
                step.label(),
                "runs in PowerShell, in a job whose other steps run in another shell",
            );
        }
        steps.retain(|step| step.lang != Lang::Pwsh);
    }

    fn steps(&mut self, steps: Option<&Yaml>, place: &Place<'_>, built: &mut Built) -> Result<()> {
        let mut known = place.scope.clone();
        for step in yaml::steps(steps) {
            let place = &Place {
                scope: &known,
                ..*place
            };
            let scope = place.scope;
            let uses = yaml::text(step, "uses");
            let label = label(step, scope);
            let mut only_on = None;
            if let Some(text) = step.get("if").and_then(yaml::scalar) {
                let run = yaml::text(step, "run").unwrap_or_default();
                if let Some(name) = set_by_a_step(&text, &built.steps).filter(|_| can_fail(&run)) {
                    built.unchecked = Some(format!(
                        "a step that is left out fails the job when an earlier step sets {name}"
                    ));
                }
                only_on = one_system(&text);
                let is_quiet = uses.as_deref().is_some_and(actions::is_ready);
                let is_a_verdict =
                    text.contains("needs.") && text.contains(".outputs.") && always_fails(&run);
                match expr::condition(&text, scope).filter(|_| !is_a_verdict) {
                    Some(true) => {}
                    Some(false) if is_quiet => continue,
                    Some(false) if text.contains("matrix.") => {
                        self.skipped.push((label, only_if(&text)));
                        continue;
                    }
                    None if only_on.is_some() => {}
                    None if is_quiet => continue,
                    never => {
                        let may_run = never.is_none() && !is_for_tags(&text);
                        if may_run {
                            built.lost.skip(&label, &run);
                        }
                        if let Some(uses) = uses.as_ref().filter(|_| may_run) {
                            built.lost.skip_action(
                                &label,
                                &names_in(uses, step),
                                &commands_in(step),
                            );
                        }
                        self.found.leave_out(place.job, label, only_if(&text));
                        continue;
                    }
                }
            }
            if let Some(uses) = uses {
                if only_on.is_some_and(|(system, wanted)| (system == place.system) != wanted) {
                    continue;
                }
                let place = &Place {
                    only_on: only_on.or(place.only_on),
                    ..*place
                };
                self.action(&uses, step, &label, place, built)?;
                if let (Some(id), Some(version)) = (yaml::text(step, "id"), &built.toolchain) {
                    drop(
                        known
                            .steps
                            .insert(format!("{id}.outputs.name"), version.clone()),
                    );
                }
            } else if let Some(run) = yaml::text(step, "run") {
                if yaml::text(step, "background").is_some_and(|text| text != "false") {
                    let why = "runs beside the steps after it, which rasp cannot do in one task";
                    built.lost.add(&label, &run, why, self.root);
                    self.found.leave_out(place.job, label, why);
                    continue;
                }
                built.downloads |= commands::downloads_from_a_run(&run);
                match command(&run, step, place) {
                    Ok(found) => {
                        let found = Step {
                            only_on,
                            name: name(step, scope),
                            ..found
                        };
                        self.push(found, &label, place, built);
                    }
                    Err(why) => {
                        built.lost.add(&label, &run, &why, self.root);
                        self.found.leave_out(place.job, label, why);
                    }
                }
            } else if !only_waits(step) {
                built.lost.skip_action(&label, "", &[]);
                let why = "is a kind of step that rasp does not know";
                self.found.leave_out(place.job, label, why);
            }
        }
        judge(steps, place.scope, built);
        Ok(())
    }

    fn push(&mut self, mut step: Step, label: &str, place: &Place<'_>, built: &mut Built) {
        let folder = self.root.join(step.dir.as_deref().unwrap_or_default());
        if let Some(version) = toolchain_set_by(&step, place.env, self.root) {
            self.found.tool("rust".to_owned(), Some(version.clone()));
            built.toolchain = Some(version);
        }
        let (kept, dropped) = risk::without_installs(&step.run);
        for (line, why) in dropped {
            built.lost.add(label, &line, &why, &folder);
            self.found.leave_out(place.job, label, why);
        }
        if kept.trim().is_empty() {
            return;
        }
        step.run = kept;
        step.only_on = step.only_on.or(place.only_on);
        if let Some(why) = blocked(&step, place.env, self.root) {
            let runs_here = step
                .only_on
                .is_none_or(|(system, wanted)| (system == place.system) == wanted);
            if runs_here {
                built.lost.add(label, &step.run, &why, &folder);
            }
            let others = commands::others_in(&step.run, &why);
            let why = if others.is_empty() {
                why
            } else {
                format!(
                    "{why}; the whole step is left out, also {}",
                    others.join(", ")
                )
            };
            self.found.leave_out(place.job, label, why);
            return;
        }
        if let Some(why) = built.lost.needed_by(&step, self.root) {
            built.loses_outputs = true;
            _ = built.unchecked.get_or_insert(why);
        }
        built.lost.ran(&step.run);
        for (name, value) in &place.env.live {
            _ = step
                .env
                .entry(name.clone())
                .or_insert_with(|| value.clone());
        }
        if built.is_past_setup {
            built.steps.push(step);
            return;
        }
        let (installs, left) = commands::split_installs(step);
        for install in installs {
            if !built.installs.contains(&install) {
                built.installs.push(install);
            }
        }
        if let Some(step) = left {
            built.is_past_setup = step.lang == Lang::Python || !commands::only_shows(&step.run);
            built.steps.push(step);
        }
    }

    fn action(
        &mut self,
        uses: &str,
        step: &Yaml,
        label: &str,
        place: &Place<'_>,
        built: &mut Built,
    ) -> Result<()> {
        let scope = place.scope;
        let with = |key: &str| {
            actions::with(step, key)
                .and_then(|text| expr::fill(&text, scope).ok())
                .map(|text| script::in_script(&text))
        };
        if let Some(folder) = of_the_repository(uses) {
            return self.composite((uses, folder), step, label, place, built);
        }
        if uses.starts_with("actions/upload-artifact@") {
            let paths = with("path").unwrap_or_default();
            let (outputs, loses) = super::outputs(self.root, paths.lines());
            for output in outputs {
                if !built.outputs.contains(&output) {
                    built.outputs.push(output);
                }
            }
            built.loses_outputs |= loses;
            built.gives_without = built.gives_without.take().or_else(|| built.lost.build());
        }
        if uses.starts_with("actions/cache/restore@")
            && with("fail-on-cache-miss").is_some_and(|value| value == "true")
        {
            built.downloads = true;
        }
        built.downloads |= uses.starts_with("dawidd6/action-download-artifact@");
        if uses.starts_with("actions/download-artifact@") {
            let path = with("path").unwrap_or_default();
            let path = path.trim().trim_start_matches("./").trim_end_matches('/');
            let download = (place.job.to_owned(), path.trim_matches('.').to_owned());
            _ = self.found.downloads.insert(download);
            built.downloads = true;
            if actions::with(step, "run-id").is_some() {
                built.lost.skip_action(label, uses, &[]);
            }
        }
        let is_checkout = uses.starts_with("actions/checkout@");
        if is_checkout && (with("path").is_some() || with("repository").is_some()) {
            self.found.leave_out(
                place.job,
                label,
                "checks out another folder or repository; steps that use it need it in place",
            );
            built
                .lost
                .checkout(label, &with("path").unwrap_or_default(), self.root);
            return Ok(());
        }
        if is_checkout
            && let Some(commit) =
                actions::with(step, "ref").filter(|commit| !commit.contains("${{"))
        {
            self.found.note(format!(
                "{} checks out {commit} on hosted CI; here it runs on the files you have",
                place.job
            ));
        }
        let action = match actions::of(uses, &with) {
            Action::Prepare(tool, version, steps) => {
                if let Some(expression) = unknown_version(uses, step, scope) {
                    _ = built.versions.insert((tool.clone(), expression));
                }
                self.found
                    .tool(tool, version.map(|version| one_line(&version)));
                Action::Run(steps)
            }
            other => other,
        };
        match action {
            Action::Skip | Action::Prepare(..) => {}
            Action::Tool(tool, version) => {
                let version = if let Some(expression) = unknown_version(uses, step, scope) {
                    _ = built.versions.insert((tool.clone(), expression));
                    None
                } else {
                    version.map(|version| one_line(&version))
                };
                if tool == "rust" {
                    built.toolchain.clone_from(&version);
                }
                self.found.tool(tool, version);
            }
            Action::Run(steps) => {
                let (env, _) = match environment(step, place) {
                    Ok(found) => found,
                    Err(why) => {
                        self.found.leave_out(place.job, label, why);
                        return Ok(());
                    }
                };
                for found in steps {
                    let found = Step {
                        id: yaml::text(step, "id"),
                        name: name(step, scope),
                        may_fail: may_fail(step, place),
                        env: env.clone(),
                        ..found
                    };
                    self.push(found, label, place, built);
                }
            }
            Action::Refuse(why) => {
                built
                    .lost
                    .skip_action(label, &names_in(uses, step), &commands_in(step));
                self.found.leave_out(place.job, label, why);
            }
            Action::Unknown => {
                built
                    .lost
                    .skip_action(label, &names_in(uses, step), &commands_in(step));
                self.found.leave_out(
                    place.job,
                    label,
                    format!("the action {uses} has no local equivalent rasp knows"),
                );
            }
        }
        Ok(())
    }

    fn composite(
        &mut self,
        (uses, folder): (&str, &str),
        step: &Yaml,
        label: &str,
        place: &Place<'_>,
        built: &mut Built,
    ) -> Result<()> {
        let scope = place.scope;
        let dir = folder.trim_start_matches("./").trim_end_matches('/');
        let mut action = None;
        for file in ["action.yml", "action.yaml"] {
            let shown = in_folder(dir, file);
            if let Some(text) = yaml::read(self.root, &shown)? {
                action = Some(yaml::parse(&text, &shown)?);
                break;
            }
        }
        let runs = action.as_ref().and_then(|action| action.get("runs"));
        let steps = runs
            .filter(|runs| yaml::text(runs, "using").as_deref() == Some("composite"))
            .and_then(|runs| runs.get("steps"));
        let Some(steps) = steps.filter(|_| place.depth < DEEPEST) else {
            built
                .lost
                .skip_action(label, &names_in(uses, step), &commands_in(step));
            self.found.leave_out(
                place.job,
                label,
                format!("the action {uses} is not a list of commands"),
            );
            return Ok(());
        };
        let (env, with_env, refused) = match environment(step, place) {
            Ok((env, scope)) => (env, scope, None),
            Err(why) => (Values::new(), scope.clone(), Some(why)),
        };
        let inputs = action.as_ref().and_then(|action| action.get("inputs"));
        let scope = Scope {
            inputs: given(inputs, step.get("with"), scope),
            ..with_env
        };
        let place = Place {
            scope: &scope,
            shell: None,
            dir: None,
            depth: place.depth + 1,
            given: &env,
            refused: refused.as_deref(),
            may_fail: may_fail(step, place),
            ..*place
        };
        self.steps(Some(steps), &place, built)
    }

    fn reusable(&mut self, shown: &str, uses: &str, job: &Yaml) -> Result<()> {
        if let Some(text) = job.get("if").and_then(yaml::scalar)
            && expr::condition(&text, &self.scope()) != Some(true)
        {
            self.found.leave_out(shown, "", only_if(&text));
            return Ok(());
        }
        if job.get("strategy").is_some() {
            self.found
                .leave_out(shown, "", "runs a whole workflow for each matrix entry");
            return Ok(());
        }
        let file = of_the_repository(uses).filter(|_| self.depth < DEEPEST);
        let text = file
            .map(|file| yaml::read(self.root, file))
            .transpose()?
            .flatten();
        let (Some(file), Some(text)) = (file, text) else {
            self.found
                .leave_out(shown, "", format!("calls the workflow {uses}"));
            return Ok(());
        };
        _ = self.found.called.insert(file.to_owned());
        let workflow = yaml::parse(&text, file)?;
        let call = workflow
            .get("on")
            .and_then(|on| on.get("workflow_call"))
            .and_then(|call| call.get("inputs"));
        let inputs = given(call, job.get("with"), &self.scope());
        let mut reader = Reader {
            root: self.root,
            origin: file.to_owned(),
            file: self.file.clone(),
            workflow: &workflow,
            repository: self.repository.clone(),
            inputs,
            prefix: format!("{shown}-"),
            depth: self.depth + 1,
            skipped: Vec::new(),
            found: &mut *self.found,
        };
        let first = reader.found.jobs.len();
        let before: BTreeSet<String> = reader.found.waits.keys().cloned().collect();
        reader.jobs()?;
        let needs: Vec<String> = yaml::strings(job.get("needs"))
            .into_iter()
            .map(|need| format!("{}#{}{need}", self.file, self.prefix))
            .collect();
        let mut inside = Vec::new();
        for (source, waits) in &mut self.found.waits {
            if !before.contains(source) {
                waits.extend(needs.iter().cloned());
                inside.push(source.clone());
            }
        }
        let call = format!("{}#{shown}", self.file);
        if !inside.is_empty() {
            _ = self.found.gives.remove(&call);
            drop(self.found.waits.insert(call.clone(), inside));
        }
        let mut made = Vec::new();
        for called in self.found.jobs.iter_mut().skip(first) {
            called.needs.extend(needs.iter().cloned());
            made.push(called.source.clone());
        }
        self.found.calls.push((call, made));
        Ok(())
    }
}

const LONGEST_SUFFIX: usize = 32;

fn suffixes(legs: &[(Values, Job)]) -> Vec<String> {
    if legs.len() < 2 {
        return vec![String::new(); legs.len()];
    }
    let keys: BTreeSet<&String> = legs.iter().flat_map(|(leg, _)| leg.keys()).collect();
    let value = |leg: &Values, key: &String| slug(leg.get(key).map_or("", String::as_str));
    let mut ranked: Vec<(bool, usize, &String)> = keys
        .into_iter()
        .filter_map(|key| {
            let values: BTreeSet<String> = legs.iter().map(|(leg, _)| value(leg, key)).collect();
            let longest = values.iter().map(String::len).max().unwrap_or(0);
            (values.len() > 1).then_some((values.len() < legs.len(), longest, key))
        })
        .collect();
    ranked.sort_unstable();
    let mut names = vec![String::new(); legs.len()];
    for (_, _, key) in ranked {
        for (name, (leg, _)) in names.iter_mut().zip(legs) {
            *name = slug(&format!("{name}-{}", value(leg, key)));
        }
        let distinct: BTreeSet<&String> = names.iter().collect();
        if distinct.len() == legs.len() {
            break;
        }
    }
    let distinct: BTreeSet<&String> = names.iter().collect();
    if distinct.len() < legs.len() || names.iter().any(|name| name.len() > LONGEST_SUFFIX) {
        return (1..=legs.len()).map(|number| number.to_string()).collect();
    }
    names
}

fn only_waits(step: &Yaml) -> bool {
    ["wait", "wait-all", "cancel"]
        .iter()
        .any(|key| step.get(key).is_some())
}

fn only_if(condition: &str) -> String {
    let condition = condition.split_whitespace().collect::<Vec<_>>().join(" ");
    format!("runs only if `{condition}`")
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(", ")
}

fn given(declared: Option<&Yaml>, with: Option<&Yaml>, scope: &Scope) -> Values {
    let mut values = Values::new();
    for (name, input) in yaml::entries(declared) {
        if let Some(default) = input.get("default").and_then(yaml::scalar)
            && let Ok(default) = expr::fill(&default, scope)
        {
            drop(values.insert(name, default));
        }
    }
    for (name, value) in yaml::entries(with) {
        let filled = yaml::scalar(value).and_then(|text| expr::fill(&text, scope).ok());
        match filled {
            Some(text) => drop(values.insert(name, text)),
            None => drop(values.remove(&name)),
        }
    }
    values
}

fn name(step: &Yaml, scope: &Scope) -> Option<String> {
    let name = yaml::text(step, "name")?;
    let filled = expr::fill(&name, scope).unwrap_or(name);
    Some(one_line_name(&script::in_script(&filled)))
}

fn one_line_name(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn label(step: &Yaml, scope: &Scope) -> String {
    name(step, scope)
        .or_else(|| {
            let uses = yaml::text(step, "uses")?;
            Some(uses.split('@').next().unwrap_or_default().to_owned())
        })
        .unwrap_or_else(|| Step::plain(yaml::text(step, "run").unwrap_or_default()).label())
}

fn one_system(text: &str) -> Option<(System, bool)> {
    let text = text
        .trim()
        .trim_start_matches("${{")
        .trim_end_matches("}}")
        .trim();
    let (wanted, rest) = text
        .strip_prefix("runner.os")
        .map(str::trim_start)
        .and_then(|rest| {
            rest.strip_prefix("==")
                .map(|rest| (true, rest))
                .or_else(|| rest.strip_prefix("!=").map(|rest| (false, rest)))
        })?;
    let system = match rest.trim().trim_matches('\'').to_ascii_lowercase().as_str() {
        "linux" => System::Linux,
        "macos" => System::Macos,
        "windows" => System::Windows,
        _ => return None,
    };
    Some((system, wanted))
}

fn judge(steps: Option<&Yaml>, scope: &Scope, built: &mut Built) {
    let truth = |text: &str| expr::condition(text, scope);
    let mut named: Vec<(String, String)> = Vec::new();
    for step in yaml::steps(steps) {
        let mut verdicts = verdict::decided_by(step, truth);
        verdicts.extend(verdict::tries_again(step, &named));
        for verdict in verdicts {
            match verdict {
                Verdict::AllMustPass => {
                    for kept in &mut built.steps {
                        kept.may_fail = false;
                    }
                }
                Verdict::MustPass(id) => {
                    let of_the_id = |kept: &&mut Step| kept.id.as_deref() == Some(id.as_str());
                    for kept in built.steps.iter_mut().filter(of_the_id) {
                        kept.may_fail = false;
                    }
                }
                Verdict::Unclear(id) => {
                    let is_kept =
                        |kept: &Step| id == "*" || kept.id.as_deref() == Some(id.as_str());
                    if built.steps.iter().any(is_kept) {
                        built.unchecked = Some(format!(
                            "a step that is left out fails the job after looking at what `{id}` found"
                        ));
                    }
                }
            }
        }
        if let (Some(id), Some(run)) = (yaml::text(step, "id"), yaml::text(step, "run")) {
            named.push((id, run));
        }
    }
}

fn toolchain_set_by(step: &Step, env: &Environment, root: &Root) -> Option<String> {
    if !step.run.contains("rustup") {
        return None;
    }
    let values = env
        .known
        .iter()
        .chain(&step.env)
        .map(|(name, value)| (name.clone(), vec![value.clone()]))
        .collect();
    let names_its_own = ["rust-toolchain", "rust-toolchain.toml"]
        .iter()
        .any(|file| root.join(file).exists());
    let set = |words: &Vec<String>| {
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let name = match words.as_slice() {
            ["rustup", "default", name] if !names_its_own => name,
            ["rustup", "override", "set", name] => name,
            _ => return None,
        };
        let is_plain = |c: char| c.is_ascii_alphanumeric() || "-._".contains(c);
        (!name.starts_with('-') && name.chars().all(is_plain)).then(|| (*name).to_owned())
    };
    let found = shell::commands(&step.run);
    let mut set = found
        .iter()
        .flat_map(|command| filled(&command.words, &values))
        .filter_map(|words| set(&words));
    set.next_back()
}

fn blocked(step: &Step, env: &Environment, root: &Root) -> Option<String> {
    if let Some((_, why)) = env
        .missing
        .iter()
        .find(|(name, _)| step.uses(name) && !step.env.contains_key(*name))
    {
        return Some(why.clone());
    }
    let mut values: Values = env.known.clone();
    values.retain(|name, _| name.starts_with("UV_"));
    values.extend(step.env.clone());
    let project = Project::at(root, step.dir.as_deref()).with_values(&values);
    let why = if step.lang == Lang::Python {
        risk::risk_of_code(&step.run, &project)
    } else {
        risk::risk_in(&step.run, &project)
    };
    why.or_else(|| {
        script::host_variable(step)
            .map(|name| format!("reads ${name}, which only the hosted runner sets"))
    })
}

fn is_name(name: &str) -> bool {
    !name.starts_with(|c: char| c.is_ascii_digit())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn environment(step: &Yaml, place: &Place<'_>) -> Result<(Values, Scope), String> {
    if let Some(why) = place.refused {
        return Err(why.to_owned());
    }
    let mut scope = place.scope.clone();
    let mut env = place.given.clone();
    for (name, value) in yaml::entries(step.get("env")) {
        let Some(text) = yaml::scalar(value).filter(|_| is_name(&name)) else {
            continue;
        };
        let text = expr::fill(&text, &scope).map_err(|expression| unknown(&expression))?;
        drop(scope.env.insert(name.clone(), text.clone()));
        drop(env.insert(name, text));
    }
    Ok((env, scope))
}

fn may_fail(step: &Yaml, place: &Place<'_>) -> bool {
    place.may_fail
        || step
            .get("continue-on-error")
            .and_then(yaml::scalar)
            .is_some_and(|text| expr::condition(&text, place.scope) == Some(true))
}

fn is_expanded(run: &str) -> bool {
    let mut quote = None;
    let mut chars = run.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some('\''), script::OPEN) => return false,
            (Some(open), _) if c == open => quote = None,
            (None, '\'' | '"') => quote = Some(c),
            (None | Some('"'), '\\') => _ = chars.next(),
            _ => {}
        }
    }
    !run.contains("<<'") && !run.contains("<<\"") && !run.contains("<<-'")
}

fn command(run: &str, step: &Yaml, place: &Place<'_>) -> Result<Step, String> {
    let (env, scope) = environment(step, place)?;
    let mut found = Step {
        run: String::new(),
        id: yaml::text(step, "id"),
        may_fail: may_fail(step, place),
        env,
        ..Step::default()
    };
    let run = expr::fill(run, &scope).map_err(|expression| unknown(&expression))?;
    let shell = yaml::text(step, "shell")
        .or_else(|| place.shell.map(str::to_owned))
        .map(|shell| expr::fill(&shell, &scope).map_err(|expression| unknown(&expression)))
        .transpose()?
        .filter(|shell| !shell.trim().is_empty());
    match shell
        .as_deref()
        .map(|shell| shell.split_whitespace().next().unwrap_or_default())
    {
        Some("bash") => found.lang = Lang::Bash,
        Some("python") => found.lang = Lang::Python,
        Some("pwsh" | "powershell") => found.lang = Lang::Pwsh,
        None if place.system == System::Windows => found.lang = Lang::Pwsh,
        Some("sh") | None => {}
        Some(other) => {
            let whole = shell.as_deref().unwrap_or(other);
            return Err(format!("runs in another shell, `{whole}`"));
        }
    }
    if let Some(shell) = shell.filter(|shell| shell.contains("{0}")) {
        let has = |flag: char, name: &str| {
            shell.split_whitespace().any(|word| {
                word == name
                    || word.starts_with('-') && !word.starts_with("--") && word.contains(flag)
            })
        };
        found.is_loose = !has('e', "errexit");
        found.refuses_unset = has('u', "nounset");
        if found.lang == Lang::Bash && !shell.contains("pipefail") {
            found.lang = Lang::Shell;
        }
    }
    let is_shell = matches!(found.lang, Lang::Shell | Lang::Bash);
    if run.contains(script::OPEN) && !(is_shell && is_expanded(&run)) {
        return Err("uses a path of the runner where the shell does not fill it in".to_owned());
    }
    found.run = if is_shell {
        script::as_one_word(&run)
    } else {
        script::in_script(&run)
    };
    if found.lang == Lang::Pwsh && place.system != System::Windows {
        return Err("runs in PowerShell".to_owned());
    }
    let dir = yaml::text(step, "working-directory").or_else(|| place.dir.map(str::to_owned));
    if let Some(dir) = dir {
        let dir = expr::fill(&dir, &scope).map_err(|expression| unknown(&expression))?;
        let root = script::live("$RASP_ROOT");
        let is_absolute = dir.starts_with(['/', '~', '\\']);
        let dir = dir.strip_prefix(&root).unwrap_or(&dir);
        let dir = dir.trim_start_matches("./").trim_matches('/');
        if is_absolute || dir.contains(script::OPEN) || dir.split('/').any(|part| part == "..") {
            return Err(format!(
                "runs outside the project, in {}",
                script::in_script(dir)
            ));
        }
        found.dir = (!dir.is_empty() && dir != ".").then(|| dir.to_owned());
    }
    Ok(found)
}

fn outside(services: &[String], job: &Yaml, scope: &Scope) -> Option<String> {
    if !services.is_empty() {
        return Some(format!("needs the services {}", services.join(", ")));
    }
    let may_fail = job
        .get("continue-on-error")
        .and_then(yaml::scalar)
        .and_then(|text| expr::condition(&text, scope));
    (may_fail == Some(true)).then(|| "it is allowed to fail".to_owned())
}

fn system(runs_on: Option<&Yaml>, scope: &Scope) -> System {
    let labels = match runs_on {
        Some(Yaml::Mapping(_)) => yaml::strings(runs_on.and_then(|on| on.get("labels"))),
        other => yaml::strings(other),
    };
    let labels: Vec<String> = labels
        .iter()
        .map(|label| {
            expr::fill(label, scope)
                .unwrap_or_default()
                .to_ascii_lowercase()
        })
        .collect();
    let has = |part: &str| labels.iter().any(|label| label.contains(part));
    if has("windows") {
        System::Windows
    } else if has("macos") {
        System::Macos
    } else {
        System::Linux
    }
}

fn flatten(prefix: &str, value: &Yaml, into: &mut Values) {
    if let Some(text) = yaml::scalar(value) {
        drop(into.insert(prefix.to_owned(), text));
    }
    for (key, value) in yaml::entries(Some(value)) {
        flatten(&format!("{prefix}.{key}"), value, into);
    }
}

fn combination(value: &Yaml) -> Values {
    let mut values = Values::new();
    for (key, value) in yaml::entries(Some(value)) {
        flatten(&key, value, &mut values);
    }
    values
}

fn legs(strategy: Option<&Yaml>) -> Option<Vec<Values>> {
    let Some(matrix) = strategy.and_then(|strategy| strategy.get("matrix")) else {
        return Some(vec![Values::new()]);
    };
    if yaml::scalar(matrix).is_some() {
        return None;
    }
    let mut legs = vec![Values::new()];
    let mut originals = BTreeSet::new();
    let mut has_dimension = false;
    for (key, values) in yaml::entries(Some(matrix)) {
        if key == "include" || key == "exclude" {
            _ = values.as_sequence()?;
            continue;
        }
        let values = values.as_sequence()?;
        has_dimension = true;
        let mut next = Vec::new();
        for leg in &legs {
            for value in values {
                let mut leg = leg.clone();
                flatten(&key, value, &mut leg);
                next.push(leg);
            }
        }
        if next.len() > MOST_COMBINATIONS {
            return None;
        }
        legs = next;
        _ = originals.insert(key);
    }
    let excluded: Vec<Values> = matrix
        .get("exclude")
        .and_then(Yaml::as_sequence)
        .into_iter()
        .flatten()
        .map(combination)
        .collect();
    legs.retain(|leg| {
        !excluded
            .iter()
            .any(|rule| rule.iter().all(|(key, value)| leg.get(key) == Some(value)))
    });
    if !has_dimension {
        legs.clear();
    }
    let crossed = legs.len();
    let original = legs.clone();
    for extra in matrix
        .get("include")
        .and_then(Yaml::as_sequence)
        .into_iter()
        .flatten()
    {
        let extra = combination(extra);
        let is_dimension =
            |key: &str| originals.contains(key.split('.').next().unwrap_or_default());
        let mut joined = false;
        for (leg, original) in legs.iter_mut().zip(&original).take(crossed) {
            let fits = extra
                .iter()
                .filter(|(key, _)| is_dimension(key))
                .all(|(key, value)| original.get(key) == Some(value));
            if fits {
                leg.extend(extra.clone());
                joined = true;
            }
        }
        if !joined {
            legs.push(extra);
        }
    }
    Some(legs)
}

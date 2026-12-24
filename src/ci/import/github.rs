use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::Result;
use serde_yaml_ng::Value as Yaml;

use super::actions::{self, Action};
use super::expr::{self, Scope, Values};
use super::script::{self, Step, System};
use super::{Found, Job, commands, slug, yaml};

const DIR: &str = ".github/workflows";
const MOST_LEGS: usize = 8;
const MOST_COMBINATIONS: usize = 256;
const DEEPEST: usize = 4;

pub(super) fn find(root: &Path) -> Result<Found> {
    let mut found = Found::default();
    let mut files: Vec<String> = std::fs::read_dir(root.join(DIR)).map_or_default(|entries| {
        entries
            .filter_map(Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| {
                Path::new(name)
                    .extension()
                    .is_some_and(|ext| ext == "yml" || ext == "yaml")
            })
            .collect()
    });
    files.sort_unstable();
    let repository = repository(root);
    for name in files {
        let file = format!("{DIR}/{name}");
        let Some(text) = yaml::read(root, &file)? else {
            continue;
        };
        let workflow = yaml::parse(&text, &file)?;
        if let Some(why) = not_ci(&workflow) {
            if !why.is_empty() {
                found.leave_out(&file, "", why);
            }
            continue;
        }
        found.files.push(file.clone());
        let mut reader = Reader {
            root,
            file,
            workflow: &workflow,
            repository: repository.clone(),
            inputs: Values::new(),
            prefix: String::new(),
            depth: 0,
            found: &mut found,
        };
        reader.jobs()?;
    }
    Ok(found)
}

fn repository(root: &Path) -> Option<String> {
    let url = crate::hooks::git::config(root, "remote.origin.url")?;
    crate::ci::repository_of(&url).map(|(_, name)| name)
}

fn not_ci(workflow: &Yaml) -> Option<String> {
    let on = workflow.get("on").or_else(|| workflow.get(Yaml::Bool(true)));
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
            settings.get("tags").is_some() && settings.get("branches").is_none()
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
        .map(|(name, _)| if name == "push" { "a pushed tag" } else { name.as_str() })
        .collect();
    Some(format!(
        "runs on {}, not on a push or a pull request",
        names.join(", ")
    ))
}

struct Reader<'a> {
    root: &'a Path,
    file: String,
    workflow: &'a Yaml,
    repository: Option<String>,
    inputs: Values,
    prefix: String,
    depth: usize,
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
            let Some(text) = yaml::scalar(value) else {
                continue;
            };
            _ = self.known.remove(&name);
            _ = self.live.remove(&name);
            _ = self.missing.remove(&name);
            match expr::fill(&text, scope) {
                Ok(text) => {
                    _ = scope.env.insert(name.clone(), text.clone());
                    if text.contains(script::OPEN) {
                        _ = self.live.insert(name, text);
                    } else {
                        _ = self.known.insert(name, text);
                    }
                }
                Err(expression) => {
                    _ = scope.env.remove(&name);
                    _ = self.missing.insert(name, unknown(&expression));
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
}

struct Place<'a> {
    job: &'a str,
    env: &'a Environment,
    shell: Option<String>,
    dir: Option<String>,
    system: System,
    depth: usize,
}

impl Reader<'_> {
    fn jobs(&mut self) -> Result<()> {
        let workflow = self.workflow;
        for (id, job) in yaml::entries(workflow.get("jobs")) {
            self.job(&id, job)?;
        }
        Ok(())
    }

    fn scope(&self) -> Scope {
        Scope {
            repository: self.repository.clone(),
            inputs: self.inputs.clone(),
            ..Scope::default()
        }
    }

    fn refuse_job(&self, id: &str, job: &Yaml) -> Option<String> {
        if let Some(place) = job.get("environment") {
            let name = yaml::scalar(place)
                .or_else(|| yaml::text(place, "name"))
                .unwrap_or_else(|| "an environment".to_owned());
            return Some(format!("deploys to {name}"));
        }
        let is_deploy = |text: &str| {
            text.to_ascii_lowercase()
                .split(|c: char| !c.is_ascii_alphanumeric())
                .any(|word| matches!(word, "deploy" | "publish" | "deployment"))
        };
        is_deploy(id).then(|| "publishes or deploys, going by its name".to_owned())
    }

    fn job(&mut self, id: &str, job: &Yaml) -> Result<()> {
        let shown = format!("{}{id}", self.prefix);
        if let Some(why) = self.refuse_job(id, job) {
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
        let mut built: Vec<(Values, System, Job)> = Vec::new();
        let mut undecided = None;
        for leg in &legs {
            let mut scope = self.scope();
            scope.matrix.clone_from(leg);
            if let Some(text) = job.get("if").and_then(yaml::scalar) {
                match expr::condition(&text, &scope) {
                    Some(true) => {}
                    Some(false) => continue,
                    None => {
                        undecided = Some(text);
                        continue;
                    }
                }
            }
            let system = system(job.get("runs-on"), &scope);
            let mut leg_job = self.leg(&shown, job, &mut scope, system)?;
            leg_job.outside = outside(&services, job, &scope);
            built.push((leg.clone(), system, leg_job));
        }
        if built.is_empty() {
            if let Some(text) = undecided {
                let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
                self.found
                    .leave_out(&shown, "", format!("runs only if `{text}`"));
            }
            return Ok(());
        }
        self.keep(&shown, id, job, built);
        Ok(())
    }

    fn keep(&mut self, shown: &str, id: &str, job: &Yaml, built: Vec<(Values, System, Job)>) {
        let total = built.len();
        let home = [System::Linux, System::Macos, System::Windows]
            .into_iter()
            .find(|wanted| built.iter().any(|(_, system, _)| system == wanted))
            .unwrap_or(System::Linux);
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
        let mut kept: Vec<(Values, Job)> = Vec::new();
        for (leg, system, candidate) in built {
            let is_new = !kept.iter().any(|(_, other)| {
                other.steps == candidate.steps
                    && other.env == candidate.env
                    && other.installs == candidate.installs
            });
            if system == home && !candidate.steps.is_empty() && is_new {
                kept.push((leg, candidate));
            }
        }
        if kept.is_empty() {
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
        let varying: Vec<String> = kept.first().map_or_default(|(first, _)| {
            let mut keys: BTreeSet<&String> = kept.iter().flat_map(|(leg, _)| leg.keys()).collect();
            keys.retain(|key| kept.iter().any(|(leg, _)| leg.get(*key) != first.get(*key)));
            keys.into_iter().cloned().collect()
        });
        let needs: Vec<String> = yaml::strings(job.get("needs"))
            .into_iter()
            .map(|need| format!("{}#{}{need}", self.file, self.prefix))
            .collect();
        for (leg, mut candidate) in kept {
            let suffix: Vec<&str> = varying
                .iter()
                .filter_map(|key| leg.get(key))
                .map(String::as_str)
                .collect();
            candidate.name = slug(&[&[shown], suffix.as_slice()].concat().join("-"));
            candidate.source = format!("{}#{}{id}", self.file, self.prefix);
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
        env.add(job.get("env"), scope);
        let default = |key: &str| {
            [job, self.workflow].into_iter().find_map(|owner| {
                yaml::text(owner.get("defaults")?.get("run")?, key)
            })
        };
        let place = Place {
            job: shown,
            env: &env,
            shell: default("shell"),
            dir: default("working-directory"),
            system,
            depth: 0,
        };
        let mut built = Built::default();
        self.steps(job.get("steps"), scope, &place, &mut built)?;
        let name = yaml::text(job, "name").and_then(|name| expr::fill(&name, scope).ok());
        Ok(Job {
            description: name.map(|name| script::in_script(&name)).filter(|name| name != shown),
            installs: built.installs,
            steps: built.steps,
            env: env.known,
            outputs: built.outputs,
            uncached: built.loses_outputs,
            ..Job::default()
        })
    }

    fn steps(
        &mut self,
        steps: Option<&Yaml>,
        scope: &Scope,
        place: &Place<'_>,
        built: &mut Built,
    ) -> Result<()> {
        for step in steps.and_then(Yaml::as_sequence).into_iter().flatten() {
            let label = label(step, scope);
            let mut only_on = None;
            if let Some(text) = step.get("if").and_then(yaml::scalar) {
                only_on = one_system(&text);
                match expr::condition(&text, scope) {
                    Some(true) => {}
                    Some(false) => continue,
                    None if only_on.is_some() => {}
                    None => {
                        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
                        self.found
                            .leave_out(place.job, label, format!("runs only if `{text}`"));
                        continue;
                    }
                }
            }
            if let Some(uses) = yaml::text(step, "uses") {
                self.action(&uses, step, &label, scope, place, built)?;
            } else if let Some(run) = yaml::text(step, "run") {
                match command(&run, step, scope, place) {
                    Ok(found) => {
                        let found = Step { only_on, name: name(step, scope), ..found };
                        self.push(found, &label, place, built);
                    }
                    Err(why) => self.found.leave_out(place.job, label, why),
                }
            }
        }
        Ok(())
    }

    fn push(&mut self, step: Step, label: &str, place: &Place<'_>, built: &mut Built) {
        if let Some(why) = blocked(&step, place.env) {
            self.found.leave_out(place.job, label, why);
            return;
        }
        let mut step = step;
        for (name, value) in &place.env.live {
            _ = step
                .env
                .entry(name.clone())
                .or_insert_with(|| value.clone());
        }
        if !built.steps.is_empty() {
            built.steps.push(step);
            return;
        }
        let (installs, left) = commands::split_installs(step);
        for install in installs {
            if !built.installs.contains(&install) {
                built.installs.push(install);
            }
        }
        built.steps.extend(left);
    }

    fn action(
        &mut self,
        uses: &str,
        step: &Yaml,
        label: &str,
        scope: &Scope,
        place: &Place<'_>,
        built: &mut Built,
    ) -> Result<()> {
        let with = |key: &str| {
            actions::with(step, key)
                .and_then(|text| expr::fill(&text, scope).ok())
                .map(|text| script::in_script(&text))
        };
        if uses.starts_with("./") {
            return self.composite(uses, step, label, scope, place, built);
        }
        if uses.starts_with("actions/upload-artifact@") {
            self.artifact(with("path"), built);
        }
        match actions::of(uses, &with) {
            Action::Skip => {}
            Action::Tool(tool, version) => {
                let version = version
                    .filter(|version| !version.is_empty())
                    .map_or_default(|version| format!(" (hosted CI sets up {})", one_line(&version)));
                self.found
                    .note(format!("uses the {tool} installed on your machine{version}"));
            }
            Action::Run(steps) => {
                for found in steps {
                    let found = Step {
                        name: name(step, scope),
                        dir: found.dir.or_else(|| place.dir.clone()),
                        ..found
                    };
                    self.push(found, label, place, built);
                }
            }
            Action::Refuse(why) => self.found.leave_out(place.job, label, why),
            Action::Unknown => self.found.leave_out(
                place.job,
                label,
                format!("the action {uses} has no local equivalent rasp knows"),
            ),
        }
        Ok(())
    }

    fn artifact(&self, path: Option<String>, built: &mut Built) {
        for line in path.unwrap_or_default().lines().map(str::trim) {
            let relative = line.trim_start_matches("./").trim_end_matches('/');
            if relative.is_empty() || relative.starts_with('!') {
                continue;
            }
            let base = relative.split('*').next().unwrap_or_default().trim_end_matches('/');
            let is_ours = !base.is_empty()
                && !base.starts_with(['/', '~', '$'])
                && !base.contains("..")
                && crate::hooks::git::succeeds(self.root, &["check-ignore", "-q", "--", base]);
            if is_ours {
                let pattern = if line.ends_with('/') {
                    format!("{relative}/**")
                } else {
                    relative.to_owned()
                };
                if !built.outputs.contains(&pattern) {
                    built.outputs.push(pattern);
                }
            } else {
                built.loses_outputs = true;
            }
        }
    }

    fn composite(
        &mut self,
        uses: &str,
        step: &Yaml,
        label: &str,
        scope: &Scope,
        place: &Place<'_>,
        built: &mut Built,
    ) -> Result<()> {
        let dir = uses.trim_start_matches("./").trim_end_matches('/');
        let mut action = None;
        for file in ["action.yml", "action.yaml"] {
            let shown = format!("{dir}/{file}");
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
            self.found.leave_out(
                place.job,
                label,
                format!("the action {uses} is not a list of commands"),
            );
            return Ok(());
        };
        let inputs = action.as_ref().and_then(|action| action.get("inputs"));
        let scope = Scope {
            inputs: given(inputs, step.get("with"), scope),
            ..scope.clone()
        };
        let place = Place {
            shell: None,
            dir: None,
            depth: place.depth + 1,
            ..*place
        };
        self.steps(Some(steps), &scope, &place, built)
    }

    fn reusable(&mut self, shown: &str, uses: &str, job: &Yaml) -> Result<()> {
        let file = uses.strip_prefix("./").filter(|_| self.depth < DEEPEST);
        let text = file.map(|file| yaml::read(self.root, file)).transpose()?.flatten();
        let (Some(file), Some(text)) = (file, text) else {
            self.found
                .leave_out(shown, "", format!("calls the workflow {uses}"));
            return Ok(());
        };
        let workflow = yaml::parse(&text, file)?;
        let call = workflow
            .get("on")
            .and_then(|on| on.get("workflow_call"))
            .and_then(|call| call.get("inputs"));
        let inputs = given(call, job.get("with"), &self.scope());
        let mut reader = Reader {
            root: self.root,
            file: self.file.clone(),
            workflow: &workflow,
            repository: self.repository.clone(),
            inputs,
            prefix: format!("{shown}-"),
            depth: self.depth + 1,
            found: &mut *self.found,
        };
        reader.jobs()
    }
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
            _ = values.insert(name, default);
        }
    }
    for (name, value) in yaml::entries(with) {
        let filled = yaml::scalar(value).and_then(|text| expr::fill(&text, scope).ok());
        match filled {
            Some(text) => _ = values.insert(name, text),
            None => _ = values.remove(&name),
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
        .or_else(|| yaml::text(step, "uses"))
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

fn blocked(step: &Step, env: &Environment) -> Option<String> {
    if let Some((_, why)) = env
        .missing
        .iter()
        .find(|(name, _)| step.uses(name) && !step.env.contains_key(*name))
    {
        return Some(why.clone());
    }
    commands::risk(&step.run).or_else(|| {
        script::host_variable(step).map(|name| format!("reads ${name}, which only the hosted runner sets"))
    })
}

fn command(run: &str, step: &Yaml, scope: &Scope, place: &Place<'_>) -> Result<Step, String> {
    let mut found = Step {
        run: String::new(),
        may_fail: step.get("continue-on-error").and_then(yaml::scalar).as_deref() == Some("true"),
        ..Step::default()
    };
    let mut scope = scope.clone();
    for (name, value) in yaml::entries(step.get("env")) {
        let Some(text) = yaml::scalar(value) else {
            continue;
        };
        let text = expr::fill(&text, &scope).map_err(|expression| unknown(&expression))?;
        _ = scope.env.insert(name.clone(), text.clone());
        _ = found.env.insert(name, text);
    }
    let run = expr::fill(run, &scope).map_err(|expression| unknown(&expression))?;
    found.run = script::in_script(&run);
    let shell = yaml::text(step, "shell").or_else(|| place.shell.clone());
    match shell.as_deref().map(|shell| shell.split_whitespace().next().unwrap_or_default()) {
        Some("bash") => found.pipefail = true,
        Some("sh") => {}
        Some("python") => found.python = true,
        Some("pwsh" | "powershell") => found.pwsh = true,
        None if place.system == System::Windows => found.pwsh = true,
        None => {}
        Some(other) => return Err(format!("runs in the shell {other}")),
    }
    if found.pwsh && place.system != System::Windows {
        return Err("runs in PowerShell".to_owned());
    }
    let dir = yaml::text(step, "working-directory").or_else(|| place.dir.clone());
    if let Some(dir) = dir {
        let dir = expr::fill(&dir, &scope).map_err(|expression| unknown(&expression))?;
        let root = script::live("$RASP_ROOT");
        let dir = dir.strip_prefix(&root).unwrap_or(&dir);
        let dir = dir.trim_start_matches("./").trim_matches('/');
        if dir.contains(script::OPEN) || dir.split('/').any(|part| part == "..") {
            return Err(format!("runs outside the project, in {}", script::in_script(dir)));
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
        .map(|label| expr::fill(label, scope).unwrap_or_default().to_ascii_lowercase())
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
        _ = into.insert(prefix.to_owned(), text);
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
            values.as_sequence()?;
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
    for extra in matrix.get("include").and_then(Yaml::as_sequence).into_iter().flatten() {
        let extra = combination(extra);
        let is_dimension = |key: &str| {
            originals.contains(key.split('.').next().unwrap_or_default())
        };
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

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::Result;
use serde_yaml_ng::{Mapping, Value as Yaml};

use super::lost::Lost;
use super::risk::{self, Project, Root};
use super::script::{self, Lang, Step, System};
use super::{Found, Job, MOST_LEGS, commands, slug, yaml};

const FILE: &str = ".gitlab-ci.yml";
const DEEPEST: usize = 11;
const MOST_TEXT: usize = 100_000;

const KEYWORDS: &[&str] = &[
    "stages",
    "variables",
    "default",
    "include",
    "image",
    "services",
    "before_script",
    "after_script",
    "cache",
    "workflow",
    "spec",
    "types",
];

const SECRETS: &[&str] = &[
    "TOKEN",
    "SECRET",
    "PASSWORD",
    "PASSWD",
    "CREDENTIALS",
    "KEY",
];

pub(super) fn find(root: &Root) -> Result<Found> {
    let mut found = Found::default();
    let Some(text) = yaml::read(root, FILE)? else {
        return Ok(found);
    };
    let mut config = yaml::parse_as_gitlab(&text, FILE)?;
    found.files.push(FILE.to_owned());
    include(root, &mut config, &mut found, 0)?;
    let reader = Reader {
        root,
        config: &config,
    };
    let stages = reader.stages();
    let mut images = BTreeSet::new();
    let mut made: Vec<(usize, Option<Vec<String>>, Takes, Job)> = Vec::new();
    let mut listed: Vec<(String, usize, Option<Vec<String>>)> = Vec::new();
    for (name, given) in yaml::entries(Some(&config)) {
        if name.starts_with('.') || KEYWORDS.contains(&name.as_str()) || !given.is_mapping() {
            continue;
        }
        let job = reader.extended(given, 0);
        let stage = yaml::text(&job, "stage").unwrap_or_else(|| "test".to_owned());
        let stage = stages
            .iter()
            .position(|known| *known == stage)
            .unwrap_or(stages.len());
        let needs = job.get("needs").and_then(plain_list).map(|needs| {
            needs
                .iter()
                .filter_map(|need| yaml::scalar(need).or_else(|| yaml::text(need, "job")))
                .map(|need| format!("{FILE}#{need}"))
                .collect()
        });
        let source = format!("{FILE}#{name}");
        let has_artifacts = reader.inherited(&job, "artifacts").is_some_and(gives);
        if has_artifacts {
            _ = found.gives.insert(source.clone());
        }
        listed.push((source, stage, needs.clone()));
        let takes = takes(&job);
        if let Some(why) = refused(&name, &job) {
            found.leave_out(&name, "", why);
            continue;
        }
        reader.name_what_is_missing(&name, given, &job, &mut found);
        images.extend(
            reader
                .inherited(&job, "image")
                .and_then(|image| yaml::scalar(image).or_else(|| yaml::text(image, "name"))),
        );
        for built in reader.legs(&name, &job, &mut found) {
            made.push((stage, needs.clone(), takes.clone(), built));
        }
    }
    if !images.is_empty() {
        found.note(format!(
            "hosted CI runs its jobs in {}; here they run directly on your machine",
            images.into_iter().collect::<Vec<_>>().join(", ")
        ));
    }
    let givers: Vec<(usize, String)> = listed
        .iter()
        .filter(|(source, ..)| found.gives.contains(source))
        .map(|(source, stage, _)| (*stage, source.clone()))
        .collect();
    let waits_for = |needs: Option<Vec<String>>, stage: usize| {
        needs.unwrap_or_else(|| {
            givers
                .iter()
                .filter(|(other, _)| *other < stage)
                .map(|(_, source)| source.clone())
                .collect()
        })
    };
    found.waits = listed
        .into_iter()
        .map(|(source, stage, needs)| (source, waits_for(needs, stage)))
        .collect();
    found.jobs = made
        .into_iter()
        .map(|(stage, needs, takes, job)| Job {
            takes: match takes {
                Takes::FromEarlierStages => waits_for(None, stage),
                Takes::From(named) => named,
                Takes::Unclear => {
                    let until_here = givers
                        .iter()
                        .filter(|(other, source)| *other <= stage && *source != job.source);
                    until_here.map(|(_, source)| source.clone()).collect()
                }
            },
            needs: waits_for(needs, stage),
            ..job
        })
        .collect();
    Ok(found)
}

fn include(root: &Path, config: &mut Yaml, found: &mut Found, depth: usize) -> Result<()> {
    let listed = match config.get("include") {
        Some(Yaml::Sequence(items)) => items.clone(),
        Some(item) => vec![item.clone()],
        None => return Ok(()),
    };
    let mut base = Yaml::Mapping(Mapping::new());
    for item in listed {
        let local = yaml::scalar(&item)
            .filter(|path| !path.contains("://"))
            .or_else(|| yaml::text(&item, "local"));
        let file = local.map(|path| path.trim_start_matches('/').to_owned());
        let is_followed = depth < DEEPEST && !file.iter().any(|file| file.contains(".."));
        let mut files = Vec::new();
        for file in file.iter().filter(|_| is_followed) {
            for file in matching(root, file) {
                if let Some(text) = yaml::read(root, &file)? {
                    files.push((file, text));
                }
            }
        }
        if files.is_empty() {
            let shown = ["template", "project", "remote", "component", "local"]
                .iter()
                .find_map(|key| yaml::text(&item, key))
                .or_else(|| yaml::scalar(&item))
                .unwrap_or_else(|| "another file".to_owned());
            found.leave_out("include", shown, "is not a file of this project");
            continue;
        }
        for (file, text) in files {
            let mut other = yaml::parse_as_gitlab(&text, &file)?;
            include(root, &mut other, found, depth + 1)?;
            merge(&mut base, &other);
        }
    }
    merge(&mut base, config);
    *config = base;
    Ok(())
}

fn matching(root: &Path, pattern: &str) -> Vec<String> {
    if !pattern.contains('*') {
        return vec![pattern.to_owned()];
    }
    let anywhere = pattern.replace("**.", "**/*.");
    let Ok(glob) = globset::GlobBuilder::new(&anywhere)
        .literal_separator(true)
        .build()
    else {
        return Vec::new();
    };
    let glob = glob.compile_matcher();
    let fixed: Vec<&str> = pattern
        .split('/')
        .take_while(|part| !part.contains('*'))
        .collect();
    let mut walk = rasp_grep::ignore::WalkBuilder::new(root.join(fixed.join("/")));
    _ = walk.hidden(false).sort_by_file_name(Ord::cmp);
    crate::skipped::walked(&walk)
        .into_iter()
        .filter(|entry| entry.path().is_file())
        .filter_map(|entry| {
            let inside = entry.path().strip_prefix(root).ok()?;
            let shown = inside.to_str()?.replace('\\', "/");
            glob.is_match(&shown).then_some(shown)
        })
        .collect()
}

fn is_literal(value: &Yaml) -> bool {
    value.get("expand").and_then(Yaml::as_bool) == Some(false)
}

fn merge(base: &mut Yaml, over: &Yaml) {
    if let (Some(base), Some(over)) = (base.as_mapping_mut(), over.as_mapping()) {
        for (key, value) in over {
            match base.get_mut(key) {
                Some(old) if old.is_mapping() && value.is_mapping() => merge(old, value),
                _ => drop(base.insert(key.clone(), value.clone())),
            }
        }
    }
}

const NOT_QUOTED: &str = "is a YAML mapping, not a command; quote it";

struct Variables {
    values: BTreeMap<String, String>,
    literal: BTreeSet<String>,
}

const BY_HAND: &str = "runs only when someone starts it";

fn refused(name: &str, job: &Yaml) -> Option<String> {
    if job.get("trigger").is_some() {
        return Some("starts another pipeline".to_owned());
    }
    if let Some(environment) = job.get("environment") {
        let place = yaml::scalar(environment)
            .or_else(|| yaml::text(environment, "name"))
            .unwrap_or_else(|| "an environment".to_owned());
        return Some(format!("deploys to {place}"));
    }
    if risk::is_release(name)
        || name == "pages"
        || job.get("release").is_some()
        || job.get("pages").is_some()
    {
        return Some("publishes or deploys, going by its name".to_owned());
    }
    match yaml::text(job, "when").as_deref() {
        Some("manual") => return Some(BY_HAND.to_owned()),
        Some("on_failure") => return Some("runs only after another job failed".to_owned()),
        Some("delayed") => return Some("runs only after a delay".to_owned()),
        _ => {}
    }
    if yaml::text(job, "stage").is_some_and(|stage| risk::is_release(&stage)) {
        return Some("publishes or deploys, going by its stage".to_owned());
    }
    rules(job).or_else(|| only(job)).or_else(|| except(job))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Holds {
    Yes,
    No,
    Unknown,
}

fn holds(condition: &str) -> Holds {
    if condition.contains("&&") || condition.contains("||") {
        return combined(condition);
    }
    let other_events = ["schedule", "web", "api", "trigger", "pipeline", "chat"];
    let names_other_event = other_events.iter().any(|event| {
        condition.contains(&format!("\"{event}\"")) || condition.contains(&format!("'{event}'"))
    });
    let is_negated = condition.contains("!=") || condition.contains("== null");
    if condition.contains("CI_COMMIT_TAG") || names_other_event {
        return if is_negated { Holds::Yes } else { Holds::No };
    }
    let compares_a_branch = condition.contains("CI_COMMIT_BRANCH")
        || condition.contains("CI_COMMIT_REF")
        || condition.contains("CI_MERGE_REQUEST_");
    if compares_a_branch && (condition.contains("==") || condition.contains("=~")) {
        return Holds::Unknown;
    }
    let foreign = condition
        .split('$')
        .skip(1)
        .any(|rest| !rest.trim_start_matches('{').starts_with("CI_"));
    if foreign { Holds::Unknown } else { Holds::Yes }
}

#[derive(Clone, Debug)]
enum Takes {
    FromEarlierStages,
    From(Vec<String>),
    Unclear,
}

fn plain_list(value: &Yaml) -> Option<&Vec<Yaml>> {
    let is_plain = |value: &Yaml| !matches!(value, Yaml::Tagged(_) | Yaml::Sequence(_));
    match value {
        Yaml::Sequence(listed) => Some(listed).filter(|listed| listed.iter().all(is_plain)),
        _ => None,
    }
}

fn takes(job: &Yaml) -> Takes {
    let named = |need: &Yaml| yaml::scalar(need).or_else(|| yaml::text(need, "job"));
    let has_files = |need: &&Yaml| need.get("artifacts").and_then(Yaml::as_bool) != Some(false);
    let Some(given) = ["dependencies", "needs"]
        .iter()
        .find_map(|key| job.get(*key))
    else {
        return Takes::FromEarlierStages;
    };
    let Some(listed) = plain_list(given) else {
        return Takes::Unclear;
    };
    let taken = listed.iter().filter(has_files).filter_map(named);
    Takes::From(taken.map(|need| format!("{FILE}#{need}")).collect())
}

fn gives(artifacts: &Yaml) -> bool {
    matches!(artifacts, Yaml::Tagged(_))
        || ["paths", "untracked"].iter().any(|key| {
            let value = artifacts.get(*key);
            value.is_some_and(|value| value.as_bool() != Some(false))
        })
}

fn split(
    variables: Variables,
    lines: &[Option<String>],
) -> (BTreeMap<String, String>, BTreeMap<String, String>) {
    let mut env = BTreeMap::new();
    let mut looked_up = BTreeMap::new();
    let is_for_the_runner = |name: &str| {
        ["GIT_", "FF_", "DOCKER_"]
            .iter()
            .any(|part| name.starts_with(part))
    };
    for (name, value) in variables.values {
        let is_read = || {
            lines
                .iter()
                .flatten()
                .any(|line| script::mentions(line, &name))
        };
        if is_for_the_runner(&name) && !is_read() {
            continue;
        }
        if value.contains('$') && !variables.literal.contains(&name) {
            drop(looked_up.insert(name, lively(&value)));
        } else {
            drop(env.insert(name, value));
        }
    }
    (env, looked_up)
}

fn unset(variables: &mut BTreeMap<String, String>) -> BTreeMap<String, String> {
    let mut found: BTreeMap<String, String> = BTreeMap::new();
    loop {
        let missing: Vec<(String, String)> = variables
            .iter()
            .filter_map(|(name, value)| {
                let step = Step {
                    env: BTreeMap::from([(name.clone(), value.clone())]),
                    ..Step::default()
                };
                let host = script::host_variable(&step).or_else(|| {
                    let other = found.iter().find(|(other, _)| step.uses(other))?;
                    Some(other.1.clone())
                })?;
                Some((name.clone(), host))
            })
            .collect();
        if missing.is_empty() {
            return found;
        }
        for (name, host) in missing {
            drop(variables.remove(&name));
            drop(found.insert(name, host));
        }
    }
}

fn combined(condition: &str) -> Holds {
    if condition.contains('(') {
        return Holds::Unknown;
    }
    let all = |part: &str| {
        let found: Vec<Holds> = part.split("&&").map(holds).collect();
        if found.contains(&Holds::No) {
            Holds::No
        } else if found.contains(&Holds::Unknown) {
            Holds::Unknown
        } else {
            Holds::Yes
        }
    };
    let found: Vec<Holds> = condition.split("||").map(all).collect();
    if found.contains(&Holds::Yes) {
        Holds::Yes
    } else if found.contains(&Holds::Unknown) {
        Holds::Unknown
    } else {
        Holds::No
    }
}

fn rules(job: &Yaml) -> Option<String> {
    let rules = job.get("rules")?.as_sequence()?;
    let mut unknown = None;
    let mut manual = false;
    for rule in rules {
        let condition = yaml::text(rule, "if");
        let when = yaml::text(rule, "when").unwrap_or_else(|| "on_success".to_owned());
        match (
            condition.as_deref().map_or(Holds::Yes, holds),
            when.as_str(),
        ) {
            (Holds::Yes, "never") if condition.is_none() => {
                if rule.get("changes").is_none() && rule.get("exists").is_none() {
                    break;
                }
            }
            (Holds::No, _) | (_, "never" | "on_failure" | "delayed") => {}
            (_, "manual") => manual = true,
            (Holds::Yes, _) => return None,
            (Holds::Unknown, _) => unknown = condition,
        }
    }
    Some(match unknown {
        Some(condition) => format!("runs only if `{condition}`"),
        None if manual => BY_HAND.to_owned(),
        None => "runs on tags, schedules or by hand, not on a push or a merge request".to_owned(),
    })
}

fn sets_variables(rules: Option<&Yaml>) -> bool {
    rules
        .and_then(Yaml::as_sequence)
        .into_iter()
        .flatten()
        .any(|rule| {
            let condition = yaml::text(rule, "if");
            condition.as_deref().map_or(Holds::Yes, holds) != Holds::No
                && !yaml::entries(rule.get("variables")).is_empty()
        })
}

fn only(job: &Yaml) -> Option<String> {
    let only = job.get("only")?;
    let refs = match only {
        Yaml::Mapping(_) => yaml::strings(only.get("refs")),
        other => yaml::strings(Some(other)),
    };
    let here = [
        "branches",
        "merge_requests",
        "pushes",
        "external",
        "external_pull_requests",
    ];
    (!refs.is_empty() && !refs.iter().any(|name| here.contains(&name.as_str())))
        .then(|| format!("runs only on {}", refs.join(", ")))
}

fn except(job: &Yaml) -> Option<String> {
    let except = job.get("except")?;
    let refs = match except {
        Yaml::Mapping(_) => yaml::strings(except.get("refs")),
        other => yaml::strings(Some(other)),
    };
    let has = |name: &str| refs.iter().any(|known| known == name);
    let is_never_here = has("branches") && (has("merge_requests") || job.get("only").is_none());
    is_never_here.then(|| format!("does not run on {}", refs.join(", ")))
}

fn inherits(job: &Yaml, what: &str) -> bool {
    job.get("inherit")
        .and_then(|inherit| inherit.get(what))
        .and_then(yaml::scalar)
        .as_deref()
        != Some("false")
}

struct Reader<'a> {
    root: &'a Root,
    config: &'a Yaml,
}

impl Reader<'_> {
    fn stages(&self) -> Vec<String> {
        let mut stages = vec![".pre".to_owned()];
        let named = yaml::strings(self.config.get("stages"));
        if named.is_empty() {
            stages.extend(["build", "test", "deploy"].map(str::to_owned));
        } else {
            stages.extend(named);
        }
        stages
    }

    fn extended(&self, job: &Yaml, depth: usize) -> Yaml {
        let mut whole = Yaml::Mapping(Mapping::new());
        if depth < DEEPEST {
            for parent in yaml::strings(job.get("extends")) {
                if let Some(parent) = self.config.get(parent.as_str()) {
                    merge(&mut whole, &self.extended(parent, depth + 1));
                }
            }
        }
        merge(&mut whole, job);
        whole
    }

    fn unknown_parents(&self, job: &Yaml, depth: usize) -> Vec<String> {
        if depth >= DEEPEST {
            return Vec::new();
        }
        yaml::strings(job.get("extends"))
            .into_iter()
            .flat_map(|name| {
                self.config.get(name.as_str()).map_or_else(
                    || vec![name.clone()],
                    |parent| self.unknown_parents(parent, depth + 1),
                )
            })
            .collect()
    }

    fn referred(&self, keys: &[String]) -> Option<&Yaml> {
        let mut target = Some(self.config);
        for key in keys {
            target = target.and_then(|value| value.get(key.as_str()));
        }
        target
    }

    fn unknown_references(&self, value: Option<&Yaml>, depth: usize) -> Vec<String> {
        match value {
            Some(Yaml::Sequence(items)) => items
                .iter()
                .flat_map(|item| self.unknown_references(Some(item), depth))
                .collect(),
            Some(Yaml::Tagged(tagged)) if tagged.tag == "reference" && depth < DEEPEST => {
                let keys = yaml::strings(Some(&tagged.value));
                self.referred(&keys).map_or_else(
                    || vec![keys.join(", ")],
                    |target| self.unknown_references(Some(target), depth + 1),
                )
            }
            _ => Vec::new(),
        }
    }

    fn name_what_is_missing(&self, name: &str, given: &Yaml, job: &Yaml, found: &mut Found) {
        const ELSEWHERE: &str = "is not in a file of this project";
        for parent in self.unknown_parents(given, 0) {
            found.leave_out(name, format!("extends {parent}"), ELSEWHERE);
        }
        for script in [self.inherited(job, "before_script"), job.get("script")] {
            for keys in self.unknown_references(script, 0) {
                found.leave_out(name, format!("!reference [{keys}]"), ELSEWHERE);
            }
        }
        if sets_variables(job.get("rules")) {
            found.note(format!(
                "{name} runs here without the variables that its rules set on hosted CI"
            ));
        }
        let workflow = self.config.get("workflow");
        if sets_variables(workflow.and_then(|workflow| workflow.get("rules"))) {
            found.note(
                "the variables that the rules of the workflow set on hosted CI are not set here",
            );
        }
    }

    fn lines(&self, value: Option<&Yaml>, depth: usize) -> Vec<Option<String>> {
        match value {
            Some(Yaml::Sequence(items)) => items
                .iter()
                .flat_map(|item| self.lines(Some(item), depth))
                .collect(),
            Some(Yaml::Tagged(tagged)) if tagged.tag == "reference" && depth < DEEPEST => {
                let keys = yaml::strings(Some(&tagged.value));
                self.lines(self.referred(&keys), depth + 1)
            }
            Some(other) => vec![yaml::scalar(other)],
            None => Vec::new(),
        }
    }

    fn inherited<'a>(&'a self, job: &'a Yaml, key: &str) -> Option<&'a Yaml> {
        if !inherits(job, "default") {
            return job.get(key);
        }
        job.get(key)
            .or_else(|| {
                self.config
                    .get("default")
                    .and_then(|default| default.get(key))
            })
            .or_else(|| self.config.get(key))
    }

    fn variables(&self, job: &Yaml, leg: &BTreeMap<String, String>) -> Option<Variables> {
        let mut variables = BTreeMap::new();
        let mut literal = BTreeSet::new();
        let global = inherits(job, "variables").then_some(self.config);
        for owner in global.into_iter().chain([job]) {
            for (name, value) in yaml::entries(owner.get("variables")) {
                if let Some(text) = yaml::scalar(value).or_else(|| yaml::text(value, "value")) {
                    if is_literal(value) {
                        _ = literal.insert(name.clone());
                    } else {
                        _ = literal.remove(&name);
                    }
                    drop(variables.insert(name, text));
                }
            }
        }
        variables.extend(leg.clone());
        for _ in 0..DEEPEST {
            let known = variables.clone();
            let expanded = variables
                .iter_mut()
                .filter(|(name, _)| !literal.contains(*name));
            for (_, value) in expanded {
                for (name, replacement) in &known {
                    if !literal.contains(name)
                        && script::mentions(value, name)
                        && !script::mentions(replacement, name)
                    {
                        *value = filled(value, name, replacement);
                    }
                }
                if value.len() > MOST_TEXT {
                    return None;
                }
            }
        }
        Some(Variables {
            values: variables,
            literal,
        })
    }

    fn legs(&self, name: &str, job: &Yaml, found: &mut Found) -> Vec<Job> {
        let matrix = job
            .get("parallel")
            .and_then(|parallel| parallel.get("matrix"))
            .and_then(Yaml::as_sequence);
        let total = matrix.map_or(1, |matrix| {
            matrix.iter().map(size).fold(0, usize::saturating_add)
        });
        let most = if total > MOST_LEGS { 1 } else { MOST_LEGS };
        let legs: Vec<BTreeMap<String, String>> = matrix.map_or_else(
            || vec![BTreeMap::new()],
            |matrix| {
                let all = matrix.iter().flat_map(|group| crossed(group, most));
                all.take(most).collect()
            },
        );
        if total > MOST_LEGS {
            found.leave_out(
                name,
                "",
                format!(
                    "{} of its {total} matrix runs, only the first is imported",
                    total - 1
                ),
            );
        }
        let services: Vec<String> = self
            .inherited(job, "services")
            .and_then(Yaml::as_sequence)
            .into_iter()
            .flatten()
            .filter_map(|service| yaml::scalar(service).or_else(|| yaml::text(service, "name")))
            .collect();
        let has_several = legs.len() > 1;
        let mut jobs = Vec::new();
        for leg in legs {
            let Some(mut built) = self.job(name, job, &leg, found) else {
                continue;
            };
            if has_several {
                let suffix: Vec<&str> = leg.values().map(String::as_str).collect();
                built.name = slug(&format!("{name}-{}", suffix.join("-")));
            }
            built.outside = outside(job, &services, &yaml::strings(self.inherited(job, "tags")))
                .or(built.outside);
            jobs.push(built);
        }
        jobs
    }

    fn job(
        &self,
        name: &str,
        job: &Yaml,
        leg: &BTreeMap<String, String>,
        found: &mut Found,
    ) -> Option<Job> {
        let Some(variables) = self.variables(job, leg) else {
            found.leave_out(name, "", "its variables grow too large".to_owned());
            return None;
        };
        let mut lines = self.lines(self.inherited(job, "before_script"), 0);
        lines.extend(self.lines(job.get("script"), 0));
        let (env, mut looked_up) = split(variables, &lines);
        let unset = unset(&mut looked_up);
        let mut kept: Vec<String> = Vec::new();
        let mut lost = Lost::default();
        let mut outside = None;
        let mut values = env.clone();
        values.extend(looked_up.clone());
        let project = Project::at(self.root, None).with_values(&values);
        let whole: Vec<&str> = lines.iter().flatten().map(String::as_str).collect();
        let is_safe = risk::risk_in(&whole.join("\n"), &project).is_none();
        for line in lines {
            let Some(line) = line else {
                found.leave_out(name, "a line of its script", NOT_QUOTED);
                continue;
            };
            let step = Step {
                env: looked_up.clone(),
                ..Step::plain(line.trim_end())
            };
            let of_the_runner = |step: &Step| {
                unset
                    .iter()
                    .find(|(name, _)| step.uses(name))
                    .map(|(_, host)| host.clone())
            };
            let judged = || {
                let so_far = format!("{}\n{}", kept.join("\n"), step.run);
                risk::risk_in(&so_far, &project)
            };
            let why = (!is_safe)
                .then(judged)
                .flatten()
                .or_else(|| {
                    of_the_runner(&step)
                        .or_else(|| script::host_variable(&step))
                        .map(|name| format!("reads ${name}, which only the hosted runner sets"))
                })
                .or_else(|| {
                    secret(&step.run, |name| {
                        env.contains_key(name) || looked_up.contains_key(name)
                    })
                    .map(|name| format!("needs the secret {name}"))
                });
            if let Some(why) = why {
                lost.add(&step.label(), &step.run, &why, self.root);
                found.leave_out(name, step.label(), why);
            } else if !step.run.trim().is_empty() {
                outside = outside.or_else(|| lost.needed_by(&step, self.root));
                lost.ran(&step.run);
                kept.push(step.run);
            }
        }
        if !self
            .lines(self.inherited(job, "after_script"), 0)
            .is_empty()
        {
            found.leave_out(name, "after_script", "cleans up after the hosted run");
        }
        let (installs, step) = commands::split_installs(Step::plain(kept.join("\n")));
        let Some(step) = step.filter(|step| {
            let is_empty = found.has_left_out(name) && commands::only_prepares(&step.run);
            !step.run.trim().is_empty() && !is_empty
        }) else {
            found.leave_out(
                name,
                "",
                "has no command to run on this machine but installs",
            );
            return None;
        };
        let reports = job.get("artifacts").and_then(|made| made.get("reports"));
        if reports.is_some_and(|reports| reports.get("dotenv").is_some()) {
            found.leave_out(
                name,
                "artifacts:reports:dotenv",
                "hands variables to later jobs; rasp does not",
            );
        }
        let (outputs, loses_outputs) = self.artifacts(job);
        Some(Job {
            source: format!("{FILE}#{name}"),
            name: slug(name),
            installs,
            steps: vec![Step {
                name: Some(name.to_owned()),
                lang: Lang::Bash,
                env: looked_up,
                ..step
            }],
            env,
            outputs,
            uncached: loses_outputs || outside.is_some(),
            outside,
            ..Job::default()
        })
    }

    fn artifacts(&self, job: &Yaml) -> (Vec<String>, bool) {
        let paths = yaml::strings(
            job.get("artifacts")
                .and_then(|artifacts| artifacts.get("paths")),
        );
        super::outputs(self.root, paths.iter().map(String::as_str))
    }
}

fn outside(job: &Yaml, services: &[String], tags: &[String]) -> Option<String> {
    if !services.is_empty() {
        return Some(format!("needs the services {}", services.join(", ")));
    }
    for system in [System::Windows, System::Macos] {
        let wanted = system.name().to_ascii_lowercase();
        if tags
            .iter()
            .any(|tag| tag.to_ascii_lowercase().contains(&wanted))
        {
            return Some(format!("needs {}", system.name()));
        }
    }
    let codes = job
        .get("allow_failure")
        .is_some_and(|allowed| allowed.get("exit_codes").is_some());
    (codes || yaml::text(job, "allow_failure").as_deref() == Some("true"))
        .then(|| "it is allowed to fail".to_owned())
}

fn size(group: &Yaml) -> usize {
    yaml::entries(Some(group))
        .into_iter()
        .map(|(_, values)| yaml::strings(Some(values)).len())
        .fold(1, usize::saturating_mul)
}

fn crossed(group: &Yaml, most: usize) -> Vec<BTreeMap<String, String>> {
    let mut legs = vec![BTreeMap::new()];
    for (key, values) in yaml::entries(Some(group)) {
        legs = legs
            .iter()
            .flat_map(|leg: &BTreeMap<String, String>| {
                yaml::strings(Some(values)).into_iter().map(|value| {
                    let mut leg = leg.clone();
                    drop(leg.insert(key.clone(), value));
                    leg
                })
            })
            .take(most)
            .collect();
    }
    legs
}

fn filled(value: &str, name: &str, replacement: &str) -> String {
    let value = value.replace(&format!("${{{name}}}"), replacement);
    let wanted = format!("${name}");
    let mut text = String::new();
    let mut rest = value.as_str();
    while let Some((before, after)) = rest.split_once(&wanted) {
        text.push_str(before);
        let is_longer = after.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_');
        let is_escaped = before.ends_with('$');
        text.push_str(if is_longer || is_escaped {
            &wanted
        } else {
            replacement
        });
        rest = after;
    }
    text.push_str(rest);
    text
}

fn lively(value: &str) -> String {
    let mut text = String::new();
    let mut rest = value;
    while let Some((before, after)) = rest.split_once('$') {
        text.push_str(before);
        if let Some(after) = after.strip_prefix('$') {
            text.push('$');
            rest = after;
            continue;
        }
        let is_braced = after.starts_with('{');
        let name: String = after
            .trim_start_matches('{')
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if name.is_empty() {
            text.push('$');
            rest = after;
            continue;
        }
        text.push_str(&script::live(&format!("${{{name}}}")));
        let used = name.len() + if is_braced { 2 } else { 0 };
        rest = after.get(used..).unwrap_or_default();
    }
    text.push_str(rest);
    text
}

fn secret(run: &str, is_known: impl Fn(&str) -> bool) -> Option<String> {
    let names: BTreeSet<String> = run
        .split('$')
        .skip(1)
        .map(|rest| {
            rest.trim_start_matches('{')
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect()
        })
        .collect();
    names.into_iter().find(|name| {
        !is_known(name)
            && !run.contains(&format!("{name}="))
            && name.split('_').any(|part| SECRETS.contains(&part))
    })
}

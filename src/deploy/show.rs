use std::io::Write as _;
use std::process::ExitCode;
use std::sync::LazyLock;

use anyhow::Result;
use regex::Regex;
use serde_json::{Value, json};

use super::config::{ANY_BRANCH, Deployment, Recipe};
use super::follow::INSTALLED;
use super::record::{Ending, Release, Stage, State};
use super::repo::{Repo, short};
use super::{Target, check, suggest};
use crate::config::Config;
use crate::pipeline::secrets::Secrets;
use crate::pipeline::{Graph, Loaded};
use crate::style::{Style, plural, visible, visible_lines};

fn kind(deployment: &Deployment) -> String {
    deployment.recipe.map_or_else(
        || deployment.run.clone().unwrap_or_default(),
        |recipe| recipe.name().to_owned(),
    )
}

fn from_branch(deployment: &Deployment) -> String {
    if deployment.branch == ANY_BRANCH {
        "from any branch".to_owned()
    } else {
        format!("from {}", deployment.branch)
    }
}

pub(crate) fn catalog(config: &Config) -> Vec<Value> {
    config
        .deploy
        .iter()
        .map(|(name, deployment)| {
            json!({
                "name": name,
                "description": deployment.description.clone().unwrap_or_else(|| kind(deployment)),
                "before": deployment.before,
                "branch": deployment.branch,
                "agents": deployment.agents,
            })
        })
        .collect()
}

pub(super) fn list(loaded: &Loaded, as_json: bool) -> Result<ExitCode> {
    let mut out = crate::pipeline::stdout();
    let deployments = &loaded.config.deploy;
    if as_json {
        let all = catalog(&loaded.config);
        writeln!(out, "{}", serde_json::to_string_pretty(&all)?)?;
        return Ok(ExitCode::SUCCESS);
    }
    if deployments.is_empty() {
        let example = suggest::an_example(&loaded.root);
        writeln!(out, "rasp.toml has no [deploy.NAME] table; {example}")?;
    }
    let style = Style::stdout();
    let width = deployments.keys().map(String::len).max().unwrap_or(0);
    for (name, deployment) in deployments {
        let what = deployment
            .description
            .clone()
            .unwrap_or_else(|| kind(deployment));
        let agents = if deployment.agents {
            ", agents may start it"
        } else {
            ""
        };
        writeln!(
            out,
            "{:width$}  {}  {}",
            style.bold(name),
            visible_lines(&what),
            style.dim(&visible(&format!("{}{agents}", from_branch(deployment))))
        )?;
    }
    crate::footer::say(format!(
        "Listed {}",
        plural(deployments.len(), "deployment")
    ));
    Ok(ExitCode::SUCCESS)
}

fn local_time(since: &str) -> String {
    since.parse::<jiff::Timestamp>().map_or_else(
        |_| since.to_owned(),
        |since| {
            since
                .to_zoned(jiff::tz::TimeZone::system())
                .strftime("%Y-%m-%d %H:%M")
                .to_string()
        },
    )
}

fn said_by(by: &str) -> &str {
    match by {
        "hand" => "started by hand",
        "agent" => "started by an agent",
        "hook" => "started by a git hook",
        "follow" => "started by --follow",
        other => other,
    }
}

fn is_told(state: &State, broken: &str) -> bool {
    state.last.as_ref().is_some_and(|last| {
        let is_it = last.stage == Stage::Command && last.commit == broken;
        last.ending == Ending::Running || is_it
    })
}

fn out_of(state: &State) -> Option<(&Release, &'static str)> {
    state.out.as_ref().map(|out| {
        let note = if out.is_good {
            ""
        } else {
            ", and its check did not pass"
        };
        (out, note)
    })
}

fn tip(repo: &Repo, deployment: &Deployment) -> Option<super::Commit> {
    if deployment.branch == ANY_BRANCH {
        return None;
    }
    let branch = &deployment.branch;
    repo.commit(&format!("refs/remotes/{}/{branch}", repo.remote_of(branch)))
        .or_else(|| repo.commit(&format!("refs/heads/{branch}")))
}

pub(super) fn status(loaded: &Loaded, name: Option<&str>, as_json: bool) -> Result<ExitCode> {
    if name.is_some() || loaded.config.deploy.is_empty() {
        drop(super::chosen(loaded, name)?);
    }
    let repo = Repo::of(&loaded.root)?;
    let mut told = Vec::new();
    let mut out = crate::pipeline::stdout();
    let style = Style::stdout();
    for (key, deployment) in &loaded.config.deploy {
        if name.is_some_and(|name| name != key) {
            continue;
        }
        let state = super::Book::of(&loaded.root, &repo, key).read()?;
        let tip = tip(&repo, deployment);
        let waiting = tip.as_ref().and_then(|tip| {
            let from = &state.out.as_ref()?.commit;
            repo.count_between(from, &tip.id)
        });
        if as_json {
            told.push(json!({
                "name": key,
                "out": state.out,
                "last": state.last,
                "waiting": waiting,
            }));
            continue;
        }
        match out_of(&state) {
            None => writeln!(out, "{}  no release is known", style.bold(key))?,
            Some((release, note)) => writeln!(
                out,
                "{}  {} is out since {}, by run {}, {}{note}",
                style.bold(key),
                visible(&release.shown()),
                local_time(&release.since),
                release.run,
                said_by(&release.by)
            )?,
        }
        if let Some(broken) = state
            .broken
            .as_ref()
            .filter(|broken| !is_told(&state, broken))
        {
            writeln!(
                out,
                "  {} broke off on its way out, so a part of it may be there",
                short(broken)
            )?;
        }
        if let Some(count) = waiting.filter(|count| *count > 0) {
            writeln!(
                out,
                "  {} has {} that {} not out",
                visible(&deployment.branch),
                plural(count, "commit"),
                if count == 1 { "is" } else { "are" }
            )?;
        }
        if let Some(last) = state.last.filter(|last| last.ending != Ending::Passed) {
            let how = match last.ending {
                Ending::Running => "runs now, at",
                Ending::Stopped => "was stopped in the middle, during",
                Ending::Failed | Ending::Passed => "failed at",
            };
            let reason = last
                .reason
                .map_or_else(String::new, |reason| format!(": {reason}"));
            writeln!(
                out,
                "  run {} of {}, begun {}, {how} {}{}",
                last.number,
                short(&last.commit),
                local_time(&last.started),
                last.stage.shown(),
                visible_lines(&reason)
            )?;
        }
    }
    if as_json {
        writeln!(out, "{}", serde_json::to_string_pretty(&told)?)?;
        crate::footer::say_beside_data("Showed what is out");
    } else {
        crate::footer::say("Showed what is out");
    }
    Ok(ExitCode::SUCCESS)
}

fn beside(script: &str) -> String {
    visible_lines(script.trim_end()).replace('\n', "\n             ")
}

fn back(target: &Target<'_>, state: &State, commit: &str) -> String {
    let deployment = target.deployment;
    if let Some(rollback) = &deployment.rollback {
        return format!("$ {rollback}");
    }
    match state.way_back_from(commit) {
        Some(release)
            if release.version.is_some()
                && deployment.recipe == Some(Recipe::CloudflareWorkers) =>
        {
            format!("wrangler rollback to {}", release.shown())
        }
        Some(release) => format!("deploy {} again", release.shown()),
        None => "none yet, this is the first release rasp knows".to_owned(),
    }
}

fn installs(script: &str) -> bool {
    static INSTALLS: LazyLock<Option<Regex>> = LazyLock::new(|| {
        Regex::new(r"(?m)\b(npm|pnpm|yarn|bun)\s+(-\S+\s+)*(ci|install|i|clean-install)\b|\byarn\s*($|&|;|--)").ok()
    });
    INSTALLS
        .as_ref()
        .is_some_and(|known| known.is_match(script))
}

fn forgets_to_install(loaded: &Loaded, deployment: &Deployment, plan: &Plan) -> bool {
    static USES: LazyLock<Option<Regex>> =
        LazyLock::new(|| Regex::new(r"\b(npm|npx|pnpm|yarn|bun|bunx)\b").ok());
    if deployment.rollback.is_some() || deployment.recipe == Some(Recipe::CloudflareWorkers) {
        return false;
    }
    let tasks = plan.graphs.iter().flat_map(|graph| &graph.nodes);
    let scripts: Vec<&str> = tasks
        .filter_map(|node| node.spec.run.as_deref())
        .chain(plan.script.as_deref())
        .collect();
    let uses = |script: &&str| USES.as_ref().is_some_and(|known| known.is_match(script));
    loaded.root.join(INSTALLED).is_dir()
        && scripts.iter().any(uses)
        && !scripts.iter().any(|script| installs(script))
}

struct Plan {
    graphs: Vec<Graph>,
    script: Option<String>,
    refused: Vec<String>,
}

fn prepare(loaded: &Loaded, target: &Target<'_>, place: &super::Place) -> Plan {
    let mut refused = place.refusals.clone();
    let mut keep = |error: anyhow::Error| refused.push(format!("{error:#}"));
    let script = target
        .tool()
        .and_then(|tool| target.script(tool.as_ref(), place.branch.as_deref(), &place.commit))
        .map_err(&mut keep)
        .ok();
    let graphs = target.graphs(loaded).map_err(&mut keep).unwrap_or_default();
    let node = target.node(script.clone().unwrap_or_default());
    let nodes = graphs.iter().flat_map(|graph| &graph.nodes);
    if let Err(error) = Secrets::gather(nodes.chain([&node]), loaded) {
        keep(error);
    }
    Plan {
        graphs,
        script,
        refused,
    }
}

fn variables(deployment: &Deployment) -> Option<String> {
    let names = deployment.needs_env.join(", ");
    let files = deployment.env_file.join(", ");
    match (names.is_empty(), files.is_empty()) {
        (true, true) => None,
        (false, true) => Some(names),
        (true, false) => Some(format!("every name in {files}")),
        (false, false) => Some(format!("{names}, from {files}")),
    }
}

pub(super) fn plan(loaded: &Loaded, repo: &Repo, name: &str, as_json: bool) -> Result<ExitCode> {
    let target = Target::new(loaded, repo, name)?;
    let deployment = target.deployment;
    let state = target.book.read()?;
    let place = target.place()?;
    let plan = prepare(loaded, &target, &place);
    let is_refused = !plan.refused.is_empty();
    let code = ExitCode::from(u8::from(is_refused));
    let wanted = deployment.check.as_ref();
    let mut out = crate::pipeline::stdout();
    if as_json {
        let value = json!({
            "name": name,
            "description": deployment.description,
            "commit": place.commit.id,
            "subject": place.commit.subject,
            "branch": place.branch,
            "is_new": state.is_new(repo, &place.commit.id),
            "out": state.out,
            "before": plan.graphs.iter().map(|graph| json!({
                "name": graph.name,
                "kind": graph.kind.label(),
                "tasks": graph.nodes.iter().map(|node| &node.id).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
            "command": plan.script,
            "env_file": deployment.env_file,
            "needs_env": deployment.needs_env,
            "check": wanted.map(|check| json!({
                "url": check::filled(&check.url, &place.commit.id),
                "status": check.status,
                "text": check.text,
                "timeout": check.timeout,
            })),
            "rollback": back(&target, &state, &place.commit.id),
            "agents": deployment.agents,
            "refused": plan.refused,
        });
        writeln!(out, "{}", serde_json::to_string_pretty(&value)?)?;
        return Ok(code);
    }
    let style = Style::stdout();
    let about = deployment
        .description
        .as_ref()
        .map_or_else(String::new, |text| format!(" ({})", visible_lines(text)));
    writeln!(
        out,
        "{}{}: {}{}",
        style.bold(name),
        style.dim(&about),
        visible(&place.commit.shown()),
        place
            .branch
            .as_ref()
            .map_or_else(String::new, |branch| format!(", on {}", visible(branch)))
    )?;
    let was = out_of(&state).map_or_else(
        || "no release is known".to_owned(),
        |(release, note)| format!("{}{note}", release.shown()),
    );
    writeln!(out, "  out now    {}", visible(&was))?;
    for graph in &plan.graphs {
        let tasks: Vec<&str> = graph.nodes.iter().map(|node| node.id.as_str()).collect();
        writeln!(
            out,
            "  before     {} {}: {}",
            graph.kind.label(),
            visible(&graph.name),
            visible(&tasks.join(", "))
        )?;
    }
    if let Some(script) = &plan.script {
        writeln!(out, "  command    {}", beside(script))?;
    }
    if let Some(cwd) = &deployment.cwd {
        writeln!(out, "  in         {}", visible(cwd))?;
    }
    if let Some(shown) = variables(deployment) {
        writeln!(out, "  with       {}", visible(&shown))?;
    }
    if let Some(check) = wanted {
        let text = check
            .text
            .as_ref()
            .map_or_else(String::new, |text| format!(" and has the text `{text}`"));
        writeln!(
            out,
            "  check      {} answers {}{}, within {} s",
            check::filled(&check.url, &place.commit.id),
            check.status,
            visible_lines(&check::filled(&text, &place.commit.id)),
            check.timeout
        )?;
    }
    writeln!(
        out,
        "  way back   {}",
        beside(&back(&target, &state, &place.commit.id))
    )?;
    if forgets_to_install(loaded, deployment, &plan) {
        writeln!(
            out,
            "             from a clean checkout without {INSTALLED}, so add a task to `before` that installs them"
        )?;
    }
    for refusal in &plan.refused {
        writeln!(out, "{} {}", style.red("✗"), visible_lines(refusal))?;
    }
    if is_refused {
        writeln!(out, "it would not start")?;
    } else if !deployment.agents && super::started_by() == "agent" {
        writeln!(out, "{name} {} [deploy.{name}]", super::NOT_FOR_AGENTS)?;
    } else {
        writeln!(out, "start it with `rasp deploy {name}`")?;
    }
    crate::footer::say("Planned 1 deployment");
    Ok(code)
}

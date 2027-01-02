pub(crate) mod check;
pub(crate) mod config;
mod follow;
mod recipe;
mod record;
mod repo;
pub(crate) mod show;
pub(crate) mod suggest;

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail};
use clap::Args;
use serde_json::json;

use self::config::{ANY_BRANCH, Deployment, Recipe};
use self::recipe::Tool;
use self::record::{Book, Ending, Release, Stage, State, Turn};
use self::repo::{Commit, Repo};
use crate::child::Leftover;
use crate::last_words::LastWords;
use crate::orphan::Left;
use crate::pipeline::config::Task;
use crate::pipeline::exec::{self, Finished};
use crate::pipeline::graph::Node;
use crate::pipeline::secrets::Secrets;
use crate::pipeline::{self, Detail, Graph, Loaded, RunOptions, SelectionOptions};
use crate::style::{Style, duration, plural, visible, visible_lines};

#[derive(Debug, Args)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent CLI flags map naturally to bools"
)]
pub(crate) struct DeployArgs {
    #[arg(
        help = "The deployment to start, as in [deploy.NAME]; can be left out when there is one"
    )]
    name: Option<String>,
    #[arg(
        long,
        group = "mode",
        help = "List the deployments of this project and start none"
    )]
    list: bool,
    #[arg(
        long,
        group = "mode",
        help = "Print everything a deployment would do, and start nothing"
    )]
    dry_run: bool,
    #[arg(
        long,
        group = "mode",
        help = "Print which commit is out, since when and by which run"
    )]
    status: bool,
    #[arg(
        long,
        group = "mode",
        help = "Go back to the release that was out before"
    )]
    rollback: bool,
    #[arg(
        long,
        group = "mode",
        help = "Stay, fetch the branch again and again, and deploy each new commit from a clean checkout of it"
    )]
    follow: bool,
    #[arg(
        long,
        group = "mode",
        help = "Deploy only when the checked out commit is not out yet; made for hooks and scripts"
    )]
    if_new: bool,
    #[arg(
        long,
        value_name = "SECONDS",
        default_value_t = 60,
        requires = "follow",
        value_parser = clap::value_parser!(u64).range(1..=86400),
        help = "How long --follow waits between two looks at the branch"
    )]
    every: u64,
    #[arg(
        long,
        conflicts_with_all = ["follow", "rollback", "if_new"],
        help = "Print --list, --dry-run or --status as JSON"
    )]
    json: bool,
    #[arg(long, conflicts_with = "follow", help = "Path to a rasp.toml")]
    config: Option<PathBuf>,
    #[arg(long, hide = true)]
    env_from: Option<PathBuf>,
    #[arg(long, hide = true)]
    instead_of: Option<String>,
    #[arg(long, hide = true)]
    result: Option<PathBuf>,
}

pub(crate) const BY: &str = "RASP_DEPLOY_BY";
const AGENTS: [&str; 6] = [
    "AI_AGENT",
    "CLAUDECODE",
    "CODEX_THREAD_ID",
    "CURSOR_AGENT",
    "GEMINI_CLI",
    "OPENCODE",
];

const NOT_FOR_AGENTS: &str =
    "is not started by agents; its owner can start it, or allow it with `agents = true` in";

fn started_by() -> String {
    let set = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
    if AGENTS.iter().any(|name| set(name).is_some()) {
        return "agent".to_owned();
    }
    set(BY).unwrap_or_else(|| {
        let by = if set("RASP_HOOK").is_some() {
            "hook"
        } else {
            "hand"
        };
        by.to_owned()
    })
}

struct Target<'a> {
    name: &'a str,
    deployment: &'a Deployment,
    dir: PathBuf,
    repo: &'a Repo,
    book: Book,
}

impl<'a> Target<'a> {
    fn new(loaded: &'a Loaded, repo: &'a Repo, name: &'a str) -> Result<Self> {
        let deployment = loaded
            .config
            .deploy
            .get(name)
            .with_context(|| format!("rasp.toml has no [deploy.{name}] any more"))?;
        let dir = deployment
            .cwd
            .as_ref()
            .map_or_else(|| loaded.root.clone(), |cwd| loaded.root.join(cwd));
        if !dir.is_dir() {
            bail!(
                "the `cwd` of [deploy.{name}] is not a folder: {}",
                dir.display()
            );
        }
        Ok(Self {
            name,
            deployment,
            dir: dir.canonicalize().unwrap_or(dir),
            repo,
            book: Book::of(&loaded.root, repo, name),
        })
    }

    fn node(&self, script: String) -> Node {
        let deployment = self.deployment;
        Node {
            id: format!("deployment {}", self.name),
            task: self.name.to_owned(),
            package: None,
            dir: self.dir.clone(),
            spec: Task {
                run: Some(script),
                shell: deployment.shell,
                env: deployment.env.clone(),
                env_file: deployment.env_file.clone(),
                needs_env: deployment.needs_env.clone(),
                cache: Some(false),
                ..Task::default()
            },
            deps: Vec::new(),
            upstream: Arc::default(),
            workspace: None,
        }
    }

    fn tool(&self) -> Result<Option<Tool>> {
        self.deployment
            .recipe
            .map(|_| Tool::find(&self.dir, &self.repo.top))
            .transpose()
    }

    fn script(&self, tool: Option<&Tool>, branch: Option<&str>, commit: &Commit) -> Result<String> {
        match (self.deployment.recipe, tool, &self.deployment.run) {
            (Some(recipe), Some(tool), _) => {
                let branch = if self.deployment.branch == ANY_BRANCH {
                    branch
                } else {
                    Some(self.deployment.branch.as_str())
                };
                recipe::command(self.deployment, recipe, tool, branch, commit)
            }
            (_, _, Some(run)) => Ok(run.clone()),
            _ => bail!("[deploy.{}] has nothing to run", self.name),
        }
    }

    fn graphs(&self, loaded: &Loaded) -> Result<Vec<Graph>> {
        let options = SelectionOptions {
            affected: None,
            parallel: None,
            config: None,
        };
        self.deployment
            .before
            .iter()
            .map(|target| {
                pipeline::build(loaded, target, &[], &options, None)
                    .with_context(|| format!("`before` of [deploy.{}]", self.name))
            })
            .collect()
    }

    fn taken_out(&self, changed: &mut Vec<String>, file: &str) -> Result<Option<String>> {
        let Ok(path) = self.dir.join(file).canonicalize() else {
            return Ok(None);
        };
        let place = |changed: &String| self.repo.top.join(changed).canonicalize().ok();
        let is_it = |changed: &String| place(changed).as_ref() == Some(&path);
        if let Some(at) = changed.iter().position(is_it) {
            return Ok(Some(changed.remove(at)));
        }
        let holds_it = |changed: &String| {
            changed.ends_with('/') && place(changed).is_some_and(|folder| path.starts_with(folder))
        };
        let found = changed.iter().enumerate().find(|(_, one)| holds_it(one));
        let Some((at, folder)) = found else {
            return Ok(None);
        };
        let mut inside = self.repo.new_files_in(folder)?;
        let Some(it) = inside.iter().position(is_it) else {
            return Ok(None);
        };
        let shown = inside.remove(it);
        drop(changed.splice(at..=at, inside));
        Ok(Some(shown))
    }

    fn place(&self) -> Result<Place> {
        let commit = self
            .repo
            .commit("HEAD")
            .context("the repository has no commit yet, so there is nothing to deploy")?;
        let branch = self.repo.branch();
        let wanted = &self.deployment.branch;
        let mut refusals = Vec::new();
        let is_allowed = branch.as_ref().map_or_else(
            || wanted == ANY_BRANCH || self.repo.is_in(wanted, &commit.id),
            |branch| self.deployment.allows(branch),
        );
        if !is_allowed {
            refusals.push(branch.as_ref().map_or_else(
                || {
                    format!(
                        "{} is deployed from {wanted}, and the checked out commit {} is not on it",
                        self.name,
                        commit.short()
                    )
                },
                |branch| {
                    let hint = if self.repo.has_branch(wanted) {
                        String::new()
                    } else {
                        format!(
                            "; there is no branch {wanted} here, so name the right one as `branch` in [deploy.{}]",
                            self.name
                        )
                    };
                    format!(
                        "{} is deployed from {wanted}, and {branch} is checked out{hint}",
                        self.name
                    )
                },
            ));
        }
        if self.deployment.clean {
            let mut changed = self.repo.changed(true)?;
            for file in &self.deployment.env_file {
                let Some(shown) = self.taken_out(&mut changed, file)? else {
                    continue;
                };
                refusals.push(format!(
                    "{shown} holds the secrets of {} and git does not ignore it; add it to .gitignore and never commit it",
                    self.name
                ));
            }
            if !changed.is_empty() {
                refusals.push(format!(
                    "the working tree has {} that {} not hold: {}; commit or stash them, or set `clean = false`",
                    plural(changed.len(), "change"),
                    if changed.len() == 1 {
                        "the commit does"
                    } else {
                        "commits do"
                    },
                    some_of(&changed)
                ));
            }
        }
        Ok(Place {
            commit,
            branch,
            is_allowed,
            refusals,
        })
    }
}

struct Place {
    commit: Commit,
    branch: Option<String>,
    is_allowed: bool,
    refusals: Vec<String>,
}

fn some_of(files: &[String]) -> String {
    let shown: Vec<&str> = files.iter().take(3).map(String::as_str).collect();
    let more = files.len() - shown.len();
    let shown = shown.join(", ");
    if more > 0 {
        format!("{shown} and {more} more")
    } else {
        shown
    }
}

fn chosen(loaded: &Loaded, name: Option<&str>) -> Result<String> {
    let known: Vec<&str> = loaded.config.deploy.keys().map(String::as_str).collect();
    match (name, known.as_slice()) {
        (_, []) => {
            let example = suggest::an_example(&loaded.root);
            bail!("rasp.toml has no [deploy.NAME] table; {example}")
        }
        (Some(name), _) if known.contains(&name) => Ok(name.to_owned()),
        (Some(name), _) => bail!(
            "no deployment is named `{name}`; there {} {}",
            if known.len() == 1 { "is" } else { "are" },
            known.join(", ")
        ),
        (None, [only]) => Ok((*only).to_owned()),
        (None, _) => bail!("say which one: rasp deploy {}", known.join("|")),
    }
}

pub(crate) fn run(args: &DeployArgs) -> Result<ExitCode> {
    let mut loaded = pipeline::load(args.config.as_deref())?;
    if args.list {
        return show::list(&loaded, args.json);
    }
    if args.status {
        return show::status(&loaded, args.name.as_deref(), args.json);
    }
    if args.json && !args.dry_run {
        bail!("--json goes with --list, --dry-run or --status");
    }
    let name = chosen(&loaded, args.name.as_deref())?;
    let repo = Repo::of(&loaded.root)?;
    loaded.env_root.clone_from(&args.env_from);
    if args.dry_run {
        return show::plan(&loaded, &repo, &name, args.json);
    }
    let by = started_by();
    let is_allowed = loaded.config.deploy.get(&name).is_some_and(|d| d.agents);
    if by == "agent" && !is_allowed {
        let why = format!("{name} {NOT_FOR_AGENTS} [deploy.{name}]");
        if args.if_new {
            writeln!(pipeline::stdout(), "{why}")?;
            return Ok(ExitCode::SUCCESS);
        }
        bail!(why);
    }
    if args.follow {
        let every = Duration::from_secs(args.every);
        let by = if by == "hand" { "follow" } else { &by };
        return follow::follow(&loaded, &repo, &name, every, by);
    }
    let book = Book::of(&loaded.root, &repo, &name);
    let outer = std::env::var(exec::RUNNING).unwrap_or_default();
    if outer.lines().any(|line| line == book.id) {
        bail!(
            "{name} is being deployed already, and one of its own commands starts it again; take that command out"
        );
    }
    let turn = book.take_turn(|| {
        Ok(writeln!(
            pipeline::stdout(),
            "{name} is being deployed already; this one starts when it is done"
        )?)
    })?;
    if let Some(Left::Running(process)) = crate::orphan::of(&turn.lock) {
        bail!(
            "a rasp that was killed left the command that deploys {name} running (process {process}); wait until it has ended, or end it, and deploy again"
        );
    }
    if turn.has_waited {
        loaded = pipeline::load(args.config.as_deref())?;
        loaded.env_root.clone_from(&args.env_from);
    }
    loaded.deploying = Some(book.id.clone());
    let target = Target::new(&loaded, &repo, &name)?;
    let state = book.read()?;
    let report = if args.rollback {
        go_back(&loaded, &target, state, &by, &turn)?
    } else {
        Next::Told(deploy(&loaded, &target, state, &by, args, &turn)?)
    };
    drop(turn);
    match report {
        Next::Told(None) => Ok(ExitCode::SUCCESS),
        Next::Told(Some(report)) => report.tell(args.result.as_deref()),
        Next::Redeploy { release, bad } => {
            writeln!(
                pipeline::stdout(),
                "going back to {} by deploying it again from a clean checkout",
                visible(&release.shown())
            )?;
            let mut more = vec!["--instead-of".into(), bad.into()];
            if let Some(result) = &args.result {
                more.extend(["--result".into(), std::path::absolute(result)?.into()]);
            }
            follow::deploy_a_checkout(&loaded, &repo, &name, &release.commit, &by, &more)
        }
    }
}

enum Next {
    Told(Option<Report>),
    Redeploy { release: Release, bad: String },
}

struct Report {
    name: String,
    run: u64,
    commit: Commit,
    stage: Stage,
    reason: Option<String>,
    advice: String,
    elapsed: Duration,
}

impl Report {
    fn tell(&self, result: Option<&Path>) -> Result<ExitCode> {
        let style = Style::stdout();
        let mut out = pipeline::stdout();
        let (took, run) = (duration(self.elapsed), self.run);
        let commit = self.commit.shown();
        let commit = commit.trim();
        let message = match (&self.reason, self.stage) {
            (None, Stage::Rollback) => format!("{} is back at {commit}", self.name),
            (None, _) => format!("{} is out at {commit}", self.name),
            (Some(reason), Stage::Before) => {
                format!("{} is not deployed, nothing went out: {reason}", self.name)
            }
            (Some(reason), Stage::Command) => {
                format!(
                    "{} is not deployed, or only a part of it: {reason}",
                    self.name
                )
            }
            (Some(reason), Stage::Check) => {
                format!(
                    "{} went out at {commit}, but it does not work: {reason}",
                    self.name
                )
            }
            (Some(reason), Stage::Rollback) => {
                format!("{} could not go back: {reason}", self.name)
            }
        };
        let mark = if self.reason.is_none() {
            style.green("✓")
        } else {
            style.red("✗")
        };
        writeln!(
            out,
            "{mark} {} {}",
            visible_lines(&message),
            style.dim(&format!("(run {run}, {took})"))
        )?;
        if !self.advice.is_empty() {
            writeln!(out, "{}", visible_lines(&self.advice))?;
        }
        if let Some(result) = result {
            let told = json!({
                "name": self.name,
                "deployed": self.reason.is_none(),
                "commit": self.commit.id,
                "subject": self.commit.subject,
                "run": run,
                "stage": self.stage,
                "message": message,
                "advice": self.advice,
                "durationMs": u64::try_from(self.elapsed.as_millis()).unwrap_or(u64::MAX),
            });
            crate::write::replace(result, told.to_string())
                .with_context(|| format!("cannot write {}", result.display()))?;
        }
        crate::footer::say(match (&self.reason, self.stage) {
            (None, Stage::Rollback) => "Went back",
            (None, _) => "Deployed",
            (Some(_), Stage::Before) => "Did not deploy",
            (Some(_), Stage::Command) => "Did not finish the deployment",
            (Some(_), Stage::Check) => "Deployed a version that does not work",
            (Some(_), Stage::Rollback) => "Did not go back",
        });
        Ok(ExitCode::from(u8::from(self.reason.is_some())))
    }
}

struct Way<'a> {
    loaded: &'a Loaded,
    target: &'a Target<'a>,
    secrets: &'a Secrets,
    tool: Option<&'a Tool>,
    turn: &'a Turn,
}

impl Way<'_> {
    fn command(
        &self,
        mut node: Node,
        commit: Option<&str>,
        previous: Option<&str>,
    ) -> Result<(Finished, Option<String>)> {
        let told = tempfile::NamedTempFile::new()?;
        let _leftover = Leftover::of_a_child(told.path());
        let mut env = BTreeMap::from([
            ("RASP_DEPLOY_NAME".to_owned(), self.target.name.to_owned()),
            (
                "RASP_DEPLOY_COMMIT".to_owned(),
                commit.unwrap_or_default().to_owned(),
            ),
            (
                "RASP_DEPLOY_PREVIOUS".to_owned(),
                previous.unwrap_or_default().to_owned(),
            ),
        ]);
        if self.tool.is_some() {
            let path = told.path().to_string_lossy().into_owned();
            drop(env.insert("CI".to_owned(), "true".to_owned()));
            drop(env.insert("WRANGLER_OUTPUT_FILE_PATH".to_owned(), path));
        }
        env.append(&mut node.spec.env);
        node.spec.env = env;
        let style = Style::stdout();
        let script = node.spec.run.as_deref().unwrap_or_default();
        writeln!(
            pipeline::stdout(),
            "{} {}",
            style.dim("$"),
            style.bold(&visible_lines(&self.secrets.mask(script.trim_end())))
        )?;
        let says = |text: &str| {
            let mut out = pipeline::stdout();
            for line in text.lines() {
                drop(writeln!(out, "{}", format!("  {line}").trim_end()));
            }
            drop(out.flush());
        };
        let servers = pipeline::Servers::default();
        let outer = std::env::var(exec::RUNNING).unwrap_or_default();
        let finished = exec::run(
            &node,
            &exec::Context {
                root: &self.loaded.root,
                config: self.loaded.named.as_deref(),
                affected: None,
                running: format!("{outer}{}\n", self.target.book.id),
                is_strict: false,
                forget_git: true,
                secrets: self.secrets,
                servers: &servers,
                says: Some(&says),
            },
            Some(&self.turn.lock),
        )?;
        Ok((finished, recipe::version_in(told.path())))
    }

    fn check(&self, commit: &str) -> Result<()> {
        let Some(wanted) = &self.target.deployment.check else {
            return Ok(());
        };
        let style = Style::stdout();
        let shown = check::filled(&wanted.url, commit);
        writeln!(
            pipeline::stdout(),
            "{}",
            style.dim(&format!(
                "checking {shown}, for up to {} seconds",
                wanted.timeout
            ))
        )?;
        check::wait_for(wanted, commit)
    }
}

fn ended_with(finished: &Finished) -> String {
    finished.code.map_or_else(
        || "the command was stopped by a signal".to_owned(),
        |code| format!("the command ended with exit {code}"),
    )
}

fn deploy(
    loaded: &Loaded,
    target: &Target<'_>,
    mut state: State,
    by: &str,
    args: &DeployArgs,
    turn: &Turn,
) -> Result<Option<Report>> {
    let started = Instant::now();
    let place = target.place()?;
    let (commit, name) = (&place.commit, target.name);
    if args.if_new {
        let reason = if place.is_allowed {
            (!state.is_new(target.repo, &commit.id)).then(|| state.why_not_new(target.repo, commit))
        } else {
            place.refusals.first().cloned()
        };
        if let Some(reason) = reason {
            writeln!(
                pipeline::stdout(),
                "nothing to deploy: {}",
                visible_lines(&reason)
            )?;
            return Ok(None);
        }
    }
    if !place.refusals.is_empty() {
        bail!("{}", place.refusals.join("\n"));
    }
    let tool = target.tool()?;
    let script = target.script(tool.as_ref(), place.branch.as_deref(), commit)?;
    let node = target.node(script);
    let graphs = target.graphs(loaded)?;
    let nodes = graphs.iter().flat_map(|graph| &graph.nodes);
    let secrets = Secrets::gather(nodes.chain([&node]), loaded)?;
    let secrets = loaded.secrets.get_or_init(|| secrets);
    let previous = state.out.clone();
    let run = state.begin(commit, by, Stage::Before);
    target.book.write(&state)?;
    writeln!(
        pipeline::stdout(),
        "{} {}",
        Style::stdout().bold(&format!("deploying {name}:")),
        visible(&commit.shown())
    )?;
    let way = Way {
        loaded,
        target,
        secrets,
        tool: tool.as_ref(),
        turn,
    };
    let stopped = |stage, state: &State| stopped_at(target, commit, stage, state);
    let go = || -> Result<()> {
        let words = stopped(Stage::Before, &state);
        let turn = crate::ci::turn(&loaded.root)?;
        before(loaded, target, &graphs, commit)?;
        if let Some(tool) = &tool {
            tool.check_it_is_there()?;
        }
        state.reach(Stage::Command);
        state.broken = Some(args.instead_of.as_ref().unwrap_or(&commit.id).clone());
        target.book.write(&state)?;
        drop(words);
        let words = stopped(Stage::Command, &state);
        let previous = previous.as_ref().map(|out| out.commit.as_str());
        let (finished, version) = way.command(node, Some(&commit.id), previous)?;
        drop(turn);
        if !finished.success {
            bail!(ended_with(&finished));
        }
        let mut release = Release {
            commit: commit.id.clone(),
            subject: commit.subject.clone(),
            since: record::now(),
            run,
            by: by.to_owned(),
            version,
            is_good: false,
        };
        state.reach(Stage::Check);
        if args.instead_of.is_some() {
            state.forget_after(&commit.id);
        }
        state.put_out(release.clone());
        target.book.write(&state)?;
        drop(words);
        let _words = stopped(Stage::Check, &state);
        way.check(&commit.id)?;
        release.is_good = true;
        state.put_out(release);
        state.take_back(target.repo, args.instead_of.as_deref());
        Ok(())
    };
    let reason = go()
        .err()
        .map(|error| secrets.mask(&format!("{error:#}")).into_owned());
    let ending = if reason.is_some() {
        Ending::Failed
    } else {
        Ending::Passed
    };
    state.end(ending, reason.clone());
    target.book.write(&state)?;
    let reached = state.last.as_ref().map_or(Stage::Before, |last| last.stage);
    let is_on_the_way_back = args.instead_of.is_some() && reached == Stage::Before;
    let advised = if is_on_the_way_back {
        Stage::Rollback
    } else {
        reached
    };
    let advice = reason
        .as_ref()
        .map_or_else(String::new, |_| advice(target, &state, advised));
    Ok(Some(Report {
        name: name.to_owned(),
        run,
        commit: commit.clone(),
        stage: reached,
        reason,
        advice,
        elapsed: started.elapsed(),
    }))
}

fn stopped_at(target: &Target<'_>, commit: &Commit, reached: Stage, state: &State) -> LastWords {
    let name = target.name;
    let what = match reached {
        Stage::Before => format!("stopped before {name} went out"),
        Stage::Command | Stage::Rollback => format!(
            "stopped while {} of {name} went out, so a part of it may be there",
            commit.shown()
        ),
        Stage::Check => format!(
            "{name} is out at {}, and the check was stopped",
            commit.shown()
        ),
    };
    let next = if reached == Stage::Before && state.broke_off().is_none() {
        format!("start it again with `rasp deploy {name}`")
    } else {
        advice(target, state, reached)
    };
    LastWords::new(format!("{what}\n{next}"))
}

fn advice(target: &Target<'_>, state: &State, reached: Stage) -> String {
    let name = target.name;
    let was = state
        .out
        .as_ref()
        .map_or_else(String::new, |out| format!("{} is still out; ", out.shown()));
    if reached == Stage::Before && state.broke_off().is_none() {
        return format!("{was}start it again with `rasp deploy {name}` once that is fixed");
    }
    match state.way_back() {
        Some(release) => format!(
            "go back to {} with `rasp deploy {name} --rollback`",
            release.shown()
        ),
        None if target.deployment.rollback.is_some() => {
            format!("go back with `rasp deploy {name} --rollback`")
        }
        None => format!(
            "rasp knows no earlier release to go back to; fix it and start `rasp deploy {name}` again"
        ),
    }
}

fn before(loaded: &Loaded, target: &Target<'_>, graphs: &[Graph], commit: &Commit) -> Result<()> {
    if graphs.is_empty() {
        return Ok(());
    }
    let options = RunOptions::outside_git_hook();
    for graph in graphs {
        let title = format!("before {}: {}", target.name, graph.name);
        let done = pipeline::execute(&title, graph, loaded, &options, Detail::Failures)?;
        writeln!(pipeline::stdout(), "{}", done.summary(graph))?;
        if !done.passed() {
            bail!("{} {} failed", graph.kind.label(), graph.name);
        }
    }
    let now = target.repo.commit("HEAD").map(|now| now.id);
    if now.as_ref() != Some(&commit.id) {
        bail!(
            "another commit was checked out while {} ran",
            some_of(&target.deployment.before)
        );
    }
    if target.deployment.clean {
        let changed = target.repo.changed(false)?;
        if !changed.is_empty() {
            bail!(
                "files that git tracks changed while {} ran, so this is not the commit any more: {}",
                some_of(&target.deployment.before),
                some_of(&changed)
            );
        }
    }
    Ok(())
}

fn go_back(
    loaded: &Loaded,
    target: &Target<'_>,
    mut state: State,
    by: &str,
    turn: &Turn,
) -> Result<Next> {
    let started = Instant::now();
    let name = target.name;
    let release = state.way_back().cloned();
    let bad = state.bad().unwrap_or_default();
    let version = release.as_ref().and_then(|release| release.version.clone());
    let uses_version = target.deployment.recipe == Some(Recipe::CloudflareWorkers);
    let (script, tool) = match (&target.deployment.rollback, version, &release) {
        (Some(rollback), _, _) => (rollback.clone(), None),
        (None, Some(version), _) if uses_version => {
            let tool = target.tool()?;
            let script = tool
                .as_ref()
                .map(|tool| tool.back_to(&version, &target.deployment.args));
            (script.unwrap_or_default(), tool)
        }
        (None, _, Some(release)) => {
            return Ok(Next::Redeploy {
                release: release.clone(),
                bad,
            });
        }
        (None, _, None) => bail!(
            "rasp knows no earlier release of {name} to go back to; check out the commit you want on {} and deploy it",
            target.deployment.branch
        ),
    };
    if let Some(tool) = &tool {
        tool.check_it_is_there()?;
    }
    let node = target.node(script);
    let secrets = loaded.secrets.get_or_init({
        let secrets = Secrets::gather([&node], loaded)?;
        || secrets
    });
    let commit = release.as_ref().map_or_else(
        || Commit {
            id: String::new(),
            subject: "the release before".to_owned(),
        },
        |release| Commit {
            id: release.commit.clone(),
            subject: release.subject.clone(),
        },
    );
    let run = state.begin(&commit, by, Stage::Rollback);
    state.broken = Some(bad.clone()).filter(|bad| !bad.is_empty());
    target.book.write(&state)?;
    writeln!(
        pipeline::stdout(),
        "{} {}",
        Style::stdout().bold(&format!("taking {name} back to")),
        visible(commit.shown().trim())
    )?;
    let way = Way {
        loaded,
        target,
        secrets,
        tool: tool.as_ref(),
        turn,
    };
    let go = || -> Result<()> {
        let _words = LastWords::new(format!(
            "stopped while {name} went back\n{}",
            advice(target, &state, Stage::Rollback)
        ));
        let (finished, _) = way.command(node, Some(&commit.id), Some(&bad))?;
        if !finished.success {
            bail!(ended_with(&finished));
        }
        state.out = release.map(|release| Release {
            since: record::now(),
            run,
            by: by.to_owned(),
            is_good: false,
            ..release
        });
        let broken = state.broken.take();
        state.take_back(target.repo, broken.as_deref());
        state.forget_after(&commit.id);
        target.book.write(&state)?;
        way.check(&commit.id)?;
        if let Some(out) = &mut state.out {
            out.is_good = true;
        }
        Ok(())
    };
    let reason = go()
        .err()
        .map(|error| secrets.mask(&format!("{error:#}")).into_owned());
    let ending = if reason.is_some() {
        Ending::Failed
    } else {
        Ending::Passed
    };
    state.end(ending, reason.clone());
    target.book.write(&state)?;
    let advice = reason
        .as_ref()
        .map_or_else(String::new, |_| advice(target, &state, Stage::Rollback));
    Ok(Next::Told(Some(Report {
        name: name.to_owned(),
        run,
        commit,
        stage: Stage::Rollback,
        reason,
        advice,
        elapsed: started.elapsed(),
    })))
}

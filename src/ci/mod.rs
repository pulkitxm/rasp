pub(crate) mod hooks;
pub(crate) use self::hooks::PUSH_CHECK;
pub(crate) mod import;
mod push;
mod record;
mod settings;
pub(crate) mod work;

use std::fs::{File, TryLockError};
use std::io::Write as _;
use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context as _, Result, bail};
use clap::{Args, Subcommand};

use crate::hooks::install::managed_in;
use crate::pipeline::cache::LOCK;
use crate::pipeline::config::{DEFAULT_PIPELINE, Step};
use crate::pipeline::{self, Detail, Done, Graph, Loaded, RunOptions, SelectionOptions, Status};
use crate::style::{Style, duration};

#[derive(Debug, Args)]
#[command(args_conflicts_with_subcommands = true)]
pub(crate) struct CiArgs {
    #[command(subcommand)]
    command: Option<CiCommand>,
    #[arg(
        long = "job",
        value_name = "NAME",
        help = "Run only this task, or every task imported from the hosted CI job of this name; repeatable"
    )]
    jobs: Vec<String>,
    #[arg(
        long,
        conflicts_with_all = ["jobs", "affected", "reports"],
        help = "Check what a push would send: the ci pipeline for what changed since the remote has it, and the release pipeline for a tag. Reads the refs git gives a pre-push hook, or compares with the upstream branch"
    )]
    push: bool,
    #[arg(
        long,
        conflicts_with_all = ["jobs", "affected"],
        help = "When the whole pipeline passes on a clean commit, record that on GitHub as a commit status, so hosted CI can skip the work; needs a token"
    )]
    record: bool,
    #[command(flatten)]
    selection: SelectionOptions,
    #[command(flatten)]
    options: RunOptions,
    #[arg(
        long,
        help = "Print the output of every task, not only of those that fail"
    )]
    verbose: bool,
}

#[derive(Debug, Subcommand)]
enum CiCommand {
    #[command(
        about = "Read the CI a project already has (GitHub Actions, GitLab CI, Makefile, justfile, Taskfile, package.json scripts) into rasp.toml tasks and a ci pipeline"
    )]
    Import(import::ImportArgs),
    #[command(
        about = "Exit 0 when someone recorded a passing `rasp ci` for exactly the files checked out here, so hosted CI can skip the work"
    )]
    Verify(record::VerifyArgs),
    #[command(hide = true)]
    Post(record::PostArgs),
}

pub(crate) fn repository_of(url: &str) -> Option<(String, String)> {
    let url = url.trim().trim_end_matches('/');
    let url = url.strip_suffix(".git").unwrap_or(url);
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let rest = rest.rsplit_once('@').map_or(rest, |(_, rest)| rest);
    let (host, path) = rest.split_once(['/', ':'])?;
    let path = path.trim_start_matches('/');
    let path = path
        .split_once('/')
        .filter(|(port, _)| port.chars().all(|c| c.is_ascii_digit()))
        .map_or(path, |(_, path)| path);
    let (owner, name) = path.split_once('/')?;
    (!owner.is_empty() && !name.is_empty() && !name.contains('/'))
        .then(|| (host.to_ascii_lowercase(), format!("{owner}/{name}")))
}

pub(crate) fn run(mut args: CiArgs) -> Result<ExitCode> {
    args.options.outside_git_hook = true;
    match &args.command {
        Some(CiCommand::Import(args)) => import::run(args),
        Some(CiCommand::Verify(args)) => record::verify(args),
        Some(CiCommand::Post(args)) => record::send(args),
        None => {
            rasp_write::has_space_to_work("rasp ci", 24)?;
            let (mut loaded, _turn) = in_turn(&args)?;
            let records = record::is_wanted(&loaded, args.record);
            if records {
                loaded.be_strict();
            }
            if args.push {
                return before_push(&loaded, &mut args);
            }
            if args.jobs.is_empty() {
                hint(&loaded)?;
            }
            local(&loaded, DEFAULT_PIPELINE, &args, records)
        }
    }
}

pub(crate) fn set_up(root: &Path) -> Result<ExitCode> {
    drop(crate::hooks::toplevel(root)?);
    let has_a_pipeline = || -> Result<bool> {
        let config = crate::config::load(root, None)?.config;
        Ok(config.pipelines.contains_key(DEFAULT_PIPELINE))
    };
    let what_runs = |is_there: bool| {
        if is_there {
            "`rasp ci` runs the ci pipeline that is in rasp.toml"
        } else {
            "`rasp ci` runs rasp's own checks until rasp.toml has a ci pipeline"
        }
    };
    let mut code = ExitCode::SUCCESS;
    if import::has_a_file(root)? {
        if let Err(error) = import::import(root, &[], false) {
            let error = format!("{error:#}");
            let shown = crate::style::visible_lines(&error);
            writeln!(std::io::stderr(), "rasp: {shown}")?;
            code = ExitCode::from(1);
        }
    } else {
        let runs = what_runs(has_a_pipeline()?);
        writeln!(std::io::stdout().lock(), "found no CI to import, so {runs}")?;
    }
    let installed = crate::hooks::install_local_ci(root, false)?;
    if code == ExitCode::SUCCESS {
        return Ok(installed);
    }
    let hooks = if installed == ExitCode::SUCCESS {
        "the hooks are set up"
    } else {
        "hooks that rasp did not write were kept, so not every hook is set up"
    };
    let runs = what_runs(has_a_pipeline()?);
    writeln!(
        std::io::stderr(),
        "no CI was imported, hence exit code 1; {hooks}, and {runs}"
    )?;
    Ok(code)
}

fn before_push(loaded: &Loaded, args: &mut CiArgs) -> Result<ExitCode> {
    for wanted in push::wanted(loaded)? {
        let records = wanted.target == DEFAULT_PIPELINE
            && record::is_wanted(loaded, args.record)
            && record::can_record(loaded, args.selection.config.as_deref())?;
        args.selection.affected = wanted.base.filter(|_| !records);
        let code = local(loaded, wanted.target, args, records)?;
        if code != ExitCode::SUCCESS {
            if std::env::var_os("RASP_HOOK").is_some() {
                writeln!(
                    std::io::stdout().lock(),
                    "the push is stopped; to push anyway, set RASP_SKIP_HOOKS=pre-push"
                )?;
            }
            return Ok(code);
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn chosen(loaded: &Loaded, jobs: &[String]) -> Result<Vec<String>> {
    let mut names = Vec::new();
    for job in jobs {
        let tasks = &loaded.config.tasks;
        let from_source =
            |source: &String| source.split_once('#').is_some_and(|(_, name)| name == job);
        let is_a_step = Step::from_name(job).is_some();
        let in_pipeline = pipeline::pipeline_tasks(&loaded.config, DEFAULT_PIPELINE).contains(job);
        let is_own = tasks
            .get(job)
            .map_or(is_a_step && in_pipeline, |task| task.source.is_none());
        let found: Vec<String> = if is_own {
            vec![job.clone()]
        } else {
            tasks
                .iter()
                .filter(|(name, task)| {
                    *name == job || task.source.as_ref().is_some_and(from_source)
                })
                .map(|(name, _)| name.clone())
                .collect()
        };
        if found.is_empty() && !is_a_step && !in_pipeline {
            let mut known = pipeline::pipeline_tasks(&loaded.config, DEFAULT_PIPELINE);
            for (name, task) in tasks {
                if task.source.is_some() && !task.setup && !known.contains(name) {
                    known.push(name.clone());
                }
            }
            bail!("no job named `{job}`; there are {}", known.join(", "));
        }
        for name in if found.is_empty() {
            vec![job.clone()]
        } else {
            found
        } {
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    Ok(names)
}

fn local(loaded: &Loaded, target: &str, args: &CiArgs, records: bool) -> Result<ExitCode> {
    let only = chosen(loaded, &args.jobs)?;
    let graph = pipeline::build(
        loaded,
        target,
        &only,
        &args.selection,
        args.options.stops_early(),
    )?;
    if let Some(base) = args
        .selection
        .affected
        .as_deref()
        .filter(|_| graph.nodes.is_empty())
    {
        writeln!(
            pipeline::stdout(),
            "no package with a task in {target} changed since {base}, so nothing runs; `rasp ci` runs everything"
        )?;
    }
    let detail = if args.verbose {
        Detail::Everything
    } else {
        Detail::Failures
    };
    let config = args.selection.config.as_deref();
    let pipeline = pipeline::pipeline_tasks(&loaded.config, DEFAULT_PIPELINE);
    let is_of_it = target == DEFAULT_PIPELINE && only.iter().all(|name| pipeline.contains(name));
    let is_whole = is_of_it && only.is_empty() && args.selection.affected.is_none();
    let before = (is_of_it && (records || record::has_any(&loaded.root)))
        .then(|| record::Snapshot::take(loaded, config));
    let hooks = managed_in(&loaded.root);
    let vigil = (records && is_whole).then(|| record::watch(loaded));
    let done = pipeline::execute("rasp ci", &graph, loaded, &args.options, detail)?;
    match before {
        Some(Ok(before)) if !done.passed() => record::take_back(&before, loaded, records)?,
        Some(before) if done.passed() => {
            if let Some(vigil) = vigil {
                record::keep(before, vigil, loaded, config, args.push)?;
            }
        }
        _ => {}
    }
    replaced_hooks(&hooks, &loaded.root)?;
    summary(&graph, &done)?;
    done.report("rasp ci", &graph, &args.options)?;
    Ok(done.exit_code())
}

fn replaced_hooks(before: &[String], root: &Path) -> Result<()> {
    if before.is_empty() {
        return Ok(());
    }
    let now = managed_in(root);
    let gone: Vec<&str> = before
        .iter()
        .filter(|name| !now.contains(name))
        .map(String::as_str)
        .collect();
    if !gone.is_empty() {
        writeln!(
            pipeline::stdout(),
            "note: a task replaced the {} hook of rasp, so git no longer runs it; put it back with `rasp hooks install --force`",
            gone.join(" and ")
        )?;
    }
    Ok(())
}

fn in_turn(args: &CiArgs) -> Result<(Loaded, Option<File>)> {
    let config = args.selection.config.as_deref();
    let loaded = pipeline::load(config)?;
    drop(chosen(&loaded, &args.jobs)?);
    let turn = turn(&loaded.root)?;
    if turn.has_waited {
        return Ok((pipeline::load(config)?, turn.lock));
    }
    Ok((loaded, turn.lock))
}

#[derive(Default)]
pub(crate) struct Turn {
    lock: Option<File>,
    has_waited: bool,
}

pub(crate) fn turn(root: &Path) -> Result<Turn> {
    if pipeline::is_inside_a_run() {
        return Ok(Turn::default());
    }
    let lock = pipeline::prepared_cache(root).and_then(|folder| {
        Ok(File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(folder.join(LOCK))?)
    });
    let Ok(lock) = lock else {
        return Ok(Turn::default());
    };
    if !matches!(lock.try_lock(), Err(TryLockError::WouldBlock)) {
        return Ok(Turn {
            lock: Some(lock),
            has_waited: false,
        });
    }
    writeln!(
        pipeline::stdout(),
        "another `rasp ci` is running in this project, or a deployment; this one starts when it is done"
    )?;
    lock.lock().context("cannot wait for the other run")?;
    Ok(Turn {
        lock: Some(lock),
        has_waited: true,
    })
}

fn hint(loaded: &Loaded) -> Result<()> {
    if loaded.config.pipelines.contains_key(DEFAULT_PIPELINE) {
        return Ok(());
    }
    let has = |path: &str| Path::new(&loaded.root).join(path).exists();
    let Some(found) = [".github/workflows", ".gitlab-ci.yml"]
        .into_iter()
        .find(|path| has(path))
    else {
        return Ok(());
    };
    writeln!(
        pipeline::stdout(),
        "rasp.toml has no ci pipeline yet, so this runs rasp's own checks; `rasp ci import` brings in what {found} runs"
    )?;
    Ok(())
}

fn summary(graph: &Graph, done: &Done) -> Result<()> {
    let style = Style::stdout();
    let mut out = pipeline::stdout();
    let width = done
        .outcomes
        .iter()
        .map(|o| o.id.chars().count())
        .max()
        .unwrap_or(0);
    writeln!(out, "\n{}", style.bold("summary"))?;
    for index in graph.levels.iter().flatten() {
        let Some(outcome) = graph
            .nodes
            .get(*index)
            .and_then(|node| done.outcomes.iter().find(|outcome| outcome.id == node.id))
        else {
            continue;
        };
        let label = format!("{:7}", outcome.status.label());
        let label = match outcome.status {
            Status::Passed | Status::Cached => style.green(&label),
            Status::Failed => style.red(&label),
            Status::Skipped => style.dim(&label),
        };
        let time = match (&outcome.reason, outcome.status) {
            (Some(reason), _) => reason.clone(),
            (None, Status::Cached) => format!("took {} when it ran", duration(outcome.duration)),
            (None, _) => duration(outcome.duration),
        };
        writeln!(out, "  {:width$}  {label}  {time}", outcome.id)?;
    }
    let mark = if done.passed() {
        style.passed(done.has_skipped_files())
    } else {
        style.red("✗")
    };
    let failed: Vec<&str> = done
        .outcomes
        .iter()
        .filter(|o| o.status == Status::Failed)
        .map(|o| o.id.split('#').next().unwrap_or_default())
        .collect();
    if let Some(first) = failed.first() {
        writeln!(out, "run one again with `rasp ci --job {first}`")?;
    }
    writeln!(out, "{mark} {}", done.summary(graph))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::repository_of;

    #[test]
    fn reads_the_repository_of_a_remote() {
        for (url, host) in [
            ("https://github.com/acme/shop.git", "github.com"),
            ("https://user:pass@github.com/acme/shop", "github.com"),
            ("git@github.com:acme/shop.git", "github.com"),
            (
                "ssh://git@git.example.com:2222/acme/shop.git",
                "git.example.com",
            ),
        ] {
            assert_eq!(
                repository_of(url),
                Some((host.to_owned(), "acme/shop".to_owned())),
                "{url}"
            );
        }
        assert_eq!(repository_of("../shop"), None, "a local path");
    }
}

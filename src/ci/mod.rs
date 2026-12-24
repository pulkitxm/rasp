pub(crate) mod hooks;
pub(crate) mod import;
mod push;
mod receipt;
mod settings;
mod tree;

use std::io::Write as _;
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use anyhow::{Result, bail};
use clap::{Args, Subcommand};

use self::receipt::{Receipt, Slot};
use self::tree::Tree;
use crate::pipeline::config::DEFAULT_PIPELINE;
use crate::pipeline::{self, Detail, Done, Graph, Loaded, RunOptions, SelectionOptions, Status};
use crate::style::{Style, duration, plural};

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
        conflicts_with_all = ["jobs", "affected"],
        help = "Check what a push would send: the ci pipeline for what changed since the remote has it, and the release pipeline for a tag. Reads the refs git gives a pre-push hook, or compares with the upstream branch"
    )]
    push: bool,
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
        None if args.push => before_push(&mut args),
        None => {
            let loaded = pipeline::load(args.selection.config.as_deref())?;
            hint(&loaded)?;
            local(&loaded, DEFAULT_PIPELINE, &args)
        }
    }
}

pub(crate) fn set_up(root: &Path) -> Result<ExitCode> {
    if import::has_something(root)? {
        _ = import::import(root, &[], false)?;
    } else {
        writeln!(
            std::io::stdout().lock(),
            "found no CI to import, so `rasp ci` runs rasp's own checks until rasp.toml has a ci pipeline"
        )?;
    }
    crate::hooks::install_local_ci(false)
}

fn before_push(args: &mut CiArgs) -> Result<ExitCode> {
    let loaded = pipeline::load(args.selection.config.as_deref())?;
    for wanted in push::wanted(&loaded)? {
        args.selection.affected = wanted.base;
        let code = local(&loaded, wanted.target, args)?;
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
        let found: Vec<String> = if tasks.contains_key(job) {
            vec![job.clone()]
        } else {
            tasks
                .iter()
                .filter(|(_, task)| task.source.as_ref().is_some_and(from_source))
                .map(|(name, _)| name.clone())
                .collect()
        };
        let is_listed = pipeline::pipeline_tasks(&loaded.config, DEFAULT_PIPELINE).contains(job);
        if found.is_empty() && !is_listed {
            let known: Vec<String> = pipeline::pipeline_tasks(&loaded.config, DEFAULT_PIPELINE);
            bail!(
                "no job named `{job}`; the ci pipeline has {}",
                known.join(", ")
            );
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

fn passed_whole(
    loaded: &Loaded,
    target: &str,
    only: &[String],
    args: &CiArgs,
    tree: &Tree,
) -> Result<Option<Receipt>> {
    let whole = SelectionOptions {
        affected: None,
        ..args.selection.clone()
    };
    let graph = pipeline::build(loaded, target, only, &whole, args.options.stops_early())?;
    Ok(Slot::new(&graph, loaded, tree)?.load())
}

fn local(loaded: &Loaded, target: &str, args: &CiArgs) -> Result<ExitCode> {
    let only = chosen(loaded, &args.jobs)?;
    let graph = pipeline::build(
        loaded,
        target,
        &only,
        &args.selection,
        args.options.stops_early(),
    )?;
    let uses_receipts = !args.options.no_cache;
    let before = tree::of(&loaded.root);
    let slot = match (&before, uses_receipts) {
        (Ok(tree), true) => Some(Slot::new(&graph, loaded, tree)?),
        _ => None,
    };
    if !args.options.force
        && let (Some(slot), Ok(tree)) = (&slot, &before)
    {
        let known = match slot.load() {
            None if args.selection.affected.is_some() => {
                passed_whole(loaded, target, &only, args, tree)?
            }
            known => known,
        };
        if let Some(receipt) = known {
            return already(&receipt, args, &graph);
        }
    }
    let detail = if args.verbose {
        Detail::Everything
    } else {
        Detail::Failures
    };
    let done = pipeline::execute("rasp ci", &graph, loaded, &args.options, detail)?;
    if let (Some(slot), Ok(before)) = (&slot, &before) {
        if done.passed() {
            if tree::of(&loaded.root).is_ok_and(|after| after == *before) {
                slot.store(graph.nodes.len(), done.elapsed)?;
            }
        } else {
            slot.forget();
        }
    }
    summary(&graph, &done)?;
    done.report("rasp ci", &graph, &args.options)?;
    Ok(done.exit_code())
}

fn already(receipt: &Receipt, args: &CiArgs, graph: &Graph) -> Result<ExitCode> {
    let style = Style::stdout();
    let age = Duration::from_secs(receipt::now().saturating_sub(receipt.finished));
    writeln!(
        std::io::stdout().lock(),
        "{} {}",
        style.green("✓"),
        format_args!(
            "the {} pipeline passed for exactly these files {} ago ({} in {}), nothing to run; --force runs it again",
            graph.name,
            rough(age),
            plural(receipt.tasks, "task"),
            duration(Duration::from_millis(receipt.took_ms))
        )
    )?;
    let done = Done::known(graph);
    done.report("rasp ci", graph, &args.options)?;
    Ok(ExitCode::SUCCESS)
}

fn rough(age: Duration) -> String {
    let minutes = age.as_secs().div_euclid(60);
    match minutes {
        0 => format!("{}s", age.as_secs()),
        1..=59 => format!("{minutes}m"),
        _ => format!("{}h", minutes.div_euclid(60)),
    }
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
        std::io::stdout().lock(),
        "rasp.toml has no ci pipeline yet, so this runs rasp's own checks; `rasp ci import` brings in what {found} runs"
    )?;
    Ok(())
}

fn summary(graph: &Graph, done: &Done) -> Result<()> {
    let style = Style::stdout();
    let mut out = std::io::stdout().lock();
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
        style.green("✓")
    } else {
        style.red("✗")
    };
    writeln!(out, "{mark} {}", done.summary(graph))?;
    let failed: Vec<&str> = done
        .outcomes
        .iter()
        .filter(|o| o.status == Status::Failed)
        .map(|o| o.id.split('#').next().unwrap_or_default())
        .collect();
    if let Some(first) = failed.first() {
        writeln!(out, "run one again with `rasp ci --job {first}`")?;
    }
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

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::io::{IsTerminal, Read, Write};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand};

use crate::agents::{self, hook};
use crate::config;
use crate::diagnostic::{Diagnostic, Severity};
use crate::engine::{self, Request};
use crate::files::{self, FilesArgs};
use crate::fmt;
use crate::hooks;
use crate::i18n;
use crate::loc::{self, LocArgs};
use crate::memory::Memory;
use crate::output::{self, Format};
use crate::oxlint;
use crate::pipeline;
use crate::progress::Spinner;
use crate::python::{self, Unreadable};
use crate::ruff_capture;
use crate::rules::{self, CATALOG};
use crate::skipped::Skipped;
use crate::spell;
use crate::strict;
use crate::style::{Style, plural, thousands};
use crate::survey::{Follow, Languages, Survey, Surveys, Trail};
use crate::tools;
use crate::workspaces;

mod again;

use again::Python;

#[derive(Debug, Parser)]
#[command(
    name = "rasp",
    version,
    about = "One fast binary that keeps any project clean",
    propagate_version = true,
    args_conflicts_with_subcommands = true
)]
pub(crate) struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
    #[command(flatten)]
    check: CheckArgs,
}

#[derive(Debug, Subcommand)]
enum Command {
    #[command(about = "Run the native checks (the default command)")]
    Check(CheckArgs),
    #[command(about = "List every rule with its default levels")]
    Rules {
        #[arg(long)]
        json: bool,
    },
    #[command(about = "Explain one rule")]
    Explain { rule: String },
    #[command(
        about = "Format files: Python through ruff format with full parity, everything else with the bundled formatters",
        disable_help_flag = true
    )]
    Fmt {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<OsString>,
    },
    #[command(
        about = "Lint files: Python through ruff check with full parity, JS and TS through oxlint",
        disable_help_flag = true
    )]
    Lint {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<OsString>,
    },
    #[command(
        about = "Find misspelled words, honoring the project's typos config (_typos.toml, typos.toml, .typos.toml or [tool.typos]). `--fix` corrects comments and prose, never names or strings"
    )]
    Spell(CheckArgs),
    #[command(
        about = "Print the JSON Schema for rasp.toml, or validate JSON, YAML and TOML files with `rasp schema validate`"
    )]
    Schema {
        #[command(subcommand)]
        command: Option<crate::schema::SchemaCommand>,
    },
    #[command(about = "Check environment files against a typed schema")]
    Env {
        #[command(subcommand)]
        command: crate::env::EnvCommand,
    },
    #[command(about = "Run an MCP server over stdio for coding agents")]
    Mcp,
    #[command(about = "Run as a coding agent hook, reading the hook payload on stdin")]
    Hook {
        #[arg(value_enum)]
        agent: hook::Agent,
        #[arg(value_enum)]
        event: hook::Event,
    },
    #[command(about = "Set up rasp in this project")]
    Init {
        #[arg(
            long,
            value_enum,
            value_delimiter = ',',
            num_args = 0..,
            value_name = "AGENT",
            help = "Wire hooks, MCP and the rasp skill into coding agents: claude, codex, cursor, gemini, windsurf, cline, zed, copilot, opencode, qwen or all; without a list, Claude Code plus every agent whose config directory exists"
        )]
        agents: Option<Vec<agents::setup::Target>>,
        #[arg(
            long,
            requires = "agents",
            conflicts_with = "ci",
            help = "Remove what --agents added and keep everything else in those files; without a list, for every agent"
        )]
        undo: bool,
        #[arg(
            long,
            value_enum,
            value_name = "PROVIDER",
            help = "Write a CI workflow that runs a rasp pipeline with the rasp GitHub Action"
        )]
        ci: Option<pipeline::init::Provider>,
        #[arg(
            long,
            default_value = "ci",
            requires = "ci",
            help = "Pipeline the CI workflow runs"
        )]
        pipeline: String,
        #[arg(
            long,
            requires = "ci",
            help = "Call the reusable rasp workflow instead of the action"
        )]
        reusable: bool,
        #[arg(long, requires = "ci", help = "Replace an existing workflow file")]
        force: bool,
    },
    #[command(
        about = "Search file contents with a regex, with full ripgrep parity",
        disable_help_flag = true
    )]
    Grep {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<OsString>,
    },
    #[command(
        about = "Find files and directories by name, like fd",
        args_override_self = true
    )]
    Files(Box<FilesArgs>),
    #[command(about = "Count lines of code per language, like tokei")]
    Loc(LocArgs),
    #[command(
        about = "Manage git hooks from rasp.toml, replacing husky, lefthook, pre-commit and simple-git-hooks"
    )]
    Hooks {
        #[command(subcommand)]
        command: hooks::HooksCommand,
    },
    #[command(
        about = "Import ESLint, Black, isort and Flake8 settings into the configs rasp reads"
    )]
    Config {
        #[command(subcommand)]
        command: crate::migrate::ConfigCommand,
    },
    #[command(
        about = "List monorepo packages and their dependency graph for pnpm, npm, yarn, bun, Cargo, go.work, uv, Turborepo and Nx"
    )]
    Workspaces(workspaces::WorkspacesArgs),
    #[command(
        about = "Check locale files, extract hardcoded strings, split catalogs and translate with coding agents"
    )]
    I18n {
        #[command(subcommand)]
        command: i18n::I18nCommand,
    },
    #[command(
        about = "Audit built output: Lighthouse budgets and regressions plus an offline static pass"
    )]
    Audit {
        #[command(subcommand)]
        command: crate::audit::AuditCommand,
    },
    #[command(about = "Create new things in this project")]
    New {
        #[command(subcommand)]
        command: workspaces::NewCommand,
    },
    #[command(
        about = "Run a task or pipeline from rasp.toml with dependencies, caching and parallelism (default: the ci pipeline)"
    )]
    Run(pipeline::RunArgs),
    #[command(about = "Print the task graph a run would execute and what is cached")]
    Plan(pipeline::PlanArgs),
    #[command(about = "List the tasks and pipelines defined in rasp.toml and the built-in steps")]
    Tasks,
    #[command(
        about = "Find unused files, exports, dependencies and dead code in JS/TS (like knip), Python (like vulture and deptry) and Rust (like cargo-machete)"
    )]
    Deadcode(Box<crate::deadcode::DeadcodeArgs>),
    #[command(
        about = "Score the project's health from the official rule packs: native checks, oxlint, ruff and SwiftLint, by category",
        args_conflicts_with_subcommands = true
    )]
    Doctor(Box<crate::doctor::DoctorArgs>),
    #[command(about = "Inspect or clear the task cache and the per-file result cache")]
    Cache {
        #[command(subcommand)]
        command: CacheCommand,
    },
    #[command(about = "Print the licenses of rasp and of the third-party software in it")]
    Licenses,
}

#[derive(Debug, Subcommand)]
enum CacheCommand {
    #[command(about = "Show how many file results are cached and how much space they use")]
    Stats {
        #[arg(long, help = "Report every repository, not just this one")]
        all: bool,
        #[arg(long)]
        json: bool,
    },
    #[command(about = "Delete cached task results and per-file results")]
    Clean {
        #[arg(long, help = "Delete per-file results for every repository")]
        all: bool,
    },
}

#[derive(Debug, Args, Clone)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent CLI flags map naturally to bools"
)]
pub(crate) struct CheckArgs {
    #[arg(help = "Files or directories to check, defaults to the project root")]
    paths: Vec<PathBuf>,
    #[arg(
        long,
        help = "Apply safe fixes in place; exit 1 when a file with a problem has to stay as it is"
    )]
    fix: bool,
    #[arg(
        long,
        value_enum,
        help = "Output format, defaults to pretty, or github inside GitHub Actions"
    )]
    format: Option<Format>,
    #[arg(long, num_args = 0..=1, default_missing_value = "HEAD", value_name = "REF", help = "Only check files changed since REF (default HEAD) plus untracked files")]
    changed: Option<String>,
    #[arg(long, help = "Only check files staged in git")]
    staged: bool,
    #[arg(long, num_args = 0..=1, default_missing_value = "HEAD", value_name = "REF", help = "Only check workspace packages changed since REF (default HEAD) and the packages that depend on them")]
    affected: Option<String>,
    #[arg(long = "rule", value_name = "ID", help = "Only run these rules")]
    rules: Vec<String>,
    #[arg(long, help = "Path to a rasp.toml")]
    config: Option<PathBuf>,
    #[arg(long, help = "Exit non-zero when warnings are found")]
    deny_warnings: bool,
    #[arg(
        long,
        help = "Exit 2 when a file that should have been checked was not"
    )]
    strict: bool,
    #[arg(
        long,
        short,
        help = "Print only the problem count; machine formats print in full"
    )]
    quiet: bool,
}

impl Command {
    const fn is_gate(&self) -> bool {
        match self {
            Self::Check(_) | Self::Lint { .. } | Self::Spell(_) | Self::Fmt { .. } => true,
            Self::Deadcode(args) => !args.no_exit_code,
            Self::I18n { command } => matches!(command, i18n::I18nCommand::Check(_)),
            _ => false,
        }
    }
}

pub(crate) struct Finished {
    pub(crate) code: ExitCode,
    pub(crate) gate: bool,
}

pub(crate) fn run() -> Result<Finished> {
    let cli = Cli::parse();
    let gate = cli.command.as_ref().is_none_or(Command::is_gate);
    dispatch(cli).map(|code| Finished { code, gate })
}

fn dispatch(cli: Cli) -> Result<ExitCode> {
    match cli.command {
        None => diagnose(&cli.check, "checking files", Gone::Check, engine::run),
        Some(Command::Check(args)) => diagnose(&args, "checking files", Gone::Check, engine::run),
        Some(Command::Lint { args }) => {
            crate::slash::relay("lint", &args)?.map_or_else(|| lint_files(args), Ok)
        }
        Some(Command::Spell(args)) => diagnose(&args, "spell checking", Gone::Spell, spell::run),
        Some(Command::Fmt { args }) => format_files(args),
        Some(Command::Rules { json }) => list_rules(json),
        Some(Command::Explain { rule }) => explain(&rule),
        Some(Command::Licenses) => print_licenses(),
        Some(Command::Mcp) => agents::mcp_server::serve(),
        Some(Command::Hook { agent, event }) => hook::run(agent, event),
        Some(Command::Init {
            agents,
            undo,
            ci,
            pipeline,
            reusable,
            force,
        }) => {
            let cwd = std::env::current_dir()?;
            let root = git_toplevel(&cwd).unwrap_or(cwd);
            if agents.is_none() && ci.is_none() {
                let config = config::load(&root, None)?.config;
                return tools::init(&root, &config::Home::of(&root, config)?);
            }
            let agents_code = if let Some(targets) = &agents {
                agents::setup::run(&root, targets, undo)?
            } else {
                ExitCode::SUCCESS
            };
            ci.map_or_else(
                || Ok(agents_code),
                |provider| pipeline::init::run(&root, provider, &pipeline, reusable, force),
            )
        }
        Some(Command::Schema {
            command: Some(command),
        }) => crate::schema::command(command),
        Some(Command::Env { command }) => crate::env::command(command),
        Some(Command::Schema { command: None }) => {
            let mut out = std::io::stdout().lock();
            out.write_all(config::schema_text().as_bytes())?;
            crate::footer::say_beside_data("Printed the rasp.toml schema");
            Ok(ExitCode::SUCCESS)
        }
        Some(Command::Grep { args }) => Ok(grep(args)),
        Some(Command::Files(args)) => Ok(files::run(*args)),
        Some(Command::Loc(args)) => loc::run(&args),
        Some(Command::Hooks { command }) => hooks::command(command),
        Some(Command::Config { command }) => crate::migrate::command(&command),
        Some(Command::Workspaces(args)) => workspaces::run(&args),
        Some(Command::New { command }) => workspaces::new_command(command),
        Some(Command::Run(args)) => pipeline::run(&args),
        Some(Command::Plan(args)) => pipeline::plan(&args),
        Some(Command::Tasks) => pipeline::list(),
        Some(Command::Deadcode(args)) => crate::deadcode::run(&args),
        Some(Command::Doctor(args)) => crate::doctor::run(&args),
        Some(Command::Cache {
            command: CacheCommand::Clean { all },
        }) => cache_clean(all),
        Some(Command::Cache {
            command: CacheCommand::Stats { all, json },
        }) => cache_stats(all, json),
        Some(Command::I18n { command }) => i18n::command(command),
        Some(Command::Audit { command }) => crate::audit::command(command),
    }
}

pub(crate) fn grep(args: Vec<OsString>) -> ExitCode {
    let tally = std::io::stderr().is_terminal();
    let code = rasp_grep::main(args, env!("CARGO_PKG_VERSION"), tally);
    if let Some(found) = rasp_grep::tally() {
        crate::footer::say_beside_data(match found {
            rasp_grep::Tally::Matches { matches, files } => format!(
                "Found {} {} in {}",
                thousands(usize::try_from(matches).unwrap_or(usize::MAX)),
                if matches == 1 { "match" } else { "matches" },
                plural(usize::try_from(files).unwrap_or(usize::MAX), "file")
            ),
            rasp_grep::Tally::Files(files) => format!(
                "Found {}",
                plural(usize::try_from(files).unwrap_or(usize::MAX), "file")
            ),
        });
        crate::footer::finish();
    }
    code
}

fn project_root() -> Result<PathBuf> {
    let cwd = crate::canonical::working_folder()?;
    let loaded = config::load(&cwd, None)?;
    Ok(loaded.root.canonicalize().unwrap_or(loaded.root))
}

fn cache_clean(all: bool) -> Result<ExitCode> {
    let root = project_root()?;
    let left = crate::cache::finish_removals(&root, &pipeline::cache_dir(&root));
    let (tasks, tasks_removed) = pipeline::clean(&root)?;
    let cleaned = crate::cache::clean(&root, all)?;
    let mut out = std::io::stdout().lock();
    if crate::cache::configured_dir(&root).is_some() {
        if !tasks_removed && cleaned.removed.is_none() {
            writeln!(out, "no cache at {}", tasks.display())?;
        } else if tasks.exists() {
            writeln!(
                out,
                "removed the cache of this project from {}",
                tasks.display()
            )?;
        } else {
            writeln!(out, "removed {}", tasks.display())?;
        }
    } else {
        if tasks_removed {
            writeln!(out, "removed {}", tasks.display())?;
        } else {
            writeln!(out, "no cache at {}", tasks.display())?;
        }
        match cleaned.removed {
            Some(dir) => writeln!(out, "removed {}", dir.display())?,
            None => writeln!(out, "no file results cached")?,
        }
    }
    if let Some(dir) = cleaned.cargo {
        writeln!(out, "removed cargo builds in {}", dir.display())?;
    }
    if let Some(dir) = cleaned.ruff {
        writeln!(out, "removed ruff's cache in {}", dir.display())?;
    }
    if cleaned.stale > 0 {
        writeln!(out, "removed results of {}", gone_projects(cleaned.stale))?;
    }
    left?;
    crate::footer::say("Cleaned the cache");
    Ok(ExitCode::SUCCESS)
}

fn cache_stats(all: bool, json: bool) -> Result<ExitCode> {
    let root = project_root()?;
    let limit = crate::cache::max_bytes()?;
    let stats = crate::cache::stats(&root, all);
    let mut out = std::io::stdout().lock();
    let dir = crate::cache::base_dir(&root).map(|base| {
        if all {
            base
        } else {
            base.join(crate::cache::repo_key(&root))
        }
    });
    if json {
        let tools: serde_json::Map<String, serde_json::Value> = stats
            .tools
            .iter()
            .map(|(tool, entries, bytes)| {
                (
                    tool.clone(),
                    serde_json::json!({ "entries": entries, "bytes": bytes }),
                )
            })
            .collect();
        serde_json::to_writer_pretty(
            &mut out,
            &serde_json::json!({
                "dir": dir.map(|d| d.display().to_string()),
                "repos": stats.repos,
                "entries": stats.entries,
                "bytes": stats.bytes,
                "tools": tools,
                "cargo_builds": { "count": stats.cargo_builds, "bytes": stats.cargo_bytes },
                "ruff_bytes": stats.ruff_bytes,
                "limit": { "bytes": limit, "used": stats.every_repo_bytes },
                "stale_repos": stats.stale,
            }),
        )?;
        writeln!(out)?;
        return Ok(ExitCode::SUCCESS);
    }
    let width = stats
        .tools
        .iter()
        .map(|(tool, _, _)| tool.len())
        .chain([9])
        .max()
        .unwrap_or(9);
    let label = |name: &str| format!("{name:<width$}");
    if let Some(dir) = dir {
        writeln!(out, "{} {}", label("cache"), dir.display())?;
    }
    if all {
        writeln!(out, "{} {}", label("repos"), stats.repos)?;
    }
    for (tool, entries, bytes) in &stats.tools {
        writeln!(
            out,
            "{} {}, {}",
            label(tool),
            plural(*entries, "file"),
            human_bytes(*bytes)
        )?;
    }
    writeln!(
        out,
        "{} {}, {}",
        label("total"),
        plural(stats.entries, "file"),
        human_bytes(stats.bytes)
    )?;
    match limit {
        Some(bytes) => writeln!(
            out,
            "{} {}, all projects use {}; set {} to change it",
            label("limit"),
            human_bytes(bytes),
            human_bytes(stats.every_repo_bytes),
            crate::cache::MAX_SIZE_ENV
        )?,
        None => writeln!(
            out,
            "{} none, all projects use {}",
            label("limit"),
            human_bytes(stats.every_repo_bytes)
        )?,
    }
    if stats.cargo_builds > 0 {
        writeln!(
            out,
            "{} {} {}, {}, removed by rasp cache clean",
            label("cargo"),
            stats.cargo_builds,
            if stats.cargo_builds == 1 {
                "build"
            } else {
                "builds"
            },
            human_bytes(stats.cargo_bytes)
        )?;
    }
    if stats.ruff_bytes > 0 {
        writeln!(
            out,
            "{} {}, removed by rasp cache clean",
            label("ruff"),
            human_bytes(stats.ruff_bytes)
        )?;
    }
    if stats.stale > 0 {
        writeln!(
            out,
            "{} {}, removed by rasp cache clean",
            label("stale"),
            gone_projects(stats.stale)
        )?;
    }
    crate::footer::say("Measured the cache");
    Ok(ExitCode::SUCCESS)
}

fn gone_projects(count: usize) -> String {
    if count == 1 {
        "1 project that no longer exists".to_owned()
    } else {
        format!("{count} projects that no longer exist")
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a byte count only needs one decimal for display"
)]
fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KiB", "MiB", "GiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    let name = UNITS.get(unit).copied().unwrap_or("B");
    if unit == 0 {
        format!("{bytes} {name}")
    } else {
        format!("{value:.1} {name}")
    }
}

pub(crate) fn git_toplevel(dir: &Path) -> Result<PathBuf> {
    hooks::git::work_tree(dir).or_else(|error| {
        if format!("{error:#}").contains("not a git repository") {
            bail!("not inside a git repository")
        }
        Err(error)
    })
}

#[derive(Debug, Clone, Copy)]
enum Gone {
    Check,
    Spell,
    Lint,
    Format,
}

impl Gone {
    fn covers(self, path: &Path) -> bool {
        let name = path.file_name().and_then(|name| name.to_str());
        match self {
            Self::Check | Self::Spell => !engine::skip_by_name(&crate::slash::path(path)),
            Self::Lint => {
                python::is_python(path)
                    || oxlint::is_lintable(path)
                    || tools::linter(path).is_some()
            }
            Self::Format => {
                python::is_python(path)
                    || name.is_some_and(|name| fmt::Kind::detect(name).is_some())
                    || tools::missing::formatter(path).is_some()
            }
        }
    }
}

fn is_file_of(top: &Path, file: &Path) -> bool {
    file.symlink_metadata().is_ok_and(|found| found.is_file())
        && !file
            .ancestors()
            .skip(1)
            .take_while(|folder| *folder != top)
            .any(Path::is_symlink)
}

fn staged_on_disk(
    root: &Path,
    tree: &config::Tree,
    paths: &[PathBuf],
    command: Gone,
) -> Result<()> {
    let top = git_toplevel(root)?;
    let top = top.canonicalize().unwrap_or(top);
    let vendored = tree.home(root)?.config.files.vendored;
    let excluded = |file: &Path| {
        file.parent()
            .is_some_and(|dir| tree.home(dir).is_ok_and(|home| home.excludes(file)))
    };
    let gone: Vec<PathBuf> = crate::selection::staged_files(&top)?
        .into_iter()
        .filter(|file| {
            !is_file_of(&top, file)
                && !crate::selection::is_out_of_reach(file)
                && if paths.is_empty() {
                    file.starts_with(root)
                } else {
                    paths.iter().any(|path| file.starts_with(path))
                }
                && !excluded(file)
                && command.covers(file)
        })
        .collect();
    if gone.is_empty() {
        return Ok(());
    }
    let entries = hooks::git::index(&top)?;
    if hooks::git::is_elsewhere(&top, &entries) {
        writeln!(
            rasp_write::stderr().lock(),
            "warning: {}: files that git lists are not here, so GIT_DIR belongs to another folder and staged files may be unchecked",
            crate::skipped::shown(&top)
        )?;
        return Ok(());
    }
    let mut missed = None;
    for file in gone {
        let entry = entries.get(&file).copied().unwrap_or_default();
        if !entry.regular {
            continue;
        }
        let replaced = file.symlink_metadata().is_ok();
        let reason = if replaced {
            "is staged as a file, but a link or a folder is in its place"
        } else {
            "is staged but not on disk"
        };
        crate::skipped::report(&file, &format!("it {reason}"));
        let certain = missed.is_none()
            && matches!(command, Gone::Check)
            && !entry.absent_on_purpose
            && !engine::may_be_ignored(&top, &file, vendored)
            && !hooks::git::ignored_or_filtered(&top, &file)?
            && hooks::git::staged(&top, &file).is_ok_and(|bytes| engine::decode(bytes).is_some());
        if certain {
            missed = Some(format!("{} {reason}", crate::skipped::shown(&file)));
        }
    }
    if let Some(file) = missed {
        bail!("{file}, so it cannot be checked; bring the file back or unstage it");
    }
    Ok(())
}

fn selection(
    root: &Path,
    staged: bool,
    changed: Option<&str>,
    affected: Option<&str>,
) -> Result<Option<HashSet<PathBuf>>> {
    let selected = select(root, staged, changed, affected)?;
    if let Some(selected) = &selected {
        crate::skipped::limit_to(selected);
    }
    Ok(selected)
}

fn select(
    root: &Path,
    staged: bool,
    changed: Option<&str>,
    affected: Option<&str>,
) -> Result<Option<HashSet<PathBuf>>> {
    let scoped = match affected {
        Some(base) => match workspaces::affected_files(root, base)? {
            Some(files) => Some(files),
            None if !staged && changed.is_none() => return Ok(None),
            None => None,
        },
        None => None,
    };
    if !staged && changed.is_none() {
        return Ok(scoped);
    }
    let top = real_toplevel(root)?;
    let mut selected = HashSet::new();
    if staged {
        selected.extend(crate::selection::staged(&top)?);
    }
    if let Some(base) = changed {
        selected.extend(crate::selection::changed(&top, base)?);
    }
    Ok(Some(match scoped {
        Some(scoped) => selected.intersection(&scoped).cloned().collect(),
        None => selected,
    }))
}

pub(crate) fn real_toplevel(dir: &Path) -> Result<PathBuf> {
    let top = git_toplevel(dir)?;
    Ok(top.canonicalize().unwrap_or(top))
}

#[derive(Debug)]
struct Scope {
    root: PathBuf,
    tree: config::Tree,
    paths: Vec<PathBuf>,
    only: Option<HashSet<PathBuf>>,
}

fn scope(
    gone: Gone,
    config_path: Option<&Path>,
    paths: &[PathBuf],
    staged: bool,
    changed: Option<&str>,
    affected: Option<&str>,
) -> Result<Scope> {
    let cwd = crate::canonical::working_folder()?;
    let loaded = config::load(&cwd, config_path)?;
    let root = loaded.root.canonicalize().unwrap_or(loaded.root);
    let mut canonical = crate::canonical::Canonical::default();
    let paths = paths
        .iter()
        .map(|p| {
            canonical
                .path(&cwd.join(p))
                .with_context(|| format!("no such path {}", p.display()))
        })
        .collect::<Result<Vec<_>>>()?;
    let tree = config::Tree::new(&root, config_path)?;
    if staged {
        staged_on_disk(&root, &tree, &paths, gone)?;
    }
    let only = selection(&root, staged, changed, affected)?;
    Ok(Scope {
        root,
        tree,
        paths,
        only,
    })
}

type Engine = fn(&Request<'_>, &(dyn Fn(usize) + Sync)) -> Result<engine::Outcome>;

fn diagnose(args: &CheckArgs, label: &str, gone: Gone, run: Engine) -> Result<ExitCode> {
    refuse_special(&args.paths)?;
    let scope = scope(
        gone,
        args.config.as_deref(),
        &args.paths,
        args.staged,
        args.changed.as_deref(),
        args.affected.as_deref(),
    )?;
    let format = args.format.unwrap_or_else(|| {
        if std::env::var_os("GITHUB_ACTIONS").is_some() {
            Format::Github
        } else {
            Format::Pretty
        }
    });
    let spinner = Spinner::start(label, format == Format::Pretty && !args.quiet);
    let request = Request {
        root: &scope.root,
        tree: &scope.tree,
        paths: scope.paths,
        only: scope.only,
        fix: args.fix,
        rule_filter: args.rules.clone(),
    };
    let outcome = run(&request, &|done| spinner.files(done))?;
    spinner.finish();
    let mut err = rasp_write::stderr().lock();
    for note in &outcome.notes {
        writeln!(err, "warning: {note}")?;
    }
    for failure in &outcome.failed {
        writeln!(err, "rasp: {}", failure.message)?;
    }
    drop(err);
    if args.fix {
        crate::keep::note_findings(&scope.root, &outcome.diagnostics, !args.quiet);
    }
    let mut out = std::io::BufWriter::new(rasp_write::stdout().lock());
    if args.quiet {
        output::render_quiet(&mut out, format, &outcome, &scope.root.to_string_lossy())?;
    } else {
        output::render(&mut out, format, &outcome, &scope.root.to_string_lossy())?;
    }
    out.flush()?;
    let home = scope.tree.home(&scope.root)?;
    let config = &home.config;
    let configured = match gone {
        Gone::Spell => config.spell.strict,
        _ => config.check.strict,
    };
    let strict = strict::requested(args.strict, configured);
    let unchecked = strict::conclude(&outcome.skipped, strict, args.quiet)?;
    if unchecked || !outcome.failed.is_empty() {
        return Ok(ExitCode::from(2));
    }
    let failed = outcome.count(Severity::Error) > 0
        || (args.deny_warnings && outcome.count(Severity::Warn) > 0);
    Ok(if failed {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

#[derive(Debug, Default, Clone)]
struct Extras {
    staged: bool,
    changed: Option<String>,
    affected: Option<String>,
    online: bool,
    strict: bool,
    rest: Vec<OsString>,
}

impl Extras {
    const fn scoped(&self) -> bool {
        self.staged || self.changed.is_some() || self.affected.is_some()
    }
}

fn optional_ref(args: &mut std::iter::Peekable<std::vec::IntoIter<OsString>>) -> String {
    args.next_if(|next| next.to_str().is_some_and(|text| !text.starts_with('-')))
        .and_then(|next| next.into_string().ok())
        .unwrap_or_else(|| "HEAD".to_owned())
}

fn extras(raw: Vec<OsString>) -> Extras {
    let mut out = Extras::default();
    let mut args = raw.into_iter().peekable();
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--") => {
                out.rest.push(arg);
                out.rest.extend(args);
                break;
            }
            Some("--staged") => out.staged = true,
            Some("--online") => out.online = true,
            Some("--strict") => out.strict = true,
            Some("--changed") => out.changed = Some(optional_ref(&mut args)),
            Some(text) if let Some(base) = text.strip_prefix("--changed=") => {
                out.changed = Some(base.to_owned());
            }
            Some("--affected") => out.affected = Some(optional_ref(&mut args)),
            Some(text) if let Some(base) = text.strip_prefix("--affected=") => {
                out.affected = Some(base.to_owned());
            }
            _ => out.rest.push(arg),
        }
    }
    out
}

#[derive(Debug)]
struct Prepared {
    root: PathBuf,
    tree: Arc<config::Tree>,
    paths: Vec<PathBuf>,
    only: Option<HashSet<PathBuf>>,
    invocation: Option<python::Invocation>,
    ruff_args: Vec<OsString>,
    overrides: Vec<String>,
    unreadable: Vec<Unreadable>,
    memory: Option<(Arc<Memory>, Trail)>,
    home: Arc<config::Home>,
}

impl Prepared {
    fn typed(&self) -> &[PathBuf] {
        if self.only.is_some() {
            &[]
        } else {
            &self.paths
        }
    }
}

#[derive(Debug, Clone)]
struct Setup {
    extras: Extras,
    cwd: PathBuf,
    root: PathBuf,
    tree: Arc<config::Tree>,
    home: Arc<config::Home>,
    overrides: Vec<String>,
    unreadable: Vec<Unreadable>,
    surveys: Surveys,
    memory: Option<Arc<Memory>>,
    stdin: bool,
}

struct Opened {
    extras: Extras,
    cwd: PathBuf,
    root: PathBuf,
    config: config::Config,
}

impl Setup {
    fn survey(&self, targets: &[PathBuf]) -> Arc<Survey> {
        self.surveys.of(targets, self.home.config.files.vendored)
    }

    fn languages(&self, targets: &[PathBuf]) -> Languages {
        if targets.iter().all(|target| target.exists())
            && let Some(found) = self.survey(targets).languages()
        {
            return found;
        }
        languages(targets)
    }

    fn flag(&self, name: &str) -> bool {
        self.extras.rest.iter().any(|arg| arg == name)
    }

    fn tell_what_to_name(&self) {
        if self.exits_zero() {
            crate::keep::forgive();
        }
    }

    fn exits_zero(&self) -> bool {
        self.flag("--exit-zero") || self.flag("-e")
    }

    fn add_reported(&self, skipped: &mut Vec<Skipped>) {
        skipped.extend(crate::skipped::reported(&self.root));
        skipped.sort();
        skipped.dedup_by(|left, right| left.path == right.path);
    }

    fn refuses(&self, skipped: &[Skipped]) -> Result<bool> {
        let strict = strict::requested(self.extras.strict, self.home.config.lint.strict);
        strict::conclude(skipped, strict, self.flag("-q") || self.flag("--quiet"))
    }

    fn forgiven(&self, code: u8) -> u8 {
        if code == 1 && self.exits_zero() {
            0
        } else {
            code
        }
    }

    fn settle(&self, script: oxlint::Finished) -> u8 {
        match script {
            oxlint::Finished::Broken if self.exits_zero() => 2,
            oxlint::Finished::Broken => 1,
            oxlint::Finished::Linted(code) => self.forgiven(code),
        }
    }
}

fn subject(rest: &[OsString], cwd: &Path) -> Option<PathBuf> {
    const STDIN: &str = "--stdin-filename";
    let mut args = rest.iter();
    let mut path = None;
    while let Some(arg) = args.next() {
        let text = arg.to_str().unwrap_or_default();
        if text == STDIN {
            path = args.next().map(PathBuf::from);
        } else if let Some(value) = text.strip_prefix(STDIN).and_then(|t| t.strip_prefix('=')) {
            path = Some(PathBuf::from(value));
        } else if text == "--range" || text.starts_with("--range=") {
            path = path.or_else(|| named(rest, cwd).pop());
        }
    }
    let dir = engine::without_parents(&cwd.join(path?))
        .parent()?
        .to_path_buf();
    Some(dir.canonicalize().unwrap_or(dir))
}

fn open(raw: Vec<OsString>) -> Result<Opened> {
    let extras = extras(raw);
    let cwd = crate::canonical::working_folder()?;
    let loaded = config::load(&cwd, None)?;
    Ok(Opened {
        extras,
        cwd,
        root: loaded.root.canonicalize().unwrap_or(loaded.root),
        config: loaded.config,
    })
}

impl Opened {
    fn known(self) -> Result<Setup> {
        let tree = Arc::new(config::Tree::new(&self.root, None)?);
        Ok(Setup {
            extras: self.extras,
            cwd: self.cwd,
            home: tree.home(&self.root)?,
            root: self.root,
            tree,
            overrides: Vec::new(),
            unreadable: Vec::new(),
            surveys: Surveys::default(),
            memory: None,
            stdin: false,
        })
    }
}

fn set_up(opened: Opened, gone: Gone, memory: Option<Memory>) -> Result<Setup> {
    let Opened {
        extras, cwd, root, ..
    } = opened;
    let mut canonical = crate::canonical::Canonical::default();
    let scope: Vec<PathBuf> = targets(&extras.rest, &cwd)
        .into_iter()
        .map(|path| canonical.path(&path).unwrap_or(path))
        .collect();
    let tree = Arc::new(config::Tree::new(&root, None)?);
    let home = tree.home(&root)?;
    if extras.staged {
        let named: Vec<PathBuf> = named(&extras.rest, &cwd)
            .into_iter()
            .map(|path| canonical.path(&path).unwrap_or(path))
            .collect();
        staged_on_disk(&root, &tree, &named, gone)?;
    }
    let surveys = Surveys::followed(memory.as_ref().map_or(Follow::Nothing, Memory::follows));
    if let Some(memory) = &memory {
        memory.watch();
        drop(surveys.of(&scope, home.config.files.vendored));
    }
    let own = tree.home(&subject(&extras.rest, &cwd).unwrap_or_else(|| root.clone()))?;
    let (overrides, mut unreadable) =
        python::overrides(&own.config, &own.base, &scope, &extras.rest, &surveys)?;
    if !unreadable.is_empty()
        && let Some(selected) = selection(
            &root,
            extras.staged,
            extras.changed.as_deref(),
            extras.affected.as_deref(),
        )?
    {
        for config in &mut unreadable {
            config.holds_python = selected
                .iter()
                .any(|file| python::is_python(file) && config.covers(file));
        }
    }
    Ok(Setup {
        extras,
        cwd,
        root,
        tree,
        home,
        overrides,
        unreadable,
        surveys,
        memory: memory.map(Arc::new),
        stdin: false,
    })
}

fn prepare(mode: python::Mode, setup: Setup) -> Result<Prepared> {
    let first = python::parse(mode, &setup.extras.rest, &setup.overrides)
        .unwrap_or_else(|error| error.exit());
    refuse_files_beside_stdin(&setup.extras, &first)?;
    prepare_parsed(mode, setup, first)
}

fn without_paths(
    invocation: &python::Invocation,
    args: &[OsString],
    paths: &[&PathBuf],
) -> Vec<OsString> {
    let stand_in = |at: usize| PathBuf::from(format!("path-{at}-named-by-rasp"));
    let dropped: HashSet<&OsStr> = paths.iter().map(|path| path.as_os_str()).collect();
    let candidates: Vec<usize> = (0..args.len())
        .filter(|at| {
            args.get(*at)
                .is_some_and(|arg| dropped.contains(arg.as_os_str()))
        })
        .collect();
    let read_as_files = |places: &[usize]| -> Option<Vec<usize>> {
        let mut changed = args.to_vec();
        for at in places {
            *changed.get_mut(*at)? = stand_in(*at).into();
        }
        let files = invocation.with_args(&changed).ok()?.files;
        let files: HashSet<PathBuf> = files.into_iter().collect();
        let mut named = places.to_vec();
        named.retain(|at| files.contains(&stand_in(*at)));
        Some(named)
    };
    let named = read_as_files(&candidates).unwrap_or_else(|| {
        candidates
            .iter()
            .filter_map(|at| read_as_files(&[*at]))
            .flatten()
            .collect()
    });
    let named: HashSet<usize> = named.into_iter().collect();
    args.iter()
        .enumerate()
        .filter(|(at, _)| !named.contains(at))
        .map(|(_, arg)| arg.clone())
        .collect()
}

fn prepare_parsed(mode: python::Mode, setup: Setup, first: python::Invocation) -> Result<Prepared> {
    let Setup {
        extras,
        cwd,
        root,
        tree,
        home,
        overrides,
        unreadable,
        surveys,
        memory,
        ..
    } = setup;
    let ruff_args: Vec<OsString> = extras
        .rest
        .iter()
        .filter(|arg| *arg != DENY_WARNINGS)
        .cloned()
        .collect();
    let paths = if first.stdin {
        Vec::new()
    } else {
        let mut canonical = crate::canonical::Canonical::default();
        first
            .files
            .iter()
            .map(|p| {
                canonical
                    .path(&cwd.join(p))
                    .with_context(|| format!("no such path {}", p.display()))
            })
            .collect::<Result<Vec<_>>>()?
    };
    let only = selection(
        &root,
        extras.staged,
        extras.changed.as_deref(),
        extras.affected.as_deref(),
    )?;
    let memory = memory
        .filter(|_| only.is_none() && unreadable.is_empty())
        .and_then(|memory| Some((memory, surveys.take_trail()?)));
    let readable = |path: &Path| !unreadable.iter().any(|config| config.covers(path));
    let invocation = match &only {
        None if paths.iter().all(|path| readable(path)) => Some(first),
        None if !paths.iter().any(|path| readable(path)) => None,
        None => {
            let dropped: Vec<&PathBuf> = first
                .files
                .iter()
                .zip(&paths)
                .filter(|(_, path)| !readable(path))
                .map(|(file, _)| file)
                .collect();
            let args = without_paths(&first, &ruff_args, &dropped);
            Some(python::parse(mode, &args, &overrides).unwrap_or_else(|error| error.exit()))
        }
        Some(selected) => {
            let picked: Vec<&PathBuf> = selected
                .iter()
                .filter(|file| python::is_python(file) && readable(file))
                .filter(|file| paths.is_empty() || paths.iter().any(|p| file.starts_with(p)))
                .filter(|file| crate::selection::can_reach(&root, file))
                .collect();
            if picked.is_empty() {
                None
            } else {
                let named: Vec<&PathBuf> = first.files.iter().collect();
                let mut args = without_paths(&first, &ruff_args, &named);
                args.push("--force-exclude".into());
                args.extend(picked.into_iter().map(|p| p.as_os_str().to_owned()));
                Some(python::parse(mode, &args, &overrides).unwrap_or_else(|error| error.exit()))
            }
        }
    };
    Ok(Prepared {
        root,
        tree,
        paths,
        only,
        invocation,
        ruff_args,
        overrides,
        unreadable,
        memory,
        home,
    })
}

fn combine(codes: &[u8]) -> ExitCode {
    ExitCode::from(codes.iter().copied().max().unwrap_or(0))
}

const DENY_WARNINGS: &str = "--deny-warnings";

fn short_flags_apart(raw: Vec<OsString>) -> Vec<OsString> {
    let mut is_path = false;
    raw.into_iter()
        .flat_map(|arg| {
            is_path |= arg == "--";
            let short = arg
                .to_str()
                .and_then(|arg| arg.strip_prefix('-'))
                .filter(|short| !is_path && short.len() > 1)
                .filter(|short| short.bytes().all(|flag| b"enqsvw".contains(&flag)));
            short.map_or_else(
                || vec![arg.clone()],
                |short| {
                    short
                        .chars()
                        .map(|flag| format!("-{flag}").into())
                        .collect()
                },
            )
        })
        .collect()
}

fn lint_files(raw: Vec<OsString>) -> Result<ExitCode> {
    let raw = short_flags_apart(raw);
    if let Some(at) = raw.iter().position(|arg| arg == "--explain") {
        let Some(rule) = raw.get(at + 1).and_then(|r| r.to_str()) else {
            bail!("--explain needs a rule code, like `rasp lint --explain F401`");
        };
        let rest: Vec<OsString> = raw
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != at && *i != at + 1)
            .map(|(_, a)| a.clone())
            .collect();
        return python::explain(rule, &rest);
    }
    let (to_file, raw) = match output_file(&raw)? {
        Some((path, rest)) => {
            let format = if format_value(&rest).is_some() {
                lint_format(&rest)
            } else {
                Format::Pretty
            };
            (Some((path, format)), without_format(&rest))
        }
        None => (None, raw),
    };
    refuse_names_like_options(&raw)?;
    let raw = without_dead_links(raw)?;
    let setup = match again::lint(&raw, to_file.is_none())? {
        ControlFlow::Break(code) => return Ok(code),
        ControlFlow::Continue(setup) => setup,
    };
    setup.tell_what_to_name();
    refuse_special(&named(&setup.extras.rest, &setup.cwd))?;
    let (ruff_args, script_args) = engine_args(&setup.extras.rest);
    let ruff_rest = json_for(&ruff_args, "--output-format");
    let script_rest = json_for(&script_args, "--format");
    let ruff = python::parse(python::Mode::Check, &ruff_rest, &setup.overrides);
    let ruff = match ruff {
        Ok(python) if python.stdin => return lint_input(setup, python, to_file),
        Err(error) if names_input(&setup.extras.rest) => error.exit(),
        parsed => parsed,
    };
    if !setup.home.config.files.vendored {
        oxlint::skip_vendored();
    }
    let script = oxlint::parse(&script_rest);
    let (ruff, mut script) = match (ruff, script) {
        (Err(error), Err(rejected)) => {
            let found = setup.languages(std::slice::from_ref(&setup.cwd));
            if found.scripts && !found.python {
                return Ok(rejected.report());
            }
            error.exit()
        }
        (Err(error), Ok(script)) => {
            if setup.languages(&lint_targets(&setup)).python {
                error.exit()
            }
            (None, Some(script))
        }
        (Ok(ruff), Err(rejected)) => {
            if setup.languages(&lint_targets(&setup)).scripts {
                return Ok(rejected.report());
            }
            (Some(ruff), None)
        }
        (Ok(ruff), Ok(script)) => (Some(ruff), Some(script)),
    };
    let given = match (&ruff, &script) {
        (Some(python), _) => python.files.as_slice(),
        (None, Some(scripts)) => scripts.paths(),
        (None, None) => &[],
    };
    refuse_missing_names(&setup, given, script.as_ref())?;
    let ruff_parsed = ruff.is_some();
    let ruff = ruff
        .and_then(|python| python_only(python, &ruff_rest, python::Mode::Check, &setup.overrides));
    if ruff.as_ref().is_some_and(|python| python.standalone) {
        return finish_lint(setup, ruff, None, to_file);
    }
    if script.as_ref().is_some_and(oxlint::Invocation::standalone) {
        return script.map_or(Ok(ExitCode::SUCCESS), |s| {
            Ok(combine(&[setup.settle(oxlint::run(s)?)]))
        });
    }
    if ruff.is_none()
        && script
            .as_ref()
            .is_some_and(|scripts| scripts.paths().is_empty())
        && !setup.languages(std::slice::from_ref(&setup.cwd)).scripts
    {
        script = None;
    }
    let found = setup.languages(&lint_targets(&setup));
    if !found.python && !found.scripts && !external_files(&setup)?.is_empty() {
        return finish_lint(setup, None, None, to_file);
    }
    if ruff_parsed && let Some(scripts) = &script {
        let targets: Vec<PathBuf> = if scripts.paths().is_empty() {
            vec![setup.cwd.clone()]
        } else {
            scripts.paths().iter().map(|p| setup.cwd.join(p)).collect()
        };
        let found = setup.languages(&targets);
        if !found.scripts {
            script = None;
        } else if !found.python && ruff.is_some() {
            return finish_lint(setup, None, script, to_file);
        }
    }
    finish_lint(setup, ruff, script, to_file)
}

fn refuse_special(paths: &[PathBuf]) -> Result<()> {
    for path in paths {
        if std::fs::metadata(path).is_ok_and(|meta| !meta.is_file() && !meta.is_dir()) {
            bail!(
                "{} is not a regular file, so rasp cannot check it",
                crate::skipped::shown(path)
            );
        }
    }
    Ok(())
}

fn names_input(args: &[OsString]) -> bool {
    args.iter()
        .filter_map(|arg| arg.to_str())
        .any(|arg| arg == "-" || arg.starts_with("--stdin-file"))
}

fn refuse_files_beside_stdin(extras: &Extras, python: &python::Invocation) -> Result<()> {
    if !python.stdin {
        return Ok(());
    }
    if extras.scoped() {
        bail!("--staged, --changed and --affected choose files, so they do not work with stdin");
    }
    if let Some(file) = python.files.iter().find(|file| file.as_os_str() != "-") {
        bail!(
            "{} was not checked: a file cannot be given beside stdin",
            file.display()
        );
    }
    Ok(())
}

fn lint_input(
    mut setup: Setup,
    mut python: python::Invocation,
    to_file: Option<(PathBuf, Format)>,
) -> Result<ExitCode> {
    if let Some(path) = &python.stdin_name
        && !is_python_input(path, python::Mode::Check)
        && !is_plain_name(path)
        && !python.maps(path)?
    {
        bail!(
            "{} was not checked: rasp lint reads only Python from stdin, and ruff's `extension` setting names other extensions that hold Python",
            path.display()
        );
    }
    refuse_files_beside_stdin(&setup.extras, &python)?;
    if to_file.is_some() {
        if ["--fix", "--fix-only", "--diff"]
            .iter()
            .any(|flag| setup.flag(flag))
        {
            bail!(
                "--fix, --fix-only and --diff print the fixed input, so they do not work with a report file"
            );
        }
        let mut args = vec!["--no-fix".into(), "--no-fix-only".into()];
        args.extend(python.user_args.iter().cloned());
        python = python.with_args(&args)?;
    }
    setup.stdin = true;
    setup.unreadable.clear();
    finish_lint(setup, Some(python), None, to_file)
}

fn refuse_missing_names(
    setup: &Setup,
    given: &[PathBuf],
    script: Option<&oxlint::Invocation>,
) -> Result<()> {
    let missing = |path: &PathBuf| !setup.cwd.join(path).exists();
    let nothing_given = !setup.exits_zero() && !setup.extras.scoped() && given.iter().all(missing);
    let left_to_oxlint = nothing_given
        || setup.flag("--no-error-on-unmatched-pattern")
        || script.is_some_and(oxlint::Invocation::standalone);
    if let Some(path) = given
        .iter()
        .filter(|path| !left_to_oxlint || !oxlint::is_lintable(path))
        .find(|path| missing(path))
    {
        bail!("no such path {}", path.display());
    }
    Ok(())
}

fn lint_targets(setup: &Setup) -> Vec<PathBuf> {
    targets(&setup.extras.rest, &setup.cwd)
}

fn targets(rest: &[OsString], cwd: &Path) -> Vec<PathBuf> {
    let mut targets = named(rest, cwd);
    targets.retain(|path| path.exists());
    targets
}

fn named(rest: &[OsString], cwd: &Path) -> Vec<PathBuf> {
    let (names, _) = names_and_options(rest);
    if names.is_empty() {
        return vec![cwd.to_path_buf()];
    }
    names.into_iter().map(|name| cwd.join(name)).collect()
}

fn names_and_options(rest: &[OsString]) -> (Vec<&OsString>, Vec<&str>) {
    let mut names = Vec::new();
    let mut options = Vec::new();
    let mut skip_value = false;
    let mut rest = rest.iter();
    while let Some(arg) = rest.next() {
        if skip_value {
            skip_value = false;
        } else if arg == "--" {
            names.extend(rest.by_ref());
        } else if arg.as_encoded_bytes().starts_with(b"-") {
            let Some(text) = arg.to_str() else { continue };
            options.push(text);
            skip_value = !text.contains('=')
                && (FORMAT_FLAGS.contains(&text)
                    || python::flag_takes_value(text)
                        .or_else(|| oxlint::flag_takes_value(text))
                        .unwrap_or(false));
        } else {
            names.push(arg);
        }
    }
    (names, options)
}

fn without_dead_links(raw: Vec<OsString>) -> Result<Vec<OsString>> {
    let cwd = crate::canonical::working_folder()?;
    let (names, _) = names_and_options(&raw);
    let leads_nowhere = |name: &&&OsString| {
        let path = cwd.join(name);
        path.is_symlink() && !path.exists()
    };
    let dead: Vec<&OsString> = names.iter().filter(leads_nowhere).copied().collect();
    if dead.is_empty() || dead.len() == names.len() {
        return Ok(raw);
    }
    let is_dead: Vec<bool> = raw
        .iter()
        .map(|arg| dead.iter().any(|name| std::ptr::eq(*name, arg)))
        .collect();
    for name in dead {
        let path = engine::without_parents(&cwd.join(name));
        crate::skipped::report(&path, &crate::skipped::LEADS_NOWHERE);
    }
    let kept = raw.into_iter().zip(is_dead);
    Ok(kept
        .filter(|(_, is_dead)| !is_dead)
        .map(|(arg, _)| arg)
        .collect())
}

fn refuse_names_like_options(rest: &[OsString]) -> Result<()> {
    let (_, options) = names_and_options(rest);
    let is_name = |option: &&str| {
        oxlint::is_name(option)
            && (python::flag_takes_value(option).is_none() || Path::new(option).exists())
    };
    if let Some(name) = options.into_iter().find(is_name) {
        bail!(
            "cannot read {name}: write ./{name} to name a file, or give each one-letter option on its own"
        );
    }
    Ok(())
}

fn external_files(setup: &Setup) -> Result<Vec<PathBuf>> {
    Ok(scan(setup, false, false)?.external)
}

pub(crate) struct Scan {
    pub(crate) external: Vec<PathBuf>,
    pub(crate) checked: usize,
    pub(crate) python: usize,
    pub(crate) scripts: usize,
    pub(crate) nested: bool,
}

impl Scan {
    fn checked(&self, found: &engine::Outcome, unread: usize) -> usize {
        let did_not_run = |tool: &str| {
            found
                .failed
                .iter()
                .any(|failure| failure.tool == tool && failure.problem == engine::Problem::Failed)
        };
        let was_counted = |file: &&Skipped| {
            file.reason != crate::skipped::NAME && file.reason != crate::skipped::LEADS_NOWHERE
        };
        let skipped = found.skipped.iter().filter(was_counted).count();
        let mut left = skipped + found.files_failed + unread;
        if did_not_run("oxlint") {
            left += self.scripts;
        }
        if did_not_run("ruff") {
            left += self.python;
        }
        self.checked.saturating_sub(left)
    }
}

struct Folders<'a> {
    root: &'a Path,
    last: PathBuf,
    typed: PathBuf,
    seen: HashSet<PathBuf>,
}

impl<'a> Folders<'a> {
    fn below(root: &'a Path) -> Self {
        Self {
            root,
            last: PathBuf::new(),
            typed: PathBuf::new(),
            seen: HashSet::new(),
        }
    }

    fn nests(&self, dir: &Path) -> bool {
        dir != self.root && dir.starts_with(self.root)
    }

    fn holds_a_config(&mut self, folder: &Path) -> bool {
        for dir in folder.ancestors() {
            if !self.nests(dir) || !self.seen.insert(dir.to_path_buf()) {
                return false;
            }
            if config::has_file(dir) {
                return true;
            }
        }
        false
    }

    fn hold_a_config_above(&mut self, path: &Path) -> bool {
        let Some(parent) = path.parent() else {
            return false;
        };
        if parent.as_os_str() == self.last.as_os_str() {
            return false;
        }
        parent.clone_into(&mut self.last);
        self.holds_a_config(parent)
    }

    fn may_differ_for(&mut self, target: &Path) -> bool {
        let Ok(meta) = std::fs::symlink_metadata(target) else {
            return true;
        };
        if meta.is_symlink() {
            return true;
        }
        let Some(folder) = (if meta.is_dir() {
            Some(target)
        } else {
            target.parent()
        }) else {
            return true;
        };
        if folder.as_os_str() == self.typed.as_os_str() {
            return false;
        }
        folder.clone_into(&mut self.typed);
        !folder.starts_with(self.root)
            || folder.canonicalize().map_or(true, |real| real != folder)
            || self.holds_a_config(folder)
    }
}

fn scan(setup: &Setup, python: bool, scripts: bool) -> Result<Scan> {
    if setup.stdin {
        return Ok(Scan {
            external: Vec::new(),
            checked: 1,
            python: 1,
            scripts: 0,
            nested: false,
        });
    }
    let only = selection(
        &setup.root,
        setup.extras.staged,
        setup.extras.changed.as_deref(),
        setup.extras.affected.as_deref(),
    )?;
    let targets = lint_targets(setup);
    let resolve = only.is_some() || targets.len() > 1;
    let mut external = Vec::new();
    let mut checked = HashSet::new();
    let (mut python_files, mut script_files) = (0, 0);
    let mut canonical = crate::canonical::Canonical::default();
    let mut folders = Folders::below(&setup.root);
    let mut nested = python::may_list_ignored(&setup.cwd, &setup.home.config, &setup.extras.rest)
        || targets.iter().any(|target| folders.may_differ_for(target))
        || only
            .iter()
            .flatten()
            .any(|path| !path.starts_with(&setup.root) || folders.hold_a_config_above(path));
    let walks = targets.iter().any(|target| target.is_dir());
    let survey = setup.survey(&targets);
    let named: HashSet<PathBuf> = targets.iter().cloned().collect();
    let found = survey
        .files_within_reach()
        .filter(|path| !tools::is_left_out(&named, path))
        .map(Path::to_path_buf);
    for path in found.chain(tools::workflows(&targets).filter(|path| path.is_file())) {
        nested = nested
            || config::is_file_name(&path) && path.parent().is_some_and(|dir| folders.nests(dir))
            || folders.hold_a_config_above(&path)
            || walks && path.is_symlink();
        let linted = tools::linter(&path).is_some();
        let is_python = python && python::is_python(&path);
        let lintable = linted || is_python || (scripts && oxlint::is_lintable(&path));
        let has_unusable_name = !lintable && tools::has_unusable_name(&path);
        if !(lintable || has_unusable_name)
            || !path.is_file()
            || (path.is_symlink() && tools::ruby::excludes_link(&setup.root, &path))
        {
            continue;
        }
        let real = if linted || resolve {
            canonical.path(&path).unwrap_or_else(|_| path.clone())
        } else {
            path.clone()
        };
        if only
            .as_ref()
            .is_some_and(|selected| !selected.contains(&real))
        {
            continue;
        }
        if has_unusable_name {
            crate::skipped::report(&path, &crate::skipped::NAME);
            continue;
        }
        let renamed =
            linted && real != path && tools::is_built_in(&path) && !tools::is_built_in(&real);
        let path = match (path.parent(), path.file_name()) {
            (Some(folder), Some(name)) if renamed => canonical
                .path(folder)
                .map(|folder| folder.join(name))
                .ok()
                .filter(|link| tools::is_built_in(link))
                .unwrap_or(path),
            _ => real,
        };
        if linted {
            external.push(path.clone());
        }
        if checked.insert(path) && !linted {
            *if is_python {
                &mut python_files
            } else {
                &mut script_files
            } += 1;
        }
    }
    external.sort();
    external.dedup();
    Ok(Scan {
        external,
        checked: checked.len(),
        python: python_files,
        scripts: script_files,
        nested,
    })
}

pub(crate) const LINT_JSON: &str = "RASP_LINT_JSON";
const FORMAT_FLAGS: [&str; 3] = ["--output-format", "--format", "-f"];

#[derive(Clone, Copy)]
enum Owner {
    Ruff,
    Oxlint,
    Both,
}

fn flag_owner(flag: &str) -> (Owner, bool) {
    match (
        python::flag_takes_value(flag),
        oxlint::flag_takes_value(flag),
    ) {
        (Some(ruff), None) => (Owner::Ruff, ruff),
        (None, Some(oxlint)) => (Owner::Oxlint, oxlint),
        (Some(ruff), Some(oxlint)) => (Owner::Both, ruff || oxlint),
        (None, None) => (Owner::Both, false),
    }
}

fn ruff_format(value: &str) -> &str {
    match value {
        "unix" => "concise",
        "default" | "stylish" => "full",
        other => other,
    }
}

fn oxlint_format(value: &str) -> &str {
    match value {
        "concise" | "pylint" => "unix",
        "full" | "grouped" => "default",
        "json-lines" => "json",
        other => other,
    }
}

fn engine_args(rest: &[OsString]) -> (Vec<OsString>, Vec<OsString>) {
    let mut ruff = Vec::with_capacity(rest.len());
    let mut oxlint = Vec::with_capacity(rest.len());
    let mut args = rest.iter();
    while let Some(arg) = args.next() {
        let Some(text) = arg
            .to_str()
            .filter(|text| text.starts_with('-') && *text != "-")
        else {
            ruff.push(arg.clone());
            oxlint.push(arg.clone());
            continue;
        };
        if text == "--" {
            ruff.extend(std::iter::once(arg).chain(args.clone()).cloned());
            oxlint.extend(std::iter::once(arg).chain(args).cloned());
            break;
        }
        let (name, inline) = text
            .split_once('=')
            .map_or((text, None), |(name, value)| (name, Some(value)));
        if FORMAT_FLAGS.contains(&name) {
            let value = inline.map_or_else(
                || {
                    args.next()
                        .and_then(|value| value.to_str())
                        .map(str::to_owned)
                },
                |value| Some(value.to_owned()),
            );
            let Some(value) = value else {
                ruff.push(OsString::from("--output-format"));
                oxlint.push(OsString::from("--format"));
                continue;
            };
            ruff.extend([
                OsString::from("--output-format"),
                OsString::from(ruff_format(&value)),
            ]);
            oxlint.extend([
                OsString::from("--format"),
                OsString::from(oxlint_format(&value)),
            ]);
            continue;
        }
        let (owner, takes_value) = flag_owner(name);
        let value = (takes_value && inline.is_none())
            .then(|| args.next())
            .flatten();
        for (engine, list) in [(Owner::Ruff, &mut ruff), (Owner::Oxlint, &mut oxlint)] {
            if matches!(
                (owner, engine),
                (Owner::Both, _) | (Owner::Ruff, Owner::Ruff) | (Owner::Oxlint, Owner::Oxlint)
            ) {
                list.push(arg.clone());
                list.extend(value.cloned());
            }
        }
    }
    (ruff, oxlint)
}

fn json_for(rest: &[OsString], flag: &str) -> Vec<OsString> {
    let mut args = rest.to_vec();
    if std::env::var_os(LINT_JSON).is_some() {
        args.extend([OsString::from(flag), OsString::from("json")]);
    }
    args
}

fn format_value(rest: &[OsString]) -> Option<&str> {
    let mut value = None;
    let mut iter = rest.iter().filter_map(|arg| arg.to_str());
    while let Some(arg) = iter.next() {
        if FORMAT_FLAGS.contains(&arg) {
            value = iter.next();
        } else if let Some(v) = arg
            .strip_prefix("--output-format=")
            .or_else(|| arg.strip_prefix("--format="))
        {
            value = Some(v);
        }
    }
    value
}

fn merges(rest: &[OsString]) -> bool {
    std::env::var_os(LINT_JSON).is_none()
        && matches!(
            format_value(rest),
            None | Some(
                "json"
                    | "json-lines"
                    | "sarif"
                    | "junit"
                    | "gitlab"
                    | "github"
                    | "concise"
                    | "unix"
                    | "pylint"
                    | "full"
                    | "default"
                    | "stylish"
                    | "grouped"
            )
        )
}

fn schema_format(value: &str) -> bool {
    matches!(
        value,
        "json" | "sarif" | "junit" | "gitlab" | "github" | "concise" | "unix" | "pylint"
    )
}

fn project_engines(cwd: &Path) -> usize {
    let (mut python, mut scripts, mut external) = (false, false, false);
    for path in tools::walk(&[cwd.to_path_buf()]) {
        python |= python::is_python(&path);
        scripts |= oxlint::is_lintable(&path);
        external |= tools::linter(&path).is_some() && path.is_file();
        if usize::from(python) + usize::from(scripts) + usize::from(external) > 1 {
            return 2;
        }
    }
    usize::from(python) + usize::from(scripts) + usize::from(external)
}

struct Reports {
    code: u8,
    external: Option<engine::Outcome>,
    python: Option<engine::Found>,
    python_code: u8,
    recall: Option<Recall>,
    json: String,
}

impl Reports {
    const fn is_empty(&self) -> bool {
        self.external.is_none() && self.python.is_none() && self.json.is_empty()
    }

    fn outcome(self, setup: &Setup) -> Result<engine::Outcome, Box<Self>> {
        let parsed = if self.json.trim().is_empty() {
            Some((Vec::new(), Vec::new()))
        } else {
            pipeline::parse_lint(&self.json, &setup.root, &setup.cwd)
        };
        let Some(scripts) = parsed else {
            return Err(Box::new(self));
        };
        let mut outcome = self.external.unwrap_or_default();
        pipeline::resolve_links(&mut outcome.diagnostics, &setup.root);
        for (found, failed) in [scripts, self.python.unwrap_or_default()] {
            outcome.diagnostics.extend(found);
            outcome.failed.extend(failed);
        }
        outcome
            .diagnostics
            .retain(|found| !is_unread(&setup.root, found));
        outcome.diagnostics.sort();
        Ok(outcome)
    }

    fn write_unread(self, out: &mut dyn Write, setup: &Setup) -> Result<()> {
        let python = self.python.map(|(diagnostics, failed)| engine::Outcome {
            diagnostics,
            failed,
            ..engine::Outcome::default()
        });
        let root = setup.root.to_string_lossy();
        if let Some(external) = &self.external {
            output::render(out, Format::Json, external, &root)?;
        }
        out.write_all(self.json.as_bytes())?;
        if let Some(python) = &python {
            output::render(out, Format::Json, python, &root)?;
        }
        Ok(())
    }
}

fn is_unread(root: &Path, found: &Diagnostic) -> bool {
    if !matches!(found.rule.as_str(), "ruff/E902" | "oxlint/oxlint") {
        return false;
    }
    let path = root.join(&found.path);
    let path = path.canonicalize().unwrap_or(path);
    let closed = std::fs::File::open(&path).err().filter(|error| {
        use std::io::ErrorKind::{NotADirectory, NotFound};
        !matches!(error.kind(), NotFound | NotADirectory) && !path.is_dir()
    });
    if let Some(error) = &closed {
        crate::skipped::unread(&path, error);
    }
    closed.is_some()
}

fn engine_reports(
    setup: &Setup,
    scan: &Scan,
    ruff: Python,
    script: Option<oxlint::Invocation>,
) -> Result<Reports> {
    let only = selection(
        &setup.root,
        setup.extras.staged,
        setup.extras.changed.as_deref(),
        setup.extras.affected.as_deref(),
    )?;
    let mut json = Vec::new();
    let external = run_external(setup, &scan.external)?;
    let mut codes = Vec::new();
    if let Some(external) = &external {
        codes.push(external.settle(setup)?);
    }
    if let Some(script) = script {
        let args: Vec<OsString> = [OsString::from("--format"), OsString::from("json")]
            .into_iter()
            .chain(without_format(script.args()))
            .collect();
        let mut script = script.as_json(&args)?;
        if pick_scripts(setup, only.as_ref(), &mut script) {
            codes.push(setup.forgiven(script_report(setup, script, &mut json)?));
        }
    }
    let (python, recall) = lint_python(setup, scan, ruff)?;
    let python::Linted {
        code: python_code,
        found: python,
        ..
    } = python;
    codes.push(python_code);
    Ok(Reports {
        python_code,
        recall,
        code: codes.into_iter().max().unwrap_or(0),
        external: external.map(|external| external.outcome),
        python,
        json: String::from_utf8(json)
            .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned()),
    })
}

type Recall = (Arc<Memory>, Trail, python::Reach);

fn lint_python(
    setup: &Setup,
    scan: &Scan,
    ruff: Python,
) -> Result<(python::Linted, Option<Recall>)> {
    let first = match ruff {
        Python::Nothing => return Ok((python::Linted::default(), None)),
        Python::Known(code, found, said) => {
            again::say(&said)?;
            let known = python::Linted {
                code,
                found: Some((found, Vec::new())),
                reach: None,
            };
            return Ok((known, None));
        }
        Python::Fresh(first) => *first,
    };
    let mut ruff_setup = setup.clone();
    ruff_setup.extras.rest = engine_args(&setup.extras.rest).0;
    let mut prepared = prepare_parsed(python::Mode::Check, ruff_setup, first)?;
    let Some(invocation) = prepared.invocation.take() else {
        return Ok((python::Linted::default(), None));
    };
    let (runs, asked) = check_runs(invocation, scan, &prepared)?;
    let mut all = python::Linted::default();
    for run in runs {
        match python::lint(run, &setup.root) {
            Ok(linted) => all.add(linted),
            Err(error) => {
                writeln!(rasp_write::stderr().lock(), "rasp: {error:#}")?;
                let failed = vec![engine::ToolFailure::new("ruff", &error)];
                all.add(python::Linted {
                    code: 2,
                    found: Some((Vec::new(), failed)),
                    reach: None,
                });
            }
        }
    }
    let recall = prepared.memory.zip(all.reach.take()).zip(asked).map(
        |(((memory, mut trail), reach), asked)| {
            trail.ask(&asked);
            (memory, trail, reach)
        },
    );
    Ok((all, recall))
}

fn script_report(setup: &Setup, script: oxlint::Invocation, out: &mut Vec<u8>) -> Result<u8> {
    let mut is_partial = false;
    let error = match oxlint::run_into(script, out) {
        Ok(oxlint::Ran {
            code,
            incomplete: None,
        }) => return Ok(code),
        Ok(oxlint::Ran {
            incomplete: Some(incomplete),
            ..
        }) => {
            is_partial = true;
            anyhow::anyhow!(incomplete)
        }
        Err(error) => anyhow::anyhow!("{}", without_colors(&format!("{error:#}"))),
    };
    writeln!(rasp_write::stderr().lock(), "rasp: {error:#}")?;
    let mut failure = engine::ToolFailure::new("oxlint", &error);
    if is_partial {
        failure.problem = engine::Problem::RulesLeftOut;
    }
    let outcome = engine::Outcome {
        failed: vec![failure],
        ..engine::Outcome::default()
    };
    output::render(out, Format::Json, &outcome, &setup.root.to_string_lossy())?;
    Ok(2)
}

const UNREADABLE_PYTHON: &str = "ruff/E902";

fn note_unread_python(setup: &Setup, found: &[Diagnostic]) {
    let is_quiet = setup.extras.rest.iter().any(|arg| is_quiet(arg));
    let is_shown = |diagnostic: &Diagnostic| !is_quiet || diagnostic.rule != UNREADABLE_PYTHON;
    for (path, reason) in python::unread() {
        let path = path.canonicalize().unwrap_or(path);
        let rel = engine::relative(&setup.root, &path);
        if !found
            .iter()
            .any(|diagnostic| diagnostic.path == rel && is_shown(diagnostic))
        {
            crate::skipped::unchecked(&path, &reason);
        }
    }
}

fn add_unread(failed: &mut Vec<engine::ToolFailure>, code: u8) -> Result<u8> {
    let unread = crate::skipped::failures("lint");
    for failure in &unread {
        writeln!(rasp_write::stderr().lock(), "rasp: {}", failure.message)?;
    }
    let code = if unread.is_empty() && !python::has_unread() {
        code
    } else {
        2
    };
    failed.extend(unread);
    Ok(code)
}

fn merged_lint(
    setup: &Setup,
    ruff: Option<python::Invocation>,
    script: Option<oxlint::Invocation>,
) -> Result<ExitCode> {
    let started = std::time::Instant::now();
    let scan = scan(setup, ruff.is_some(), script.is_some())?;
    let unreadable = unreadable_failures(setup, ruff.as_ref());
    let scripts = script.is_some();
    let mut reports = engine_reports(setup, &scan, ruff.into(), script)?;
    again::remember_lint(&mut reports, &scan, scripts);
    show_lint(setup, started, &scan, unreadable, reports)
}

fn show_lint(
    setup: &Setup,
    started: std::time::Instant,
    scan: &Scan,
    unreadable: Vec<engine::ToolFailure>,
    reports: Reports,
) -> Result<ExitCode> {
    let code = reports.code;
    let mut out = std::io::BufWriter::new(rasp_write::stdout().lock());
    if reports.is_empty() && crate::skipped::reported(&setup.root).is_empty() {
        return Ok(ExitCode::from(code));
    }
    let mut found = match reports.outcome(setup) {
        Ok(found) => found,
        Err(unread) => {
            unread.write_unread(&mut out, setup)?;
            out.flush()?;
            return Ok(ExitCode::from(code));
        }
    };
    found.failed.extend(unreadable);
    note_unread_python(setup, &found.diagnostics);
    setup.add_reported(&mut found.skipped);
    let unread = crate::skipped::unread_files();
    let files_checked = scan.checked(&found, unread);
    let code = add_unread(&mut found.failed, code)?;
    let outcome = engine::Outcome {
        diagnostics: found.diagnostics,
        files_checked,
        duration: started.elapsed(),
        failed: found.failed,
        skipped: found.skipped,
        ..engine::Outcome::default()
    };
    let format = lint_format(&setup.extras.rest);
    let quiet = setup
        .extras
        .rest
        .iter()
        .any(|arg| arg == "-q" || arg == "--quiet");
    let root = setup.root.to_string_lossy();
    match format {
        _ if quiet => output::render_quiet(&mut out, format, &outcome, &root)?,
        Format::Pretty => {
            output::findings(&mut out, &outcome, Style::stdout())?;
            output::counts(&mut out, &outcome, Style::stdout())?;
            output::skipped(&mut out, &outcome, Style::stdout())?;
            crate::footer::say(format!("Linted {}", plural(outcome.files_checked, "file")));
        }
        _ => output::render(&mut out, format, &outcome, &root)?,
    }
    out.flush()?;
    let code = if setup.refuses(&outcome.skipped)? {
        2
    } else {
        code
    };
    Ok(ExitCode::from(code))
}

fn output_file(raw: &[OsString]) -> Result<Option<(PathBuf, Vec<OsString>)>> {
    let mut rest = Vec::with_capacity(raw.len());
    let mut path = None;
    let mut args = raw.iter();
    while let Some(arg) = args.next() {
        let text = arg.to_str().unwrap_or_default();
        if text == "-o" || text == "--output-file" {
            let Some(value) = args.next() else {
                bail!("{text} needs a file, like `rasp lint -o report.json`");
            };
            path = Some(PathBuf::from(value));
        } else if let Some(value) = text.strip_prefix("--output-file=") {
            path = Some(PathBuf::from(value));
        } else {
            rest.push(arg.clone());
        }
    }
    Ok(path.map(|path| (path, rest)))
}

fn without_format(rest: &[OsString]) -> Vec<OsString> {
    let mut kept = Vec::with_capacity(rest.len());
    let mut skip_value = false;
    for arg in rest {
        let text = arg.to_str().unwrap_or_default();
        if skip_value {
            skip_value = false;
        } else if FORMAT_FLAGS.contains(&text) {
            skip_value = true;
        } else if !text.starts_with("--output-format=") && !text.starts_with("--format=") {
            kept.push(arg.clone());
        }
    }
    kept
}

fn lint_to_file(
    path: &Path,
    format: Format,
    setup: &Setup,
    ruff: Option<python::Invocation>,
    script: Option<oxlint::Invocation>,
) -> Result<ExitCode> {
    let started = std::time::Instant::now();
    let found = setup.languages(&lint_targets(setup));
    let mut scan = scan(setup, found.python, found.scripts)?;
    if ruff.as_ref().is_some_and(|python| python.stdin) {
        scan.external.clear();
    }
    let unreadable = unreadable_failures(setup, ruff.as_ref());
    let reports = engine_reports(setup, &scan, ruff.into(), script)?;
    let code = reports.code;
    let mut found = match reports.outcome(setup) {
        Ok(found) => found,
        Err(unread) => {
            unread.write_unread(&mut rasp_write::stdout().lock(), setup)?;
            return Ok(ExitCode::from(code));
        }
    };
    found.failed.extend(unreadable);
    note_unread_python(setup, &found.diagnostics);
    setup.add_reported(&mut found.skipped);
    let unread = crate::skipped::unread_files();
    let files_checked = scan.checked(&found, unread);
    let code = add_unread(&mut found.failed, code)?;
    let outcome = engine::Outcome {
        diagnostics: found.diagnostics,
        files_checked,
        duration: started.elapsed(),
        failed: found.failed,
        skipped: found.skipped,
        ..engine::Outcome::default()
    };
    let target = setup.cwd.join(path);
    let mut report = Vec::new();
    if matches!(format, Format::Pretty) {
        output::pretty(&mut report, &outcome, Style { color: false })?;
    } else {
        output::render(&mut report, format, &outcome, &setup.root.to_string_lossy())?;
    }
    crate::write::replace(&target, report)
        .with_context(|| format!("cannot write {}", path.display()))?;
    if std::env::var_os(ruff_capture::CHILD).is_none() {
        output::summary(&mut rasp_write::stdout().lock(), &outcome, Style::stdout())?;
    }
    let code = if setup.refuses(&outcome.skipped)? {
        2
    } else {
        code
    };
    Ok(ExitCode::from(code))
}

fn lint_format(rest: &[OsString]) -> Format {
    if std::env::var_os(LINT_JSON).is_some() {
        return Format::Json;
    }
    match format_value(rest) {
        Some("json" | "json-lines") => Format::Json,
        Some("github") => Format::Github,
        Some("sarif") => Format::Sarif,
        Some("junit") => Format::Junit,
        Some("gitlab") => Format::Gitlab,
        Some("concise" | "unix" | "pylint") => Format::Compact,
        None if std::env::var_os("GITHUB_ACTIONS").is_some() => Format::Github,
        Some(_) | None => Format::Pretty,
    }
}

fn external_into(
    setup: &Setup,
    files: &[PathBuf],
    format: Format,
    out: &mut dyn Write,
) -> Result<(u8, Option<String>)> {
    let Some(mut external) = run_external(setup, files)? else {
        let fails = setup.refuses(&crate::skipped::reported(&setup.root))?;
        return Ok((if fails { 2 } else { 0 }, None));
    };
    let unread = add_unread(&mut external.outcome.failed, 0)?;
    let outcome = &external.outcome;
    output::render(out, format, outcome, &setup.root.to_string_lossy())?;
    let incomplete = (!outcome.failed.is_empty()
        && matches!(format, Format::Pretty | Format::Compact | Format::Github))
    .then(|| engine::describe(&outcome.failed));
    let code = external.settle(setup)?;
    let strict = if setup.refuses(&external.outcome.skipped)? {
        2
    } else {
        0
    };
    Ok((code.max(unread).max(strict), incomplete))
}

const SHORT_FLAGS: &str = "ehnqsvw";

struct External {
    outcome: engine::Outcome,
    failures: Vec<tools::EngineFailure>,
    warnings: Vec<String>,
}

fn run_external(setup: &Setup, files: &[PathBuf]) -> Result<Option<External>> {
    let files: Vec<PathBuf> = files
        .iter()
        .filter(|file| {
            std::fs::File::open(file)
                .map_err(|error| crate::skipped::read_error(file, &error))
                .is_ok()
        })
        .cloned()
        .collect();
    let whole_tree =
        !setup.extras.staged && setup.extras.changed.is_none() && setup.extras.affected.is_none();
    if whole_tree {
        let checked = files.iter().map(PathBuf::as_path).collect();
        let targets = lint_targets(setup);
        tools::ruby::note_skipped_links(&setup.root, &targets, &checked, &setup.tree)?;
    }
    if files.is_empty() {
        for warning in tools::ruby::take_notes() {
            writeln!(rasp_write::stderr().lock(), "warning: {warning}")?;
        }
        return Ok(None);
    }
    let options = tools::LintOptions {
        fix: setup.extras.rest.iter().any(|arg| arg == "--fix"),
        online: setup.extras.online,
    };
    let (outcome, failures, warnings) = tools::lint(&setup.root, &setup.tree, &files, options)?;
    Ok(Some(External {
        outcome,
        failures,
        warnings,
    }))
}

fn is_fatal(failure: &anyhow::Error) -> bool {
    failure
        .downcast_ref::<tools::Unusable>()
        .is_none_or(|unusable| unusable.fatal)
}

impl External {
    fn settle(&self, setup: &Setup) -> Result<u8> {
        if !setup.extras.rest.iter().any(|arg| is_quiet(arg)) {
            tools::say_sql_dialects();
        }
        let mut err = rasp_write::stderr().lock();
        for warning in &self.warnings {
            writeln!(err, "warning: {warning}")?;
        }
        for (linter, failure) in &self.failures {
            let said = first_line(&format!("{failure:#}"));
            if !is_fatal(failure) {
                writeln!(err, "warning: {said}")?;
                continue;
            }
            let named = failure.is::<tools::FileFailure>()
                || failure.is::<tools::missing::MissingProgram>()
                || failure.is::<tools::FixFailure>()
                || failure.is::<tools::ScriptsUnchecked>()
                || failure.is::<tools::Unusable>()
                || failure.is::<engine::Unsaved>()
                || tools::is_refused_fix(failure)
                || said.starts_with(linter.tool());
            if named {
                writeln!(err, "rasp: {said}")?;
            } else {
                writeln!(err, "rasp: {}: {said}", linter.tool())?;
            }
        }
        if self.failures.iter().any(|(_, failure)| is_fatal(failure)) {
            return Ok(2);
        }
        let failing = self.outcome.count(Severity::Error) > 0
            || (setup.flag(DENY_WARNINGS) && self.outcome.count(Severity::Warn) > 0);
        Ok(setup.forgiven(u8::from(failing)))
    }
}

fn is_quiet(arg: &OsStr) -> bool {
    let Some(arg) = arg.to_str() else {
        return false;
    };
    arg == "--quiet" || has_flag(arg, 'q') || is_silent(OsStr::new(arg))
}

fn is_silent(arg: &OsStr) -> bool {
    arg.to_str()
        .is_some_and(|arg| arg == "--silent" || has_flag(arg, 's'))
}

fn has_flag(arg: &str, flag: char) -> bool {
    let flags = arg.strip_prefix('-').unwrap_or_default();
    flags.contains(flag) && flags.chars().all(|flag| SHORT_FLAGS.contains(flag))
}

pub(crate) fn without_colors(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            for code in chars.by_ref() {
                if code.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            plain.push(c);
        }
    }
    plain
}

fn first_line(text: &str) -> String {
    without_colors(text)
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default()
        .to_owned()
}

fn pick_scripts(
    setup: &Setup,
    only: Option<&HashSet<PathBuf>>,
    script: &mut oxlint::Invocation,
) -> bool {
    only.is_none_or(|selected| {
        let roots: Vec<PathBuf> = script
            .paths()
            .iter()
            .filter_map(|p| setup.cwd.join(p).canonicalize().ok())
            .collect();
        let picked: Vec<PathBuf> = selected
            .iter()
            .filter(|file| oxlint::is_lintable(file))
            .filter(|file| roots.is_empty() || roots.iter().any(|p| file.starts_with(p)))
            .filter(|file| crate::selection::can_reach(&setup.root, file))
            .cloned()
            .collect();
        let found = !picked.is_empty();
        script.replace_paths(picked);
        found
    })
}

fn unreadable_failures(
    setup: &Setup,
    ruff: Option<&python::Invocation>,
) -> Vec<engine::ToolFailure> {
    if ruff.is_none() {
        return Vec::new();
    }
    setup
        .unreadable
        .iter()
        .filter(|config| config.holds_python)
        .map(|config| engine::ToolFailure {
            tool: "ruff".to_owned(),
            problem: engine::Problem::FileFailed,
            message: config.message(&setup.root, "linted"),
        })
        .collect()
}

fn say_unreadable(configs: &[Unreadable], root: &Path, undone: &str) -> Result<()> {
    let mut err = rasp_write::stderr().lock();
    for config in configs {
        writeln!(err, "error: {}", config.message(root, undone))?;
    }
    Ok(())
}

fn finish_lint(
    setup: Setup,
    ruff: Option<python::Invocation>,
    script: Option<oxlint::Invocation>,
    to_file: Option<(PathBuf, Format)>,
) -> Result<ExitCode> {
    let mut unreadable = setup.unreadable.clone();
    unreadable.retain(|config| config.holds_python && ruff.is_some());
    let root = setup.root.clone();
    let code = lint_with(setup, ruff, script, to_file)?;
    if unreadable.is_empty() {
        return Ok(code);
    }
    say_unreadable(&unreadable, &root, "linted")?;
    Ok(ExitCode::from(2))
}

fn lint_with(
    setup: Setup,
    ruff: Option<python::Invocation>,
    script: Option<oxlint::Invocation>,
    to_file: Option<(PathBuf, Format)>,
) -> Result<ExitCode> {
    if let Some((path, format)) =
        to_file.filter(|_| ruff.as_ref().is_none_or(|python| !python.standalone))
    {
        return lint_to_file(&path, format, &setup, ruff, script);
    }
    let merging = merges(&setup.extras.rest)
        && ruff
            .as_ref()
            .is_none_or(|python| !python.stdin && !python.standalone);
    if merging
        && ((format_value(&setup.extras.rest).is_none_or(schema_format)
            && (script.is_some() || ruff.is_some())
            && lint_targets(&setup).iter().all(|target| target.exists()))
            || (lint_targets(&setup) != [setup.cwd.clone()] && project_engines(&setup.cwd) > 1))
    {
        return merged_lint(&setup, ruff, script);
    }
    let found = scan(&setup, false, false)?;
    let engines = [!found.external.is_empty(), script.is_some(), ruff.is_some()];
    if merging
        && (engines.into_iter().filter(|used| *used).count() > 1
            || (format_value(&setup.extras.rest) != Some("json-lines")
                && splits(&setup, &found, ruff.as_ref())?))
    {
        return merged_lint(&setup, ruff, script);
    }
    let only = selection(
        &setup.root,
        setup.extras.staged,
        setup.extras.changed.as_deref(),
        setup.extras.affected.as_deref(),
    )?;
    let is_piped = ruff.as_ref().is_some_and(|python| python.stdin);
    let (external, incomplete) = if is_piped {
        (0, None)
    } else {
        external_into(
            &setup,
            &found.external,
            lint_format(&setup.extras.rest),
            &mut rasp_write::stdout().lock(),
        )?
    };
    let quiet = setup.extras.rest.iter().any(|arg| is_quiet(arg));
    if setup.extras.rest.iter().any(|arg| is_silent(arg)) {
        crate::keep::hush();
    }
    let linted = (!quiet
        && std::io::stderr().is_terminal()
        && matches!(
            lint_format(&setup.extras.rest),
            Format::Pretty | Format::Compact
        ))
    .then(|| {
        let found = setup.languages(&lint_targets(&setup));
        scan(&setup, found.python, found.scripts).map(|scan| scan.checked)
    })
    .transpose()?;
    let mut codes = vec![external];
    if let Some(mut script) = script
        && pick_scripts(&setup, only.as_ref(), &mut script)
    {
        codes.push(if std::env::var_os(LINT_JSON).is_some() {
            script.accept_no_files();
            let mut json = Vec::new();
            let code = setup.forgiven(script_report(&setup, script, &mut json)?);
            rasp_write::stdout().lock().write_all(&json)?;
            code
        } else {
            setup.settle(oxlint::run(script)?)
        });
    }
    if let Some(first) = ruff {
        let mut setup = setup;
        setup.extras.rest = engine_args(&setup.extras.rest).0;
        let mut prepared = prepare_parsed(python::Mode::Check, setup, first)?;
        if let Some(invocation) = prepared.invocation.take() {
            let (runs, _) = check_runs(invocation, &found, &prepared)?;
            codes.push(report_ruff(runs, &prepared.ruff_args)?);
        }
    }
    if let Some(text) = incomplete.filter(|_| codes.len() > 1 && !quiet) {
        let mut out = rasp_write::stdout().lock();
        writeln!(out, "{} lint incomplete: {text}", Style::stdout().red("✗"))?;
    }
    if let Some(linted) = linted.filter(|_| codes.len() > 1) {
        crate::footer::say_beside_data(format!("Linted {}", plural(linted, "file")));
    }
    Ok(combine(&codes))
}

fn report_ruff(runs: Vec<python::Invocation>, args: &[OsString]) -> Result<u8> {
    let format = output_format(args).filter(|format| crate::ruff_reports::joins(format));
    let Some(format) = format.filter(|_| runs.len() > 1) else {
        return runs
            .into_iter()
            .try_fold(0, |worst, run| Ok(worst.max(python::run(run)?)));
    };
    let folder = tempfile::tempdir()?;
    let file = folder.path().join("report");
    let mut worst = 0;
    let mut reports = Vec::with_capacity(runs.len());
    for run in runs {
        let mut args = vec!["--output-file".into(), file.clone().into_os_string()];
        args.extend(run.user_args.iter().cloned());
        worst = worst.max(python::run(run.with_args(&args)?)?);
        reports.push(std::fs::read_to_string(&file)?);
    }
    let texts: Vec<&str> = reports.iter().map(String::as_str).collect();
    let report = crate::ruff_reports::join(format, &texts).unwrap_or_else(|| reports.concat());
    rasp_write::stdout().lock().write_all(report.as_bytes())?;
    Ok(worst)
}

fn languages(targets: &[PathBuf]) -> Languages {
    let mut python = false;
    let mut scripts = false;
    let (present, missing): (Vec<PathBuf>, Vec<PathBuf>) =
        targets.iter().cloned().partition(|target| target.exists());
    for path in missing.into_iter().chain(tools::walk_sources(&present)) {
        python |= python::is_python(&path);
        scripts |= oxlint::is_lintable(&path);
        if python && scripts {
            break;
        }
    }
    Languages { python, scripts }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum LogLevel {
    Silent,
    Error,
    Warn,
    Log,
    Debug,
}

#[derive(Debug, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent CLI flags map naturally to bools"
)]
struct WebFlags {
    check: bool,
    diff: bool,
    list_different: bool,
    quiet: bool,
    no_config: bool,
    stdin_filepath: Option<PathBuf>,
    range: Option<fmt::Span>,
    range_start: Option<usize>,
    range_end: Option<usize>,
    formatter_config: Option<PathBuf>,
    ignore_path: Vec<PathBuf>,
    log_level: Option<LogLevel>,
    strict: bool,
    ignore_unknown: bool,
}

impl WebFlags {
    const fn dry(&self) -> bool {
        self.check || self.diff || self.list_different
    }

    fn level(&self) -> LogLevel {
        let level = self.log_level.unwrap_or(LogLevel::Log);
        if self.quiet {
            level.min(LogLevel::Error)
        } else {
            level
        }
    }

    fn span(&self) -> Result<Option<fmt::Span>> {
        match (self.range, self.range_start, self.range_end) {
            (Some(span), None, None) => Ok(Some(span)),
            (None, Some(start), Some(end)) if start <= end => {
                Ok(Some(fmt::Span::Bytes(start, end)))
            }
            (None, None, None) => Ok(None),
            _ => {
                bail!("use either --range or both --range-start and --range-end, with start <= end")
            }
        }
    }
}

fn parse_log_level(value: &str) -> Result<LogLevel> {
    Ok(match value {
        "silent" => LogLevel::Silent,
        "error" => LogLevel::Error,
        "warn" => LogLevel::Warn,
        "log" => LogLevel::Log,
        "debug" => LogLevel::Debug,
        other => bail!("--log-level must be silent, error, warn, log or debug, not `{other}`"),
    })
}

fn parse_line_range(value: &str) -> Result<fmt::Span> {
    let line = |part: &str| -> Result<usize> {
        let line = part.split(':').next().unwrap_or(part);
        line.parse::<usize>()
            .ok()
            .filter(|line| *line > 0)
            .with_context(|| format!("invalid line in --range `{value}`"))
    };
    let (start, end) = value.split_once('-').with_context(|| {
        format!("--range takes START-END lines, like 10-20 or 10:1-20:5, not `{value}`")
    })?;
    let (start, end) = (line(start)?, line(end)?);
    if end < start {
        bail!("--range end line comes before its start line");
    }
    Ok(fmt::Span::Lines(start, end))
}

fn parse_offset(flag: &str, value: &str) -> Result<usize> {
    value
        .parse()
        .with_context(|| format!("{flag} takes a byte offset, not `{value}`"))
}

fn one_by_one(raw: Vec<OsString>) -> Vec<OsString> {
    let mut is_name = false;
    raw.into_iter()
        .flat_map(|arg| {
            is_name |= arg == "--";
            let cluster = arg.to_str().and_then(|text| text.strip_prefix('-'));
            let cluster = cluster.filter(|flags| {
                flags.len() > 1
                    && flags.contains(['l', 'u'])
                    && flags.chars().all(|flag| "lunqsv".contains(flag))
            });
            cluster.filter(|_| !is_name).map_or_else(
                || vec![arg.clone()],
                |flags| {
                    flags
                        .chars()
                        .map(|flag| format!("-{flag}").into())
                        .collect()
                },
            )
        })
        .collect()
}

fn web_flags(raw: Vec<OsString>) -> Result<(WebFlags, Vec<OsString>)> {
    let mut flags = WebFlags::default();
    let mut rest = Vec::with_capacity(raw.len());
    let mut args = one_by_one(raw).into_iter();
    while let Some(arg) = args.next() {
        let Some(text) = arg.to_str().map(str::to_owned) else {
            rest.push(arg);
            continue;
        };
        if text == "--" {
            rest.push(arg);
            rest.extend(args.by_ref());
            break;
        }
        let (name, inline) = match text.split_once('=') {
            Some((name, value)) if name.starts_with("--") => {
                (name.to_owned(), Some(value.to_owned()))
            }
            _ => (text.clone(), None),
        };
        let mut value = |flag: &str| -> Result<String> {
            if let Some(value) = inline.clone() {
                return Ok(value);
            }
            args.next()
                .and_then(|value| value.into_string().ok())
                .with_context(|| format!("{flag} needs a value"))
        };
        match name.as_str() {
            "-l" | "--list-different" => flags.list_different = true,
            "--no-config" => flags.no_config = true,
            "--strict" => flags.strict = true,
            "-u" | "--ignore-unknown" => flags.ignore_unknown = true,
            "--stdin-filepath" | "--stdin-filename" => {
                flags.stdin_filepath = Some(PathBuf::from(value(&name)?));
            }
            "--range-start" => flags.range_start = Some(parse_offset(&name, &value(&name)?)?),
            "--range-end" => flags.range_end = Some(parse_offset(&name, &value(&name)?)?),
            "--ignore-path" => flags.ignore_path.push(PathBuf::from(value(&name)?)),
            "--log-level" => flags.log_level = Some(parse_log_level(&value(&name)?)?),
            "--range" => {
                let range = value(&name)?;
                flags.range = Some(parse_line_range(&range)?);
                rest.push(format!("--range={range}").into());
            }
            "--config" => {
                let config = value(&name)?;
                if fmt::is_formatter_config(Path::new(&config)) {
                    flags.formatter_config = Some(PathBuf::from(config));
                } else {
                    rest.push("--config".into());
                    rest.push(config.into());
                }
            }
            _ => {
                match name.as_str() {
                    "--check" => flags.check = true,
                    "--diff" => flags.diff = true,
                    "-q" | "--quiet" => flags.quiet = true,
                    "-s" | "--silent" => flags.log_level = Some(LogLevel::Silent),
                    _ => {}
                }
                rest.push(arg);
            }
        }
    }
    if flags.level() < LogLevel::Error {
        crate::keep::hush();
    }
    Ok((flags, rest))
}

fn python_targets(
    invocation: python::Invocation,
    has_dash: bool,
    rest: &[OsString],
    overrides: &[String],
) -> Result<Option<python::Invocation>> {
    let mode = python::Mode::Format;
    if let Some(path) = &invocation.stdin_name {
        let python = is_python_input(path, mode)
            || (has_dash && is_plain_name(path))
            || (!is_other_language(path) && invocation.maps(path)?);
        return Ok(python.then_some(invocation));
    }
    Ok(python_only(invocation, rest, mode, overrides))
}

fn is_python_input(path: &Path, mode: python::Mode) -> bool {
    let is_shouted = path.extension().is_some_and(|ext| {
        ["py", "pyi", "pyw"]
            .iter()
            .any(|known| ext.eq_ignore_ascii_case(known))
    });
    is_shouted
        || python::is_python(path)
        || python::is_named(path, mode)
        || (!engine::is_stream(path) && python_script(path).unwrap_or(false))
}

fn is_python_file(path: &Path, mode: python::Mode) -> bool {
    python::is_python(path)
        || python::is_named(path, mode)
        || engine::is_stream(path)
        || python_script(path).unwrap_or(false)
}

fn is_plain_name(path: &Path) -> bool {
    path.extension().is_none()
        && !is_other_language(path)
        && path
            .file_name()
            .is_some_and(|name| !name.as_encoded_bytes().starts_with(b"."))
        && (engine::is_stream(path) || !interpreter(path).is_ok_and(|name| name.is_some()))
}

fn is_other_language(path: &Path) -> bool {
    oxlint::is_lintable(path)
        || tools::linter(path).is_some()
        || path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| fmt::Kind::detect(name).is_some())
}

pub(crate) fn python_script(path: &Path) -> std::io::Result<bool> {
    if path.extension().is_some() {
        return Ok(false);
    }
    Ok(interpreter(path)?.is_some_and(|name| name.starts_with("python")))
}

fn interpreter(path: &Path) -> std::io::Result<Option<String>> {
    let mut head = Vec::new();
    _ = std::fs::File::open(path)?
        .take(256)
        .read_to_end(&mut head)?;
    let Some(command) = head.strip_prefix(b"#!") else {
        return Ok(None);
    };
    let line = command
        .split(|byte| *byte == b'\n')
        .next()
        .unwrap_or_default();
    let line = String::from_utf8_lossy(line);
    let mut words = line
        .split_whitespace()
        .filter(|word| !word.starts_with('-'))
        .map(|word| word.rsplit('/').next().unwrap_or(word));
    let program = words.next();
    let interpreter = if program == Some("env") {
        words.next()
    } else {
        program
    };
    Ok(interpreter.map(str::to_owned))
}

fn python_only(
    invocation: python::Invocation,
    rest: &[OsString],
    mode: python::Mode,
    overrides: &[String],
) -> Option<python::Invocation> {
    if invocation.stdin || invocation.files.is_empty() {
        return Some(invocation);
    }
    let (kept, dropped): (Vec<&PathBuf>, Vec<&PathBuf>) =
        invocation.files.iter().partition(|file| {
            (!file.exists() && !oxlint::is_lintable(file))
                || file.is_dir()
                || is_python_file(file, mode)
        });
    if kept.is_empty() {
        return None;
    }
    if dropped.is_empty() {
        return Some(invocation);
    }
    let args = without_paths(&invocation, rest, &dropped);
    Some(python::parse(mode, &args, overrides).unwrap_or_else(|error| error.exit()))
}

fn say_too_deep(paths: &[PathBuf], level: LogLevel) -> Result<()> {
    if paths.is_empty() || level < LogLevel::Error {
        return Ok(());
    }
    let cwd = std::env::current_dir()?;
    let mut err = rasp_write::stderr().lock();
    for path in paths {
        writeln!(
            err,
            "error: Failed to format {}: nested more than {} levels deep, too deep to format",
            path.strip_prefix(&cwd).unwrap_or(path).display(),
            fmt::depth::MAX_NESTING
        )?;
    }
    Ok(())
}

struct RuffHome {
    home: Arc<config::Home>,
    typed: bool,
    files: Vec<PathBuf>,
}

enum Homes {
    One,
    Alike(Vec<PathBuf>),
    Several(Vec<RuffHome>),
}

impl Homes {
    fn asked(&self) -> Option<Vec<PathBuf>> {
        match self {
            Self::One => Some(Vec::new()),
            Self::Alike(folders) => Some(folders.clone()),
            Self::Several(_) => None,
        }
    }
}

struct Split {
    runs: Option<Vec<python::Invocation>>,
    asked: Option<Vec<PathBuf>>,
}

fn one_home(tree: &config::Tree, root: &Path, cwd: &Path, files: &[PathBuf]) -> Result<bool> {
    let at_root = tree.home(root)?;
    let mut canonical = crate::canonical::Canonical::default();
    let mut last = PathBuf::new();
    for file in files {
        let given = cwd.join(file);
        let Ok(path) = canonical.path(&given) else {
            return Ok(false);
        };
        if path != given {
            return Ok(false);
        }
        let dir = path.parent().unwrap_or(root);
        if dir.as_os_str() == last.as_os_str() {
            continue;
        }
        dir.clone_into(&mut last);
        if !Arc::ptr_eq(&tree.home(dir)?, &at_root) {
            return Ok(false);
        }
    }
    Ok(true)
}

fn ruff_homes(
    tree: &config::Tree,
    root: &Path,
    files: &[PathBuf],
    named: &[PathBuf],
) -> Result<Homes> {
    if files.is_empty() {
        return Ok(Homes::One);
    }
    let cwd = std::env::current_dir()?.canonicalize()?;
    if one_home(tree, root, &cwd, files)? {
        return Ok(Homes::One);
    }
    let simple = dunce::simplified(root);
    let mut canonical = crate::canonical::Canonical::default();
    let mut absolute = |file: &PathBuf| {
        let path: PathBuf = cwd.join(file).components().collect();
        let path = canonical.path(&path).unwrap_or(path);
        match path.strip_prefix(simple) {
            Ok(rel) if simple != root => root.join(rel),
            _ => path,
        }
    };
    let named: HashSet<PathBuf> = named
        .iter()
        .map(|file| absolute(&engine::without_parents(&cwd.join(file))))
        .collect();
    let mut given: HashMap<PathBuf, Vec<PathBuf>> = HashMap::new();
    for file in files {
        given.entry(absolute(file)).or_default().push(file.clone());
    }
    let at_root = python::settings(&tree.home(root)?.config);
    let mut keyed: BTreeMap<(Vec<String>, bool), RuffHome> = BTreeMap::new();
    let mut kept = 0;
    for group in tree.partition(given.keys().cloned().collect())? {
        let settings = python::settings(&group.home.config);
        let guarded = python::sets_excludes(&group.home.config);
        for path in &group.files {
            let named = named.contains(path);
            if !named && group.home.excludes(path) {
                continue;
            }
            let typed = named && guarded;
            let run = keyed
                .entry((settings.clone(), typed))
                .or_insert_with(|| RuffHome {
                    home: Arc::clone(&group.home),
                    typed,
                    files: Vec::new(),
                });
            let paths = given.get(path).map_or(&[][..], Vec::as_slice);
            run.files.extend_from_slice(paths);
            kept += paths.len();
        }
    }
    if kept == files.len() && keyed.keys().all(|(settings, _)| *settings == at_root) {
        let folders: BTreeSet<&Path> = given.keys().filter_map(|path| path.parent()).collect();
        return Ok(Homes::Alike(
            folders.into_iter().map(Path::to_path_buf).collect(),
        ));
    }
    for run in keyed.values_mut() {
        run.files.sort();
    }
    Ok(Homes::Several(keyed.into_values().collect()))
}

fn check_runs(
    invocation: python::Invocation,
    scan: &Scan,
    prepared: &Prepared,
) -> Result<(Vec<python::Invocation>, Option<Vec<PathBuf>>)> {
    let files = if scan.nested {
        ruff_files(&invocation)
    } else {
        Vec::new()
    };
    let split = ruff_runs(python::Mode::Check, &invocation.user_args, &files, prepared)?;
    let runs = split.runs.unwrap_or_else(|| vec![invocation]);
    Ok((runs, split.asked))
}

fn ruff_runs(
    mode: python::Mode,
    user_args: &[OsString],
    files: &[PathBuf],
    prepared: &Prepared,
) -> Result<Split> {
    let forced = python::forces_excludes(user_args);
    let named = if forced { &[] } else { prepared.typed() };
    let homes = ruff_homes(&prepared.tree, &prepared.root, files, named)?;
    let asked = homes.asked();
    let Homes::Several(mut homes) = homes else {
        return Ok(Split { runs: None, asked });
    };
    let invocation = python::parse(mode, user_args, &prepared.overrides)?;
    let options = python::without_files(mode, &invocation);
    if !forced {
        typed_folders(mode, &options, &mut homes, prepared)?;
    }
    if homes.is_empty() && mode == python::Mode::Check {
        let mut args = options;
        force_excludes(&mut args);
        args.extend(["--exclude".into(), "*".into()]);
        args.extend(named.iter().map(|path| path.as_os_str().to_owned()));
        return Ok(Split {
            runs: Some(vec![python::parse(mode, &args, &prepared.overrides)?]),
            asked,
        });
    }
    let runs = homes
        .into_iter()
        .map(|RuffHome { home, typed, files }| {
            let mut args = options.clone();
            if !typed && !forced && python::sets_excludes(&home.config) {
                force_excludes(&mut args);
            }
            args.extend(files.iter().map(|file| file.as_os_str().to_owned()));
            let overrides = home_overrides(&home, &prepared.root);
            parse_for(mode, &args, &overrides, &home)
        })
        .collect::<Result<_>>()?;
    Ok(Split {
        runs: Some(runs),
        asked,
    })
}

fn force_excludes(args: &mut Vec<OsString>) {
    args.retain(|arg| arg != "--no-force-exclude" && arg != "--force-exclude");
    args.insert(0, "--force-exclude".into());
}

fn parse_for(
    mode: python::Mode,
    args: &[OsString],
    overrides: &[String],
    home: &config::Home,
) -> Result<python::Invocation> {
    python::parse(mode, args, overrides).map_err(|error| {
        let reason = error.to_string();
        let reason = reason.trim_start_matches("error: ").trim_end();
        anyhow::anyhow!("invalid [lint.python] in {}: {reason}", home.shown_file())
    })
}

fn typed_folders(
    mode: python::Mode,
    options: &[OsString],
    homes: &mut Vec<RuffHome>,
    prepared: &Prepared,
) -> Result<()> {
    let folders: Vec<&PathBuf> = prepared
        .typed()
        .iter()
        .filter(|path| path.is_dir())
        .collect();
    if folders.is_empty() {
        return Ok(());
    }
    let mut lifted = Vec::new();
    for run in &mut *homes {
        if run.typed || !python::sets_excludes(&run.home.config) {
            continue;
        }
        let overrides = home_overrides(&run.home, &prepared.root);
        for folder in &folders {
            let resolve = |force: bool| -> Result<Vec<PathBuf>> {
                let mut args = options.to_vec();
                if force {
                    force_excludes(&mut args);
                }
                args.push(folder.as_os_str().to_owned());
                python::resolved(mode, &parse_for(mode, &args, &overrides, &run.home)?)
            };
            if !run.files.iter().any(|file| below(folder, file)) || !resolve(true)?.is_empty() {
                continue;
            }
            let real = |file: &PathBuf| file.canonicalize().unwrap_or_else(|_| file.clone());
            let kept: HashSet<PathBuf> = resolve(false)?.iter().map(real).collect();
            let (inside, outside) = std::mem::take(&mut run.files)
                .into_iter()
                .partition(|file| below(folder, file));
            run.files = outside;
            let inside: Vec<PathBuf> = inside;
            let files: Vec<PathBuf> = inside
                .into_iter()
                .filter(|file| kept.contains(&real(file)))
                .collect();
            if !files.is_empty() {
                lifted.push(RuffHome {
                    home: Arc::clone(&run.home),
                    typed: true,
                    files,
                });
            }
        }
    }
    homes.append(&mut lifted);
    homes.retain(|run| !run.files.is_empty());
    Ok(())
}

fn below(folder: &Path, file: &Path) -> bool {
    file.starts_with(folder)
        || std::path::absolute(file).is_ok_and(|file| {
            file.starts_with(folder)
                || file
                    .canonicalize()
                    .is_ok_and(|file| file.starts_with(folder))
        })
}

fn home_overrides(home: &config::Home, root: &Path) -> Vec<String> {
    let mut overrides = python::settings(&home.config);
    overrides.extend(python::cache_dir(&home.config, root));
    overrides
}

fn blocks_by_home(
    prepared: &Prepared,
    blocks: &mut python::Blocks,
) -> Result<Option<Vec<PathBuf>>> {
    let homes = ruff_homes(&prepared.tree, &prepared.root, &blocks.files(), &[])?;
    let asked = homes.asked();
    let Homes::Several(homes) = homes else {
        return Ok(asked);
    };
    let mode = python::Mode::Format;
    let invocation = python::parse(mode, &prepared.ruff_args, &prepared.overrides)?;
    let options = python::without_files(mode, &invocation);
    for RuffHome { home, files, .. } in homes {
        let mut args = options.clone();
        args.extend(files.into_iter().map(PathBuf::into_os_string));
        blocks.extend(python::blocks(
            &args,
            &home_overrides(&home, &prepared.root),
        )?);
    }
    Ok(asked)
}

fn format_homes(
    runs: Vec<python::Invocation>,
    (summarized, terse): (bool, bool),
    format: Option<&str>,
) -> Result<(Option<ruff_capture::Captured>, Vec<PathBuf>)> {
    let mut captured = Vec::with_capacity(runs.len());
    let mut too_deep = Vec::new();
    for run in runs {
        let run = ruff_capture::Run::start(run, summarized, terse)?;
        let (more, mut deep) = run.format(run.find()?)?;
        captured.extend(more);
        too_deep.append(&mut deep);
    }
    too_deep.sort_unstable();
    Ok((ruff_capture::merge(captured, format), too_deep))
}

fn splits(setup: &Setup, found: &Scan, ruff: Option<&python::Invocation>) -> Result<bool> {
    let files = ruff
        .filter(|_| found.nested)
        .map_or_else(Vec::new, ruff_files);
    let named = ruff
        .filter(|_| !setup.extras.scoped())
        .map_or(&[][..], |invocation| &invocation.files);
    let homes = ruff_homes(&setup.tree, &setup.root, &files, named)?;
    Ok(matches!(homes, Homes::Several(_)))
}

fn ruff_files(invocation: &python::Invocation) -> Vec<PathBuf> {
    if invocation.stdin || invocation.one_config {
        return Vec::new();
    }
    python::resolved(python::Mode::Check, invocation).unwrap_or_default()
}

struct Ruff {
    captured: Option<ruff_capture::Captured>,
    others: Option<output::Others>,
    unexplained: bool,
}

enum Native {
    Stdin(u8),
    Report(fmt::Report),
}

fn python_tally(
    captured: Option<&ruff_capture::Captured>,
    too_deep: usize,
) -> Option<output::Others> {
    let Some(captured) = captured else {
        return (too_deep > 0).then_some(output::Others {
            changed: 0,
            failed: too_deep,
            files: too_deep,
            duration: std::time::Duration::ZERO,
        });
    };
    let tally = captured.tally?;
    let accounted = tally.changed + tally.unchanged;
    let failed = if captured.code >= 2 {
        captured.failed.max(1)
    } else {
        0
    };
    Some(output::Others {
        changed: tally.changed,
        failed: failed + too_deep,
        files: accounted + failed + too_deep,
        duration: captured.duration,
    })
}

fn ruff_flags(flags: &WebFlags, rest: &mut Vec<OsString>) {
    if let Some(path) = &flags.stdin_filepath {
        rest.retain(|arg| arg != "-");
        let mut name = OsString::from("--stdin-filename=");
        name.push(path);
        rest.insert(0, name);
    }
    if flags.no_config {
        rest.insert(0, "--isolated".into());
    }
    if flags.list_different && !flags.check && !flags.diff {
        rest.insert(0, "--check".into());
    }
}

fn ruff_report(
    formatted: Result<(Option<ruff_capture::Captured>, Vec<PathBuf>)>,
    level: LogLevel,
    summarized: bool,
    codes: &mut Vec<u8>,
) -> Result<Option<Ruff>> {
    Ok(match formatted {
        Ok((captured, too_deep)) => {
            say_too_deep(&too_deep, level)?;
            if !too_deep.is_empty() {
                codes.push(2);
            }
            codes.extend(captured.as_ref().map(|captured| captured.code));
            if summarized {
                Some(Ruff {
                    others: python_tally(captured.as_ref(), too_deep.len()),
                    unexplained: captured
                        .as_ref()
                        .is_some_and(|captured| captured.code >= 2 && captured.failed == 0),
                    captured,
                })
            } else {
                if let Some(captured) = captured {
                    captured.print(false)?;
                }
                None
            }
        }
        Err(error) => {
            codes.push(2);
            if level >= LogLevel::Error {
                writeln!(rasp_write::stderr().lock(), "error: {error:#}")?;
            }
            summarized.then_some(Ruff {
                captured: None,
                others: Some(output::Others {
                    changed: 0,
                    failed: 1,
                    files: 1,
                    duration: std::time::Duration::ZERO,
                }),
                unexplained: false,
            })
        }
    })
}

fn as_json(python: python::Invocation) -> Result<python::Invocation> {
    if !matches!(ruff_json(&python.user_args), Some(JsonStyle::Report(_))) {
        return Ok(python);
    }
    let mut args = python.user_args.clone();
    ruff_capture::use_json(&mut args);
    Ok(python.with_args(&args)?)
}

fn format_files(raw: Vec<OsString>) -> Result<ExitCode> {
    let command = raw.clone();
    let (flags, mut rest) = web_flags(raw)?;
    let has_dash = rest.iter().any(|arg| arg == "-");
    ruff_flags(&flags, &mut rest);
    refuse_special(&named(&rest, &crate::canonical::working_folder()?))?;
    let setup = match again::format(&command, rest.clone(), &flags)? {
        ControlFlow::Break(code) => return Ok(code),
        ControlFlow::Continue(setup) => setup,
    };
    let mut prepared = prepare(python::Mode::Format, setup)?;
    let stdin = flags.stdin_filepath.is_some()
        || prepared
            .invocation
            .as_ref()
            .is_some_and(|invocation| invocation.stdin);
    let only_plain_files = !prepared.paths.is_empty()
        && prepared
            .paths
            .iter()
            .all(|path| path.is_file() && path.extension().is_none_or(|ext| ext != "md"));
    let range = flags.span()?;
    let mut codes = Vec::new();
    prepared.unreadable.retain(|config| config.holds_python);
    if !stdin && !prepared.unreadable.is_empty() {
        if flags.level() >= LogLevel::Error {
            say_unreadable(&prepared.unreadable, &prepared.root, "formatted")?;
        }
        codes.push(2);
    }
    let python = match prepared.invocation.take() {
        Some(invocation) => python_targets(invocation, has_dash, &rest, &prepared.overrides)?,
        None => None,
    };
    let native = python
        .as_ref()
        .is_none_or(|python| !python.stdin && python.range.is_none());
    let summarized = native && !flags.diff;
    let whole = python
        .as_ref()
        .is_some_and(|python| python.user_args == prepared.ruff_args);
    let python = python
        .map(|python| {
            if summarized {
                as_json(python)
            } else {
                Ok(python)
            }
        })
        .transpose()?;
    let terse = summarized && (flags.list_different || flags.level() < LogLevel::Log);
    let user_args = python
        .as_ref()
        .map_or_else(Vec::new, |python| python.user_args.clone());
    let mut run = None;
    match python {
        Some(python) if python.stdin => codes.push(python::run(python)?),
        Some(python) => {
            run = Some(ruff_capture::Run::start(python, summarized, terse));
        }
        None => {}
    }
    let found = run.as_ref().map(|run| match run {
        Ok(run) => run.find().map(|found| (run, found)),
        Err(error) => Err(anyhow::anyhow!("{error:#}")),
    });
    let mut blocks = if stdin || only_plain_files {
        python::Blocks::default()
    } else {
        match &found {
            Some(Ok((_, found))) if whole => found.blocks(),
            _ => python::blocks(&prepared.ruff_args, &prepared.overrides).unwrap_or_default(),
        }
    };
    let mut asked = blocks_by_home(&prepared, &mut blocks)?;
    let mut runs = None;
    if let Some(Ok((_, found))) = found.as_ref().filter(|_| native) {
        let split = ruff_runs(python::Mode::Format, &user_args, &found.files(), &prepared)?;
        runs = split.runs;
        asked = asked.zip(split.asked).map(|(mut folders, more)| {
            folders.extend(more);
            folders
        });
    }
    if let Some((_, trail)) = &mut prepared.memory {
        trail.ask(asked.as_deref().unwrap_or_default());
    }
    let known = match &found {
        Some(Ok((_, found)))
            if whole && summarized && asked.is_some() && prepared.memory.is_some() =>
        {
            Some((found.reach(), blocks.keys()))
        }
        _ => None,
    };
    let ruff = if let Some(found) = found {
        let format = output_format(&user_args);
        let formatted = found.and_then(|(run, found)| {
            runs.map_or_else(
                || run.format(found),
                |runs| format_homes(runs, (summarized, terse), format),
            )
        });
        ruff_report(formatted, flags.level(), summarized, &mut codes)?
    } else {
        None
    };
    if native {
        let files = Files {
            selected: None,
            blocks,
        };
        let (code, selected) = format_web(&prepared, &flags, range, ruff.as_ref(), files)?;
        if let Some(((known, ruff), selected)) = known.zip(ruff).zip(selected) {
            again::remember_format(prepared, ruff, &codes, selected, known);
        }
        codes.push(code);
    }
    Ok(combine(&codes))
}

struct Files {
    selected: Option<Vec<PathBuf>>,
    blocks: python::Blocks,
}

const MANY_SKIPPED: usize = 10;

fn warn_notes(report: &fmt::Report, level: LogLevel) -> Result<()> {
    if level >= LogLevel::Warn {
        let mut err = rasp_write::stderr().lock();
        for note in &report.notes {
            writeln!(err, "warning: {note}")?;
        }
        let mut by_reason: BTreeMap<&str, Vec<&Skipped>> = BTreeMap::new();
        for file in report
            .skipped
            .iter()
            .filter(|file| !file.said && !fmt::is_partly_formatted(file))
        {
            let kind = file
                .reason
                .split_once(" (")
                .map_or(file.reason.as_str(), |(kind, _)| kind);
            by_reason.entry(kind).or_default().push(file);
        }
        for files in by_reason.into_values() {
            let named = if files.len() > MANY_SKIPPED {
                1
            } else {
                files.len()
            };
            for Skipped { path, reason, .. } in files.iter().take(named) {
                writeln!(err, "warning: {}", fmt::left_unformatted(path, reason))?;
            }
            if files.len() > named {
                writeln!(
                    err,
                    "warning: the same holds for {}; `rasp fmt --check --output-format json` names each",
                    plural(files.len() - named, "more file")
                )?;
            }
        }
    }
    if level >= LogLevel::Log {
        tools::say_sql_dialects();
    }
    Ok(())
}

fn format_web(
    prepared: &Prepared,
    flags: &WebFlags,
    range: Option<fmt::Span>,
    ruff: Option<&Ruff>,
    files: Files,
) -> Result<(u8, Option<Vec<PathBuf>>)> {
    let mut selected = None;
    let native = native_report(prepared, flags, range, files, &mut selected);
    let code = web_code(prepared, flags, ruff, native)?;
    Ok((code, selected))
}

fn web_code(
    prepared: &Prepared,
    flags: &WebFlags,
    ruff: Option<&Ruff>,
    native: Result<Native>,
) -> Result<u8> {
    let captured = ruff.and_then(|ruff| ruff.captured.as_ref());
    let native = native.map(|native| match native {
        Native::Report(mut report) if captured.is_some() => {
            report.failed.retain(|failed| {
                !failed.unread || !python::is_python(&prepared.root.join(&failed.path))
            });
            Native::Report(report)
        }
        native => native,
    });
    if let Some(style) = ruff_json(&prepared.ruff_args).filter(|_| flags.dry() && !flags.diff) {
        return match native? {
            Native::Stdin(code) => {
                if let Some(captured) = captured {
                    captured.print(false)?;
                }
                Ok(code)
            }
            Native::Report(report) => {
                warn_notes(&report, flags.level())?;
                let code = fmt_json(&prepared.root, captured, &report, style)?;
                Ok(if refuses(prepared, flags, &report)? {
                    2
                } else {
                    code
                })
            }
        };
    }
    let others = match &native {
        Ok(Native::Report(report)) if report.has_summary() => ruff.and_then(|ruff| ruff.others),
        _ => None,
    };
    let level = flags.level();
    if let Some(captured) = captured {
        if captured.terse {
            captured.print_terse(flags.list_different, level >= LogLevel::Error)?;
        } else {
            captured.print(others.is_some())?;
        }
    }
    let report = match native? {
        Native::Stdin(code) => return Ok(code),
        Native::Report(report) => report,
    };
    let explained = ruff.is_some_and(|ruff| ruff.unexplained)
        && report.failed.iter().any(|failed| failed.unread);
    let others = others.map(|others| output::Others {
        failed: others.failed - usize::from(explained),
        files: others.files - usize::from(explained),
        ..others
    });
    let dry = flags.dry();
    warn_notes(&report, level)?;
    let mut out = rasp_write::stdout().lock();
    let mut err = rasp_write::stderr().lock();
    if level >= LogLevel::Debug {
        for (path, source) in &report.sources {
            writeln!(err, "debug: {path} uses {source}")?;
        }
    }
    if flags.list_different || level < LogLevel::Log {
        if flags.list_different {
            for changed in &report.changed {
                writeln!(out, "{}", changed.path)?;
            }
        }
        if level >= LogLevel::Error {
            for failed in &report.failed {
                writeln!(err, "error: {}: {}", failed.path, failed.message)?;
            }
        }
    } else if report.has_summary() {
        if flags.diff {
            for changed in &report.changed {
                if let Some(diff) = &changed.diff {
                    write!(out, "{diff}")?;
                }
            }
        }
        output::fmt_report(
            &mut out,
            &report,
            others.unwrap_or_default(),
            dry,
            Style::stdout(),
        )?;
    }
    let unchecked = refuses(prepared, flags, &report)?;
    Ok(if report.failed.is_empty() && !unchecked {
        u8::from(dry && !report.changed.is_empty())
    } else {
        2
    })
}

fn refuses(prepared: &Prepared, flags: &WebFlags, report: &fmt::Report) -> Result<bool> {
    let strict = strict::requested(flags.strict, prepared.home.config.fmt.strict);
    strict::conclude(&report.skipped, strict, flags.level() < LogLevel::Error)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JsonStyle {
    Array,
    Lines,
    Report(Format),
}

fn output_format(args: &[OsString]) -> Option<&str> {
    let mut value = None;
    let mut iter = args.iter().filter_map(|arg| arg.to_str());
    while let Some(arg) = iter.next() {
        if arg == "--output-format" {
            value = iter.next();
        } else if let Some(v) = arg.strip_prefix("--output-format=") {
            value = Some(v);
        }
    }
    value
}

fn ruff_json(args: &[OsString]) -> Option<JsonStyle> {
    match output_format(args) {
        Some("json") => Some(JsonStyle::Array),
        Some("json-lines") => Some(JsonStyle::Lines),
        Some("sarif") => Some(JsonStyle::Report(Format::Sarif)),
        Some("github") => Some(JsonStyle::Report(Format::Github)),
        Some("junit") => Some(JsonStyle::Report(Format::Junit)),
        Some("gitlab") => Some(JsonStyle::Report(Format::Gitlab)),
        _ => None,
    }
}

fn unformatted_files(root: &Path, items: &[serde_json::Value]) -> Vec<Diagnostic> {
    let position = |item: &serde_json::Value, place: &str, key: &str| {
        let number = item.get(place).and_then(|place| place.get(key));
        let number = number.and_then(serde_json::Value::as_u64).unwrap_or(1);
        usize::try_from(number).unwrap_or(1)
    };
    items
        .iter()
        .map(|item| Diagnostic {
            rule: item["code"].as_str().unwrap_or("unformatted").to_owned(),
            severity: Severity::Error,
            path: engine::relative(root, Path::new(item["filename"].as_str().unwrap_or(""))),
            line: position(item, "location", "row"),
            column: position(item, "location", "column"),
            end_line: position(item, "end_location", "row"),
            end_column: position(item, "end_location", "column"),
            message: item["message"].as_str().unwrap_or_default().to_owned(),
            source: None,
            fixable: false,
        })
        .collect()
}

fn unformatted(root: &Path, path: &str, code: &str, message: &str) -> serde_json::Value {
    let start = serde_json::json!({ "column": 1, "row": 1 });
    serde_json::json!({
        "cell": null,
        "code": code,
        "end_location": start,
        "filename": crate::slash::path(&dunce::simplified(root).join(path)),
        "fix": null,
        "location": start,
        "message": message,
        "name": code,
        "noqa_row": null,
        "severity": "error",
        "url": null,
    })
}

fn fmt_json(
    root: &Path,
    captured: Option<&ruff_capture::Captured>,
    report: &fmt::Report,
    style: JsonStyle,
) -> Result<u8> {
    let mut items: Vec<serde_json::Value> = captured.map_or_else(Vec::new, |captured| {
        serde_json::Deserializer::from_str(&captured.stdout)
            .into_iter::<serde_json::Value>()
            .map_while(Result::ok)
            .flat_map(|value| match value {
                serde_json::Value::Array(found) => found,
                other => vec![other],
            })
            .collect()
    });
    if report.failed.iter().any(|failed| failed.unread) {
        items.retain(|item| item["code"] != "io" || !item["filename"].is_null());
    }
    for changed in &report.changed {
        items.push(unformatted(
            root,
            &changed.path,
            "unformatted",
            &changed.kept.map_or_else(
                || "File would be reformatted".to_owned(),
                |reason| format!("File would be reformatted ({reason})"),
            ),
        ));
    }
    let mut err = rasp_write::stderr().lock();
    for failed in &report.failed {
        writeln!(err, "error: {}: {}", failed.path, failed.message)?;
        items.push(unformatted(
            root,
            &failed.path,
            "failed-to-format",
            &failed.message,
        ));
    }
    for (path, reason) in crate::skipped::all_unread() {
        let rel = engine::relative(root, &path);
        items.push(unformatted(root, &rel, "failed-to-format", &reason));
    }
    let base = dunce::simplified(root);
    items.sort_by_cached_key(|item| {
        let filename = Path::new(item["filename"].as_str().unwrap_or_default());
        let simple = dunce::simplified(filename);
        simple
            .strip_prefix(base)
            .unwrap_or(simple)
            .components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
    });
    let mut out = rasp_write::stdout().lock();
    match style {
        JsonStyle::Array => {
            let whole = serde_json::json!({ "diagnostics": items, "skipped": report.skipped });
            serde_json::to_writer_pretty(&mut out, &whole)?;
            writeln!(out)?;
        }
        JsonStyle::Lines => {
            let skipped = report
                .skipped
                .iter()
                .map(|file| serde_json::json!({ "skipped": file }));
            for item in items.into_iter().chain(skipped) {
                serde_json::to_writer(&mut out, &item)?;
                writeln!(out)?;
            }
        }
        JsonStyle::Report(format) => {
            let diagnostics = unformatted_files(root, &items);
            let named: BTreeSet<&str> = diagnostics.iter().map(|item| &*item.path).collect();
            let outcome = engine::Outcome {
                files_checked: report.files.max(named.len()),
                diagnostics,
                duration: report.duration,
                ..engine::Outcome::default()
            };
            output::render(&mut out, format, &outcome, &root.to_string_lossy())?;
        }
    }
    Ok(if report.failed.is_empty() {
        u8::from(!report.changed.is_empty())
    } else {
        2
    })
}

fn native_report(
    prepared: &Prepared,
    flags: &WebFlags,
    range: Option<fmt::Span>,
    files: Files,
    picked: &mut Option<Vec<PathBuf>>,
) -> Result<Native> {
    let level = flags.level();
    let discovery = if flags.no_config {
        fmt::Discovery::Off
    } else if let Some(path) = &flags.formatter_config {
        fmt::Discovery::Fixed(fmt::Resolver::explicit(&crate::canonical::named(path)?)?)
    } else {
        fmt::Discovery::Auto
    };
    let resolver = fmt::Resolver::new(
        &prepared.root,
        Arc::clone(&prepared.tree),
        discovery,
        &flags.ignore_path,
    )?;
    if let Some(path) = flags.stdin_filepath.as_ref() {
        let configured = prepared.home.config.fmt.strict;
        return format_stdin(flags, &resolver, &prepared.root, path, range, configured)
            .map(Native::Stdin);
    }
    let single_file = matches!(prepared.paths.as_slice(), [only] if only.is_file());
    if range.is_some() && !single_file {
        bail!("--range needs exactly one file or --stdin-filepath");
    }
    let dry = flags.dry();
    let mode = fmt::Mode {
        saves: (!dry).then(crate::write::formatted),
        diff: flags.diff,
        range,
        trace: level >= LogLevel::Debug,
        unknown: if flags.ignore_unknown
            || std::env::var_os(crate::skipped::IGNORE_UNKNOWN).is_some()
        {
            fmt::Unknown::Ignored
        } else {
            fmt::Unknown::Fails
        },
        python_blocks: files.blocks,
    };
    let request = Request {
        root: &prepared.root,
        tree: &prepared.tree,
        paths: prepared.paths.clone(),
        only: prepared.only.clone(),
        fix: false,
        rule_filter: Vec::new(),
    };
    let selected = if let Some(selected) = files.selected {
        selected
    } else {
        let selected = fmt::select(&request, &resolver)?;
        if prepared.memory.is_some() {
            *picked = Some(selected.clone());
        }
        selected
    };
    fmt::run(&request, selected, &resolver, mode, &|_| {}).map(Native::Report)
}

fn is_left_out(resolver: &fmt::Resolver, root: &Path, path: &Path, bytes: &[u8]) -> Result<bool> {
    let text = String::from_utf8_lossy(bytes);
    Ok(resolver.ignored(path)
        || tools::in_scope(root, vec![path.to_path_buf()], true, Some(&text))?.is_empty())
}

fn piped_error(level: LogLevel, path: &Path, reason: &str) -> Result<()> {
    if level >= LogLevel::Error {
        writeln!(
            rasp_write::stderr().lock(),
            "error: {}: {reason}",
            path.display()
        )?;
    }
    Ok(())
}

fn format_stdin(
    flags: &WebFlags,
    resolver: &fmt::Resolver,
    root: &Path,
    path: &Path,
    range: Option<fmt::Span>,
    strict: bool,
) -> Result<u8> {
    let level = flags.level();
    let strict = strict::requested(flags.strict, strict);
    let quiet = level < LogLevel::Error;
    let mut bytes = Vec::new();
    _ = std::io::stdin().read_to_end(&mut bytes)?;
    let absolute = crate::canonical::named(path)?;
    let rel = engine::relative(root, &absolute);
    let written = engine::without_parents(&crate::canonical::as_written(root, path)?);
    let ignored = is_left_out(resolver, root, &absolute, &bytes)?
        || (written != absolute
            && (is_left_out(resolver, root, &written, &bytes)?
                || tools::ruby::excludes_link(root, &written)));
    if let Some(reason) = fmt::not_text(&rel, &bytes) {
        if !flags.dry() {
            rasp_write::stdout().lock().write_all(&bytes)?;
        }
        if ignored || engine::skip_by_name(&rel) || tools::rustfmt::is_left_out(&absolute) {
            return Ok(0);
        }
        if flags.dry() {
            piped_error(level, path, &fmt::unchecked_text(reason))?;
            return Ok(2);
        }
        if level >= LogLevel::Warn {
            writeln!(
                rasp_write::stderr().lock(),
                "warning: {}",
                fmt::left_unformatted(&path.display().to_string(), reason)
            )?;
        }
        let fails = strict::conclude(&[Skipped::new(&rel, reason)], strict, quiet)?;
        return Ok(if fails { 2 } else { 0 });
    }
    let text = String::from_utf8(bytes)?;
    let mut skipped = crate::skipped::reported(root);
    let formatted = if ignored {
        None
    } else {
        match fmt::format_file(root, resolver, &absolute, &rel, &text, range) {
            Ok(formatted) => formatted,
            Err(error) if error.is::<fmt::LeftAlone>() => {
                let file = Skipped::new(&rel, error.to_string());
                if !crate::skipped::is_left_out_by_project(&file) {
                    resolver.warn(fmt::left_unformatted(
                        &path.display().to_string(),
                        &file.reason,
                    ));
                }
                skipped.push(file);
                None
            }
            Err(error) => {
                piped_error(level, path, &fmt::problem(&error))?;
                return Ok(2);
            }
        }
    };
    if level >= LogLevel::Log && resolver.unchecked().is_some() {
        tools::say_sql_dialects();
    }
    if flags.dry()
        && let Some(reason) = resolver.unchecked()
    {
        piped_error(level, path, &reason)?;
        return Ok(2);
    }
    if let Some(reason) = resolver.untouched() {
        skipped.push(Skipped::new(&rel, reason));
    }
    let layout = crate::keep::Change::Layout;
    let kept = formatted
        .as_ref()
        .filter(|formatted| **formatted != text)
        .and_then(|formatted| crate::keep::refused(&absolute, &text, formatted, layout));
    if let Some(keep) = kept {
        crate::keep::note_left(&absolute, keep);
    }
    let formatted = formatted
        .filter(|_| kept.is_none())
        .unwrap_or_else(|| text.clone());
    if level >= LogLevel::Warn {
        let built = (!ignored)
            .then(|| resolver.included(&absolute).ok())
            .flatten()
            .and_then(|included| crate::keep::Keep::skips_layout(&rel, &text, included))
            .map_or_default(|keep| crate::keep::summary("skipped", &[(keep, rel.clone())]));
        let mut err = rasp_write::stderr().lock();
        for note in resolver
            .notes()
            .into_iter()
            .chain(tools::take_notes())
            .chain(built)
        {
            writeln!(err, "warning: {note}")?;
        }
    }
    let differs = kept.is_some() || formatted != text;
    let mut out = rasp_write::stdout().lock();
    if flags.list_different {
        if differs {
            writeln!(out, "{}", path.display())?;
        }
    } else if flags.diff {
        write!(out, "{}", fmt::unified_diff(&rel, &text, &formatted))?;
    } else if flags.check {
        if differs && level >= LogLevel::Log {
            writeln!(out, "{} is not formatted", path.display())?;
        }
    } else {
        out.write_all(formatted.as_bytes())?;
    }
    drop(out);
    if strict::conclude(&skipped, strict, quiet)? {
        return Ok(2);
    }
    Ok(u8::from(kept.is_some() || flags.dry() && differs))
}

fn print_licenses() -> Result<ExitCode> {
    const OWN: &str = include_str!("../LICENSE");
    const OTHERS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/licenses.gz"));
    let mut out = std::io::stdout().lock();
    writeln!(out, "{OWN}")?;
    _ = std::io::copy(&mut flate2::read::GzDecoder::new(OTHERS), &mut out)?;
    crate::footer::say_beside_data("Printed the licenses");
    Ok(ExitCode::SUCCESS)
}

fn list_rules(json: bool) -> Result<ExitCode> {
    let mut out = std::io::stdout().lock();
    if json {
        let rows: Vec<_> = CATALOG
            .iter()
            .map(|m| serde_json::json!({ "id": m.id, "summary": m.summary, "recommended": m.recommended, "strict": m.strict, "fixable": m.fixable }))
            .collect();
        serde_json::to_writer_pretty(&mut out, &rows)?;
        writeln!(out)?;
        return Ok(ExitCode::SUCCESS);
    }
    let style = Style::stdout();
    for m in CATALOG {
        let fix = if m.fixable {
            style.green(" fix")
        } else {
            "    ".to_owned()
        };
        writeln!(
            out,
            "{:<22}{:<9}{:<9}{}  {}",
            style.bold(m.id),
            m.recommended.label(),
            m.strict.label(),
            fix,
            style.dim(m.summary)
        )?;
    }
    crate::footer::say(format!("Listed {}", plural(CATALOG.len(), "rule")));
    Ok(ExitCode::SUCCESS)
}

fn explain(rule: &str) -> Result<ExitCode> {
    let Some(meta) = rules::meta(rule) else {
        let ids: Vec<&str> = CATALOG.iter().map(|meta| meta.id).collect();
        bail!("{}", rules::unknown(rule, "", &ids));
    };
    let mut out = std::io::stdout().lock();
    writeln!(out, "{}\n\n{}\n", meta.id, meta.summary)?;
    writeln!(
        out,
        "recommended preset: {}\nstrict preset:      {}\nautofix:            {}",
        meta.recommended.label(),
        meta.strict.label(),
        if meta.fixable { "yes" } else { "no" }
    )?;
    writeln!(
        out,
        "\nConfigure in rasp.toml:\n\n[rules]\n{} = \"error\"\n\nSuppress one line with a `rasp-ignore {}` comment.",
        meta.id, meta.id
    )?;
    crate::footer::say(format!("Explained {}", meta.id));
    Ok(ExitCode::SUCCESS)
}

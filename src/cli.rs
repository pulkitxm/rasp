use std::cell::LazyCell;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::ffi::{OsStr, OsString};
use std::io::{IsTerminal, Read, Write};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand};
use rustc_hash::FxHashSet;
use serde::{Serialize, de::DeserializeOwned};

use crate::agents::{self, hook};
use crate::config;
use crate::crash;
use crate::daemon;
use crate::diagnostic::{Diagnostic, Severity};
use crate::engine::{self, Request};
use crate::files::{self, FilesArgs};
use crate::fmt;
use crate::fmt_output;
use crate::hooks;
use crate::i18n;
use crate::lint_formats;
use crate::loc::{self, LocArgs};
use crate::look;
use crate::lsp::details;
use crate::memory::Memory;
use crate::output::{self, Format};
use crate::oxlint;
use crate::pipeline;
use crate::progress::Spinner;
use crate::python::{self, Unreadable};
use crate::ruff_capture;
use crate::rules::{self, CATALOG};
use crate::script::ScriptKind;
use crate::skipped::Skipped;
use crate::spell;
use crate::strict::{self, Gate};
use crate::style::{Style, plural, thousands, visible_but_colored, visible_lines};
use crate::survey::{Follow, Languages, Survey, Surveys, Trail};
use crate::tools;
use crate::tools::proto_breaking::Chosen as Compared;
use crate::workspaces;

mod again;
mod alone;
mod choice;
mod homes;
mod later;
mod nothing;

use again::Python;
use choice::{Choice, Chosen, beside, remembering};
use later::Later;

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
        #[arg(long, help = "Print the rules as JSON")]
        json: bool,
    },
    #[command(about = "Explain one rule")]
    Explain {
        #[arg(help = "Rule id, such as trailing-whitespace")]
        rule: String,
    },
    #[command(
        about = "Format files: Python through ruff format with full parity, other languages with built-in formatters and official tools",
        disable_help_flag = true
    )]
    Fmt {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<OsString>,
    },
    #[command(
        about = "Lint files: Python through ruff check with full parity, JS and TS through oxlint, other languages with built-in linters and official tools",
        disable_help_flag = true
    )]
    Lint {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<OsString>,
    },
    #[command(
        about = "Find misspelled words, honoring [spell] in rasp.toml, or else the project's typos config (_typos.toml, typos.toml, .typos.toml or [tool.typos]). `--fix` corrects comments and prose, never names or strings"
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
    #[command(
        about = "Run a language server over stdio: findings, formatting and fixes as you type, in any editor"
    )]
    Lsp(crate::lsp::LspArgs),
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
            help = "Wire hooks, MCP, the rasp skills and a section about `rasp ci` into coding agents: claude, codex, cursor, gemini, windsurf, cline, zed, copilot, opencode, qwen or all; without a list, Claude Code plus every agent whose config file or directory exists"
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
        #[arg(
            long,
            conflicts_with_all = ["undo", "ci"],
            help = "Run the project's CI on this machine: import the CI it has into rasp.toml and install git hooks that run it before a commit and a push"
        )]
        local_ci: bool,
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
        about = "Import the settings of knip, depcheck, typos, actionlint, oxlint, ESLint, Biome, Prettier, swift-format, Black, isort and Flake8 into the configs rasp reads"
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
    #[command(
        about = "Run the project's CI on this machine: the ci pipeline of rasp.toml, with a summary and the time of each task"
    )]
    Ci(Later<crate::ci::CiArgs>),
    #[command(about = "Print the task graph a run would execute and what is cached")]
    Plan(pipeline::PlanArgs),
    #[command(
        about = "Deploy the project the way rasp.toml says: what runs before, the command, a check that it works, and a way back"
    )]
    Deploy(Later<crate::deploy::DeployArgs>),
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
    #[command(
        about = "Watch the project and check what changed, and what depends on it, after every save"
    )]
    Watch(crate::watch::WatchArgs),
    #[command(
        about = "Show or stop the background process that keeps this project's results in memory"
    )]
    Daemon {
        #[command(subcommand)]
        command: daemon::DaemonCommand,
    },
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
        #[arg(long, help = "Print the numbers as JSON")]
        json: bool,
    },
    #[command(about = "Delete cached task results and per-file results")]
    Clean {
        #[arg(long, help = "Delete per-file results for every repository")]
        all: bool,
    },
}

#[derive(Debug, Args, Clone, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent CLI flags map naturally to bools"
)]
pub(crate) struct CheckArgs {
    #[arg(help = "Files or directories to check, defaults to the project root")]
    paths: Vec<PathBuf>,
    #[arg(long, hide = true, value_name = "LIST", conflicts_with = "paths")]
    files_from: Option<PathBuf>,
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

fn names_first(mut args: Vec<OsString>) -> Vec<OsString> {
    let is_option = |arg: &OsString| arg.as_encoded_bytes().starts_with(b"-");
    let Some(command) = args.iter().skip(1).position(|arg| !is_option(arg)) else {
        return args;
    };
    let first = command + 2;
    if !args
        .get(command + 1)
        .is_some_and(|name| name == "fmt" || name == "lint")
    {
        return args;
    }
    let Some(end) = args.iter().skip(first).position(|arg| arg == "--") else {
        return args;
    };
    let mut names = args.split_off(first + end);
    for name in &mut names {
        if is_option(name) && name != "-" {
            let mut path = OsString::from("./");
            path.push(&name);
            *name = path;
        }
    }
    drop(args.splice(first..first, names.into_iter().skip(1)));
    args
}

impl Command {
    const fn is_gate(&self) -> bool {
        match self {
            Self::Check(_) | Self::Lint { .. } | Self::Spell(_) | Self::Fmt { .. } => true,
            Self::Deadcode(args) => !args.no_exit_code,
            Self::I18n { command } => matches!(command, i18n::I18nCommand::Check(_)),
            Self::Schema { command } => {
                matches!(command, Some(crate::schema::SchemaCommand::Validate(_)))
            }
            Self::Audit { command } => matches!(command, crate::audit::AuditCommand::Web(_)),
            _ => false,
        }
    }
}

pub(crate) struct Finished {
    pub(crate) code: ExitCode,
    pub(crate) gate: bool,
}

fn pass_on(args: impl IntoIterator<Item = OsString>) -> Option<Command> {
    let mut args = args.into_iter().skip(1);
    let command = args.next()?;
    let args: Vec<OsString> = args.collect();
    let is_read_here = |arg: &OsString| {
        arg.to_str()
            .is_none_or(|arg| arg == "--" || arg.starts_with("-V") || arg.starts_with("--version"))
    };
    if args.iter().any(is_read_here) {
        return None;
    }
    match command.to_str()? {
        "fmt" => Some(Command::Fmt { args }),
        "lint" => Some(Command::Lint { args }),
        _ => None,
    }
}

pub(crate) fn run() -> Result<Finished> {
    if let Some(done) = alone::run() {
        return done.map(|code| Finished { code, gate: false });
    }
    let cli = pass_on(std::env::args_os()).map_or_else(
        || Cli::parse_from(names_first(std::env::args_os().collect())),
        |command| Cli {
            command: Some(command),
            check: CheckArgs::default(),
        },
    );
    if matches!(cli.command, Some(Command::Fmt { .. })) {
        crate::project_code::refuse();
    }
    let gate = cli.command.as_ref().is_none_or(Command::is_gate);
    dispatch(cli).map(|code| Finished { code, gate })
}

pub(crate) fn run_with(args: impl IntoIterator<Item = OsString>) -> Result<ExitCode> {
    match Cli::try_parse_from(args)? {
        Cli {
            command: Some(Command::Lint { args }),
            ..
        } => lint_files(crate::watch::expand(args)?),
        cli => dispatch(cli),
    }
}

pub(crate) fn warm() {
    <Cli as clap::CommandFactory>::command().build();
}

fn dispatch(cli: Cli) -> Result<ExitCode> {
    match cli.command {
        None => diagnose(&cli.check, "checking files", Gone::Check, daemon::check),
        Some(Command::Check(args)) => diagnose(&args, "checking files", Gone::Check, daemon::check),
        Some(Command::Lint { args }) => {
            let args = crate::watch::expand(args)?;
            let relayed = crate::slash::relay("lint", &args)?;
            relayed.map_or_else(|| crate::preview::or_write(|| lint_files(args)), Ok)
        }
        Some(Command::Spell(args)) => {
            crate::preview::or_write(|| diagnose(&args, "spell checking", Gone::Spell, spell::run))
        }
        Some(Command::Fmt { args }) => format_files(crate::watch::expand(args)?),
        Some(Command::Rules { json }) => list_rules(json),
        Some(Command::Explain { rule }) => explain(&rule),
        Some(Command::Licenses) => print_licenses(),
        Some(Command::Mcp) => agents::mcp_server::serve(),
        Some(Command::Lsp(args)) => crate::lsp::run(args),
        Some(Command::Hook { agent, event }) => hook::run(agent, event),
        Some(Command::Init {
            agents,
            undo,
            ci,
            pipeline,
            reusable,
            force,
            local_ci,
        }) => {
            let cwd = std::env::current_dir()?;
            let root = git_toplevel(&cwd).unwrap_or(cwd);
            let hooks_code = if local_ci {
                crate::ci::set_up(&root)?
            } else {
                ExitCode::SUCCESS
            };
            if local_ci && agents.is_none() {
                return Ok(hooks_code);
            }
            if agents.is_none() && ci.is_none() {
                let config = config::load(&root, None)?.config;
                return tools::init(&root, &config::Home::of(&root, config)?);
            }
            let agents_code = if let Some(targets) = &agents {
                agents::setup::run(&root, targets, undo)?
            } else {
                ExitCode::SUCCESS
            };
            if hooks_code != ExitCode::SUCCESS {
                return Ok(hooks_code);
            }
            ci.map_or_else(
                || Ok(agents_code),
                |provider| pipeline::init::run(&root, provider, &pipeline, reusable, force),
            )
        }
        Some(Command::Schema {
            command: Some(command),
        }) => {
            crash::may_restart(true);
            crate::schema::command(command)
        }
        Some(Command::Env { command }) => crate::env::command(command),
        Some(Command::Schema { command: None }) => {
            let mut out = rasp_write::stdout().lock();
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
        Some(Command::Ci(Later(args))) => crate::ci::run(args),
        Some(Command::Plan(args)) => pipeline::plan(&args),
        Some(Command::Deploy(Later(args))) => crate::deploy::run(&args),
        Some(Command::Tasks) => pipeline::list(),
        Some(Command::Deadcode(args)) => fmt::on_large_stacks(|| crate::deadcode::run(&args))?,
        Some(Command::Doctor(args)) => fmt::on_large_stacks(|| crate::doctor::run(&args))?,
        Some(Command::Watch(args)) => crate::watch::run(&args),
        Some(Command::Cache {
            command: CacheCommand::Clean { all },
        }) => cache_clean(all),
        Some(Command::Cache {
            command: CacheCommand::Stats { all, json },
        }) => cache_stats(all, json),
        Some(Command::Daemon { command }) => daemon::command(&command),
        Some(Command::I18n { command }) => fmt::on_large_stacks(|| i18n::command(command))?,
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
    _ = daemon::stop(&root);
    let left = crate::cache::finish_removals(&root, &pipeline::cache_dir(&root));
    let cleaned =
        pipeline::clean(&root).and_then(|tasks| Ok((tasks, crate::cache::clean(&root, all)?)));
    let ((tasks, tasks_removed), cleaned) = match (cleaned, &left) {
        (Err(error), Err(left)) => bail!("{error:#}\n{left:#}"),
        (cleaned, _) => cleaned?,
    };
    let nothing = match left {
        Ok(true) => "removed what a stopped clean left in",
        Ok(false) => "no cache at",
        Err(_) => "could not empty",
    };
    let mut out = rasp_write::stdout().lock();
    if crate::cache::configured_dir(&root).is_some() {
        if !tasks_removed && cleaned.removed.is_none() {
            writeln!(out, "{nothing} {}", tasks.display())?;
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
            writeln!(out, "{nothing} {}", tasks.display())?;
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
    _ = left?;
    crate::footer::say("Cleaned the cache");
    Ok(ExitCode::SUCCESS)
}

fn cache_stats(all: bool, json: bool) -> Result<ExitCode> {
    let root = project_root()?;
    let limit = crate::cache::max_bytes()?;
    let stats = crate::cache::stats(&root, all);
    let mut out = rasp_write::stdout().lock();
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
            }
        }
    }
}

pub(crate) fn is_formattable(path: &Path) -> bool {
    Gone::Format.covers(path)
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
            !crate::selection::is_file_of(&top, file)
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
        crash::say_once(&format!(
            "warning: {}: files that git lists are not here, so GIT_DIR belongs to another folder and staged files may be unchecked",
            crate::skipped::shown(&top)
        ));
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
            "as a file, but a link or a folder is in its place"
        } else {
            "but not on disk"
        };
        crate::skipped::report(&file, &format!("{}{reason}", crate::skipped::STAGED));
        let certain = missed.is_none()
            && matches!(command, Gone::Check)
            && !entry.absent_on_purpose
            && !engine::may_be_ignored(&top, &file, vendored)
            && !hooks::git::ignored_or_filtered(&top, &file)?
            && hooks::git::staged(&top, &file).is_ok_and(|bytes| engine::decode(bytes).is_some());
        if certain {
            missed = Some(format!(
                "{} is staged {reason}",
                crate::skipped::shown(&file)
            ));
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
    let mut selected = select(root, staged, changed, affected)?;
    if let Some(selected) = &mut selected {
        crate::skipped::limit_to(selected);
        crate::selection::leave_pointers_out(root, selected);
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
                .path(&cwd.join(crate::canonical::spelled(p)))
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
    crash::may_restart(true);
    refuse_special(&args.paths)?;
    let listed = args
        .files_from
        .as_deref()
        .map(crate::watch::read)
        .transpose()?;
    let scope = scope(
        gone,
        args.config.as_deref(),
        listed.as_ref().unwrap_or(&args.paths),
        args.staged,
        args.changed.as_deref(),
        args.affected.as_deref(),
    )?;
    let format = args.format.unwrap_or_else(|| {
        if crate::variables::is_on("GITHUB_ACTIONS") {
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
        walked: None,
    };
    let mut outcome = run(&request, &|done| spinner.files(done))?;
    spinner.finish();
    let mut err = rasp_write::stderr().lock();
    for note in &outcome.notes {
        writeln!(err, "warning: {}", visible_lines(note))?;
    }
    for failure in &outcome.failed {
        writeln!(err, "rasp: {}", visible_but_colored(&failure.message))?;
    }
    drop(err);
    outcome.failed.extend(crash::failures());
    nothing::checked(&request, args.config.as_deref(), &outcome);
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
    let configured = match gone {
        Gone::Spell => home.config.spell.strict,
        _ => home.config.check.strict,
    };
    let strict = strict::requested(args.strict, configured);
    let gate = Gate::of(strict, false);
    let has_findings = outcome.count(Severity::Error) > 0
        || (args.deny_warnings && outcome.count(Severity::Warn) > 0);
    let has_failed = has_findings || !outcome.failed.is_empty();
    let unchecked = strict::conclude_after(&outcome.skipped, gate, args.quiet, has_failed)?;
    if !args.quiet {
        strict::name_left_out(outcome.skipped.iter(), &scope.root, &request.paths)?;
    }
    if unchecked || !outcome.failed.is_empty() {
        return Ok(ExitCode::from(2));
    }
    Ok(if has_findings {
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
    home: Arc<config::Home>,
    paths: Vec<PathBuf>,
    only: Option<HashSet<PathBuf>>,
    invocation: Option<python::Invocation>,
    ruff_args: Vec<OsString>,
    overrides: Vec<String>,
    unreadable: Vec<Unreadable>,
    walked: Option<Arc<engine::Walked>>,
    memory: Option<(Arc<Memory>, Trail)>,
}

impl Prepared {
    fn reads_stdin(&self) -> bool {
        self.invocation
            .as_ref()
            .is_some_and(|invocation| invocation.stdin)
    }

    fn ask(&mut self, folders: Option<&[PathBuf]>) {
        if let Some((_, trail)) = &mut self.memory {
            trail.ask(folders.unwrap_or_default());
        }
    }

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
    walked: Option<Arc<engine::Walked>>,
}

struct Opened {
    extras: Extras,
    cwd: PathBuf,
    root: PathBuf,
    tree: Arc<config::Tree>,
    home: Arc<config::Home>,
}

impl Setup {
    const fn start(&self) -> &PathBuf {
        if self.extras.scoped() {
            &self.root
        } else {
            &self.cwd
        }
    }

    fn survey(&self, targets: &[PathBuf]) -> Arc<Survey> {
        self.surveys.of(targets, self.home.config.files.vendored)
    }

    fn languages(&self, targets: &[PathBuf]) -> Languages {
        let known = if targets.iter().all(|target| look::exists(target)) {
            self.survey(targets).languages()
        } else {
            None
        };
        let mut found = known.unwrap_or_else(|| languages(targets));
        found.python |= targets.iter().any(|target| engine::is_stream(target));
        found
    }

    fn flag(&self, name: &str) -> bool {
        let options = self.extras.rest.split(|arg| arg == "--").next();
        options.is_some_and(|options| options.iter().any(|arg| arg == name))
    }

    fn tell_what_to_name(&self) {
        if self.exits_zero() {
            crate::keep::forgive();
        }
    }

    fn exits_zero(&self) -> bool {
        self.flag("--exit-zero") || self.flag("-e")
    }

    fn denied(&self, code: u8, found: &[Diagnostic]) -> Result<u8> {
        if code != 0 || self.exits_zero() {
            return Ok(code);
        }
        for diagnostic in found.iter().filter(|one| one.severity == Severity::Warn) {
            let path = self.root.join(&diagnostic.path);
            let home = self.tree.home(path.parent().unwrap_or(&self.root))?;
            if home.config.lint.deny_warnings {
                return Ok(1);
            }
        }
        Ok(0)
    }

    fn add_reported(&self, skipped: &mut Vec<Skipped>) {
        skipped.extend(crate::skipped::reported(&self.root));
        skipped.sort();
        skipped.dedup_by(|left, right| left.path == right.path);
    }

    fn refuses(&self, skipped: &[Skipped], has_failed: bool) -> Result<bool> {
        let strict = strict::requested(self.extras.strict, self.home.config.lint.strict);
        let gate = Gate::of(strict, false);
        let quiet = self.extras.rest.iter().any(|arg| is_quiet(arg));
        if !quiet {
            let is_untold =
                |file: &&Skipped| !file.was_named && !file.reason.starts_with("left out by ");
            let untold = skipped.iter().filter(is_untold);
            strict::name_left_out(untold, &self.root, &named(&self.extras.rest, &self.cwd))?;
        }
        strict::conclude_after(skipped, gate, quiet, has_failed)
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

fn open(raw: Vec<OsString>) -> Result<Opened> {
    let extras = extras(raw);
    let cwd = crate::canonical::working_folder()?;
    let loaded = config::load(&cwd, None)?;
    let root = loaded.root.canonicalize().unwrap_or(loaded.root);
    let tree = Arc::new(config::Tree::new(&root, None)?);
    let home = tree.home(&root)?;
    let javascript = home.config.lint.javascript.as_ref();
    if javascript.is_some_and(crate::lint_javascript::JavascriptLint::reads_html) {
        oxlint::read_html();
    }
    Ok(Opened {
        extras,
        cwd,
        root,
        tree,
        home,
    })
}

impl Opened {
    fn known(self) -> Setup {
        Setup {
            extras: self.extras,
            cwd: self.cwd,
            root: self.root,
            tree: self.tree,
            home: self.home,
            overrides: Vec::new(),
            unreadable: Vec::new(),
            surveys: Surveys::default(),
            memory: None,
            stdin: false,
            walked: None,
        }
    }
}

fn set_up(opened: Opened, gone: Gone, memory: Option<Memory>) -> Result<Setup> {
    let Opened {
        extras,
        cwd,
        root,
        tree,
        home,
    } = opened;
    python::warm_up(&root);
    let mut canonical = crate::canonical::Canonical::default();
    let scope = real_targets(&extras.rest, &cwd, &mut canonical);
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
    let own = homes::subject(&extras.rest, &cwd)
        .filter(|path| !matches!(gone, Gone::Format) || !is_markdown(path))
        .and_then(|path| homes::folder_of(&path))
        .map_or_else(|| Ok(Arc::clone(&home)), |folder| tree.home(&folder))?;
    let (overrides, mut unreadable, walked) =
        python::overrides(&tree, &own, &scope, &extras.rest, &surveys)?;
    let walked = walked.filter(|_| own.base == root);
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
        walked: walked.map(Arc::new),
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

fn prepare_parsed(
    mode: python::Mode,
    setup: Setup,
    mut first: python::Invocation,
) -> Result<Prepared> {
    let Setup {
        extras,
        cwd,
        root,
        tree,
        home,
        overrides,
        unreadable,
        walked,
        surveys,
        memory,
        ..
    } = setup;
    first.use_listing(surveys.listing());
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
        home,
        paths,
        only,
        invocation,
        ruff_args,
        overrides,
        unreadable,
        walked,
        memory,
    })
}

fn combine(codes: &[u8]) -> ExitCode {
    ExitCode::from(codes.iter().copied().max().unwrap_or(0))
}

type Target = (Option<PathBuf>, Format);

fn target_of(raw: Vec<OsString>) -> Result<(Option<Target>, Vec<OsString>)> {
    let Some((path, rest)) = output_file(&raw)? else {
        return Ok((None, raw));
    };
    let format = if format_value(&rest).is_some() {
        lint_format(&rest)
    } else {
        Format::Pretty
    };
    Ok((Some((Some(path), format)), without_format(&rest)))
}

const DENY_WARNINGS: &str = "--deny-warnings";
const DIFF: &str = "--diff";
const FIXES_OF_OXLINT: [&str; 3] = ["--fix", "--fix-dangerously", "--fix-suggestions"];

fn explain_ruff(raw: &[OsString], at: usize) -> Result<ExitCode> {
    let Some(rule) = raw.get(at + 1).and_then(|r| r.to_str()) else {
        bail!("--explain needs a rule code, like `rasp lint --explain F401`");
    };
    let rest: Vec<OsString> = raw
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != at && *i != at + 1)
        .map(|(_, a)| a.clone())
        .collect();
    let rule = rule.strip_prefix("ruff/").unwrap_or(rule);
    if python::ruff_code(rule).is_none() {
        if rules::meta(rule).is_some() {
            bail!("`{rule}` is a rule of `rasp check`; run `rasp explain {rule}` to read about it");
        }
        if let Some(place) = explained_elsewhere(rule) {
            bail!("{place}");
        }
    }
    python::explain(rule, &rest)
}

pub(crate) fn looks_to_add(given: &[impl AsRef<OsStr>]) -> Vec<&'static str> {
    let has = |flag: &str| {
        let options = given.iter().map(AsRef::as_ref);
        options
            .take_while(|arg| *arg != "--")
            .any(|arg| arg == flag)
    };
    if has("--fix") || has("--fix-only") {
        return Vec::new();
    }
    ONLY_LOOKS.into_iter().filter(|flag| !has(flag)).collect()
}

fn only_looking_at_staged(mut raw: Vec<OsString>) -> Vec<OsString> {
    if raw.iter().any(|arg| arg == "--staged") {
        let looks = looks_to_add(&raw);
        drop(raw.splice(..0, looks.into_iter().map(OsString::from)));
    }
    raw
}

fn lint_files(raw: Vec<OsString>) -> Result<ExitCode> {
    crash::may_restart(true);
    let raw = fmt_output::apart(raw, fmt_output::LINT_LETTERS);
    if let Some(at) = raw.iter().position(|arg| arg == "--explain") {
        return explain_ruff(&raw, at);
    }
    refuse_unknown_format(&raw)?;
    let raw = config::take_named(raw, &crate::canonical::working_folder()?);
    let (to_file, raw) = target_of(raw)?;
    let raw = only_looking_at_staged(raw);
    oxlint::register_barrier_before_threads();
    if shows_a_diff(&raw) {
        details::want();
    }
    refuse_names_like_options(&raw)?;
    let raw = with_real_names(raw);
    rasp_write::has_space_to_work("rasp lint", 42)?;
    let cwd = crate::canonical::working_folder()?;
    let _looked = look::at(&named(&raw, &cwd), &cwd);
    let raw = with_real_folders(&raw, &cwd);
    let mut setup = match again::lint(&raw, to_file.is_none())? {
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
    setup
        .unreadable
        .retain(|config| python::is_linted(config, &ruff_rest, &setup.overrides));
    oxlint::leave_out(setup.home.config.files.vendored);
    let script = oxlint::invocation(&script_rest);
    if let Ok(script) = &script {
        script.start_threads()?;
    }
    let (ruff, script) = match (ruff, script) {
        (Err(error), Err(rejected)) => {
            let found = setup.languages(std::slice::from_ref(setup.start()));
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
    refuse_foreign_format(
        &setup.extras.rest,
        ruff.as_ref().is_some_and(|python| python.standalone),
        script.as_ref().is_some_and(oxlint::Invocation::standalone),
    )?;
    let given = match (&ruff, &script) {
        (Some(python), _) => python.files.as_slice(),
        (None, Some(scripts)) => scripts.paths(),
        (None, None) => &[],
    };
    let missing = |path: &PathBuf| !look::exists(&setup.cwd.join(path));
    let nothing_given = !setup.exits_zero() && !setup.extras.scoped() && given.iter().all(missing);
    let left_to_oxlint = nothing_given
        || setup.flag("--no-error-on-unmatched-pattern")
        || script.as_ref().is_some_and(oxlint::Invocation::standalone);
    refuse_missing(given, &setup.cwd, left_to_oxlint)?;
    refuse_lost_names(&setup)?;
    tell_unlintable(&setup)?;
    let mut script = script.map(|script| script.inside(&setup.root));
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
        && !setup.languages(std::slice::from_ref(setup.start())).scripts
    {
        script = None;
    }
    let found = setup.languages(&lint_targets(&setup));
    if !found.python && !found.scripts && !external_files(&setup)?.is_empty() {
        return finish_lint(setup, None, None, to_file);
    }
    if ruff_parsed && let Some(scripts) = &script {
        let targets: Vec<PathBuf> = if scripts.paths().is_empty() {
            vec![setup.start().clone()]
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

fn refuse_missing(given: &[PathBuf], cwd: &Path, left_to_oxlint: bool) -> Result<()> {
    for path in given {
        let full = cwd.join(path);
        let is_left = oxlint::is_lintable(path)
            && (left_to_oxlint || !look::is_real_file(&full) && full.is_symlink());
        if !is_left && !look::exists(&full) {
            bail!("no such path {}", path.display());
        }
    }
    Ok(())
}

pub(crate) fn refuse_special(paths: &[PathBuf]) -> Result<()> {
    for path in paths {
        if !look::is_real_file(path)
            && std::fs::metadata(path).is_ok_and(|meta| !meta.is_file() && !meta.is_dir())
            && !engine::is_stream(path)
        {
            bail!(
                "{} is not a regular file, so rasp cannot check it",
                crate::skipped::shown(path)
            );
        }
    }
    Ok(())
}

fn note_python_read(setup: &Setup, paths: &[PathBuf], only: Option<&HashSet<PathBuf>>) {
    crate::left_out::linted_by_ruff();
    let mut canonical = crate::canonical::Canonical::default();
    let here = [setup.cwd.clone()];
    for path in if paths.is_empty() { &here } else { paths } {
        let path = canonical
            .path(&setup.cwd.join(path))
            .unwrap_or_else(|_| path.clone());
        let expected = python::is_python(&path)
            && look::is_file(&path)
            && only.is_none_or(|only| only.contains(&path));
        if expected && !crate::left_out::was_read(&path) {
            crate::skipped::asked(&path, crate::skipped::passed_over_by_ruff(&path));
        }
        if look::is_dir(&path)
            && path != setup.root
            && crate::skipped::is_excluded(&path)
            && !crate::left_out::holds_read(&path)
            && tools::paths(std::slice::from_ref(&path), |_| {})
                .any(|file| python::is_python(&file))
        {
            crate::skipped::asked(&path, crate::skipped::EXCLUDED_PYTHON);
        }
    }
}

const NAMED_AT_ONCE: usize = 3;
const UNUSABLE_NAME: &str = "its name is not UTF-8";

fn tell_unlintable(setup: &Setup) -> Result<()> {
    let unlintable: BTreeSet<PathBuf> = named(&setup.extras.rest, &setup.cwd)
        .into_iter()
        .filter(|path| !python::is_python(path) && !oxlint::is_lintable(path))
        .filter(|path| path.is_file() && !engine::is_stream(path))
        .filter(|path| {
            tools::linter(path).is_none()
                && !python::is_named(path, python::Mode::Check)
                && matches!(python_script(path), Ok(false))
        })
        .collect();
    let (unlintable, unreadable): (BTreeSet<PathBuf>, BTreeSet<PathBuf>) =
        unlintable.into_iter().partition(|path| {
            path.to_str().is_some()
                || tools::linter(Path::new(path.to_string_lossy().as_ref())).is_none()
        });
    for path in &unreadable {
        let error = std::io::Error::other(UNUSABLE_NAME);
        crate::skipped::unread(path, &error);
    }
    for path in &unlintable {
        crate::skipped::asked(path, crate::skipped::NO_LINTER);
    }
    if setup.flag("--quiet") || setup.flag("-q") {
        return Ok(());
    }
    let names: Vec<String> = unlintable
        .iter()
        .take(NAMED_AT_ONCE)
        .map(|path| engine::relative(&setup.root, path))
        .collect();
    let names = names.join(", ");
    let names = crate::style::visible(&names);
    let mut err = rasp_write::stderr().lock();
    match unlintable.len() {
        0 => {}
        1 => writeln!(
            err,
            "warning: {names} {}, so it was not linted",
            crate::skipped::NO_LINTER
        )?,
        many => {
            let more = match many.saturating_sub(NAMED_AT_ONCE) {
                0 => String::new(),
                more => format!(" and {more} more"),
            };
            writeln!(
                err,
                "warning: {many} files have no linter in rasp, so they were not linted: {names}{more}"
            )?;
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
    to_file: Option<Target>,
) -> Result<ExitCode> {
    crash::may_restart(false);
    let is_foreign = format_value(&setup.extras.rest).and_then(lint_formats::only_of)
        == Some(lint_formats::Engine::Oxlint);
    refuse_foreign_format(&setup.extras.rest, python.standalone, false)?;
    let to_file = to_file.or_else(|| is_foreign.then(|| (None, lint_format(&setup.extras.rest))));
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
                "--fix, --fix-only and --diff print the fixed input, so they do not work with a report file or a format of oxlint"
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

fn refuse_lost_names(setup: &Setup) -> Result<()> {
    if let Some(path) = lint_targets(setup)
        .iter()
        .find(|path| path.is_file() && loses_its_name(path, &setup.root))
    {
        bail!(
            "{} was not linted, because {UNUSABLE_NAME}",
            engine::relative(&setup.root, path)
        );
    }
    Ok(())
}

fn loses_its_name(path: &Path, root: &Path) -> bool {
    path.strip_prefix(root).unwrap_or(path).to_str().is_none()
        && tools::takes_a_name(&PathBuf::from(&*path.to_string_lossy())).is_some()
}

fn lint_targets(setup: &Setup) -> Vec<PathBuf> {
    if setup.extras.scoped() && names_and_options(&setup.extras.rest).0.is_empty() {
        return vec![setup.start().clone()];
    }
    targets(&setup.extras.rest, &setup.cwd)
}

fn targets(rest: &[OsString], cwd: &Path) -> Vec<PathBuf> {
    let (present, missing): (Vec<_>, Vec<_>) = named(rest, cwd)
        .into_iter()
        .partition(|path| look::exists(path));
    if present.is_empty() { missing } else { present }
}

fn real_targets(
    rest: &[OsString],
    cwd: &Path,
    canonical: &mut crate::canonical::Canonical,
) -> Vec<PathBuf> {
    let (mut present, mut missing) = (Vec::new(), Vec::new());
    for path in named(rest, cwd) {
        match canonical.path(&path) {
            Ok(real) => present.push(real),
            Err(_) if path.exists() => present.push(path),
            Err(_) => missing.push(path),
        }
    }
    if present.is_empty() { missing } else { present }
}

fn named(rest: &[OsString], cwd: &Path) -> Vec<PathBuf> {
    let is_option = |arg: &OsString| {
        arg.to_str()
            .is_some_and(|arg| arg.starts_with('-') && arg != "--")
    };
    if rest.iter().all(is_option) {
        return vec![cwd.to_path_buf()];
    }
    let (names, _) = names_and_options(rest);
    if names.is_empty() {
        return vec![cwd.to_path_buf()];
    }
    names
        .into_iter()
        .map(|name| {
            let target = cwd.join(name);
            if !cfg!(windows) && engine::is_plain(Path::new(name)) {
                target
            } else {
                target.components().collect()
            }
        })
        .collect()
}

fn with_real_names(args: Vec<OsString>) -> Vec<OsString> {
    if cfg!(windows) {
        renamed(&args, |name| {
            Some(crate::canonical::spelled(name).into_owned())
        })
    } else {
        args
    }
}

fn with_real_folders(args: &[OsString], cwd: &Path) -> Vec<OsString> {
    renamed(args, |name| {
        let folder = engine::without_parents(&cwd.join(name));
        let real = look::is_dir(&folder).then(|| dunce::canonicalize(&folder).ok())??;
        (real != dunce::simplified(&folder)).then_some(real)
    })
}

fn renamed(args: &[OsString], new_name: impl Fn(&Path) -> Option<PathBuf>) -> Vec<OsString> {
    let mut names = names_and_options(args).0.into_iter().peekable();
    args.iter()
        .map(|arg| {
            names
                .next_if(|name| std::ptr::eq(*name, arg))
                .and_then(|name| new_name(Path::new(name)))
                .map_or_else(|| arg.clone(), Into::into)
        })
        .collect()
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
            let Some(text) = arg.to_str() else {
                names.push(arg);
                continue;
            };
            options.push(text);
            skip_value = !text.contains('=')
                && text != "--check"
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
    Ok(scan(setup, false)?.external)
}

#[derive(Default)]
pub(crate) struct Scan {
    pub(crate) external: Vec<PathBuf>,
    pub(crate) beside_python: usize,
    pub(crate) scripts: usize,
    pub(crate) nested: bool,
}

impl Scan {
    fn checked(
        &self,
        root: &Path,
        found: &engine::Outcome,
        python: usize,
        passed_over: usize,
    ) -> usize {
        let scripts_did_not_run = found
            .failed
            .iter()
            .any(|failure| failure.tool == "oxlint" && failure.problem == engine::Problem::Failed);
        let not_read = crate::skipped::of_linted(&found.skipped)
            + found.files_failed
            + crate::skipped::unread_files(root, &found.skipped)
            + if scripts_did_not_run {
                self.scripts
            } else if found.skipped.is_empty() {
                passed_over
            } else {
                0
            };
        (self.beside_python + python).saturating_sub(not_read)
    }
}

fn installed_above<'a>(folder: &'a Path, is_start: impl Fn(&'a Path) -> bool) -> Option<PathBuf> {
    if !folder.ancestors().any(engine::is_installed) {
        return None;
    }
    folder
        .ancestors()
        .take_while(|dir| !is_start(dir))
        .filter(|dir| engine::is_installed(dir))
        .last()
        .map(Path::to_path_buf)
}

fn remember_home(setup: &Setup, path: &Path) {
    if config::is_file_name(path)
        && let Some(dir) = path.parent()
    {
        drop(setup.tree.home(dir));
    }
}

fn name_to_lint(
    canonical: &mut crate::canonical::Canonical,
    path: PathBuf,
    real: PathBuf,
) -> PathBuf {
    let renamed = real != path && tools::is_built_in(&path) && !tools::is_built_in(&real);
    match (path.parent(), path.file_name()) {
        (Some(folder), Some(name)) if renamed => canonical
            .path(folder)
            .map(|folder| folder.join(name))
            .ok()
            .filter(|link| tools::is_built_in(link))
            .unwrap_or(path),
        _ => real,
    }
}

fn is_below(
    starts: &HashSet<&Path>,
    ignored: &mut crate::skipped::Ignored<'_>,
    path: &Path,
) -> bool {
    path.is_file()
        && !starts.contains(path)
        && !tools::is_left_out(starts, path)
        && !ignored.leaves_out(path)
}

fn scan(setup: &Setup, scripts: bool) -> Result<Scan> {
    if setup.stdin {
        return Ok(Scan::default());
    }
    let only = selection(
        &setup.root,
        setup.extras.staged,
        setup.extras.changed.as_deref(),
        setup.extras.affected.as_deref(),
    )?;
    let mut targets = lint_targets(setup);
    targets.retain(|target| look::exists(target));
    let starts = LazyCell::new(|| targets.iter().map(PathBuf::as_path).collect::<HashSet<_>>());
    let resolve = only.is_some() || targets.len() > 1;
    let mut external = Vec::new();
    let mut checked = FxHashSet::default();
    let mut script_files = 0;
    let mut canonical = crate::canonical::Canonical::default();
    let survey = setup.survey(&targets);
    for file in survey.files_within_reach() {
        remember_home(setup, file.path());
    }
    let found = survey
        .files_within_reach()
        .map(|entry| (entry.path().to_path_buf(), entry.is_regular()));
    let mut installed = BTreeSet::new();
    let (mut last_parent, mut install) = (PathBuf::new(), None);
    let mut ignored = crate::skipped::Ignored::below(&starts);
    let mut no_linter = BTreeMap::new();
    let mut last_folder = crate::left_out::LastFolder::default();
    let mut folders = homes::Folders::below(&setup.root);
    let mut nested = python::may_list_ignored(&setup.cwd, &setup.home.config, &setup.extras.rest)
        || folders.may_differ_for_any(&targets, only.iter().flatten().map(PathBuf::as_path));
    let walks = targets.iter().any(|target| look::is_dir(target));
    let workflows = tools::workflows(&targets).filter(|path| path.is_file());
    for (path, regular) in found.chain(workflows.map(|path| (path, false))) {
        let is_link = !regular && path.is_symlink();
        nested = nested
            || config::is_file_name(&path) && path.parent().is_some_and(|dir| folders.nests(dir))
            || folders.hold_a_config_above(&path)
            || walks && is_link;
        let parent = path.parent().unwrap_or_else(|| Path::new(""));
        if parent.as_os_str() != last_parent.as_os_str() {
            parent.clone_into(&mut last_parent);
            install = installed_above(parent, |dir| starts.contains(dir));
        }
        if let Some(folder) = &install {
            _ = installed.insert(folder.clone());
            continue;
        }
        crate::script::note_closed(&path);
        let linted = tools::linter(&path).is_some();
        let lintable = linted || (scripts && oxlint::is_lintable(&path));
        if python::is_python(&path)
            && last_folder.is_below_a_left_out_name(&path)
            && only.as_ref().is_none_or(|only| {
                only.contains(&canonical.path(&path).unwrap_or_else(|_| path.clone()))
            })
        {
            crate::left_out::python_file(|path| starts.contains(path), &path);
        }
        if !lintable
            && only.is_none()
            && crate::left_out::no_linter::is_likely(&path)
            && is_below(&starts, &mut ignored, &path)
        {
            crate::left_out::no_linter::count(&mut no_linter, &path);
        }
        let has_unusable_name = !lintable && tools::has_unusable_name(&path);
        if !(lintable || has_unusable_name)
            || !(regular || path.is_file())
            || tools::is_left_out(&starts, &path)
            || ignored.leaves_out(&path)
            || (is_link && tools::ruby::excludes_link(&setup.root, &path))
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
            if !starts.contains(path.as_path()) {
                crate::skipped::report(&path, &UNUSABLE_NAME);
            }
            continue;
        }
        let path = if linted {
            name_to_lint(&mut canonical, path, real)
        } else {
            real
        };
        if linted {
            external.push(path.clone());
        }
        if is_link && python::is_python(&path) && survey.holds(&path) {
            continue;
        }
        if checked.insert(path.into_os_string()) && !linted {
            script_files += 1;
        }
    }
    ignored.tell();
    installed.extend(survey.left_out().iter().cloned());
    crate::left_out::of_lint(installed, &targets);
    crate::left_out::no_linter::set(no_linter);
    external.sort();
    external.dedup();
    Ok(Scan {
        external,
        beside_python: crash::without_crashes(&checked),
        scripts: script_files,
        nested,
    })
}

pub(crate) const ONLY_LOOKS: [&str; 2] = ["--no-fix", "--no-fix-only"];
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
        "unix" | "agent" | "checkstyle" => "concise",
        "default" | "stylish" => "full",
        other => other,
    }
}

fn oxlint_format(value: &str) -> &str {
    match value {
        "concise" | "pylint" => "unix",
        "full" | "grouped" => "default",
        "json-lines" | "rdjson" | "azure" => "json",
        other => other,
    }
}

fn shows_a_diff(rest: &[OsString]) -> bool {
    let mut options = rest.iter().take_while(|arg| *arg != "--");
    options.any(|arg| arg == DIFF)
}

fn engine_args(rest: &[OsString]) -> (Vec<OsString>, Vec<OsString>) {
    let writes_nothing = shows_a_diff(rest);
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
        let attached = text.strip_prefix("-c").filter(|value| !value.is_empty());
        let (name, inline) = attached.map_or_else(
            || {
                text.split_once('=')
                    .map_or((text, None), |(name, value)| (name, Some(value)))
            },
            |value| ("-c", Some(value.strip_prefix('=').unwrap_or(value))),
        );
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
        let of_config = || {
            config_owner(inline.map_or_else(|| value.map(Path::new), |path| Some(Path::new(path))))
        };
        let (owner, flag) = match name {
            "--config" => (of_config(), arg.clone()),
            "-c" if !matches!(of_config(), Owner::Oxlint) => {
                let file = inline.map_or_default(|file| format!("={file}"));
                (of_config(), OsString::from(format!("--config{file}")))
            }
            _ => (owner, arg.clone()),
        };
        for (engine, list) in [(Owner::Ruff, &mut ruff), (Owner::Oxlint, &mut oxlint)] {
            let is_left_out = writes_nothing
                && matches!(engine, Owner::Oxlint)
                && FIXES_OF_OXLINT.contains(&name);
            if !is_left_out
                && matches!(
                    (owner, engine),
                    (Owner::Both, _) | (Owner::Ruff, Owner::Ruff) | (Owner::Oxlint, Owner::Oxlint)
                )
            {
                list.push(flag.clone());
                list.extend(value.cloned());
            }
        }
    }
    let names_a_config = |arg: &OsString| {
        arg == "--config" || arg == "-c" || arg.as_encoded_bytes().starts_with(b"--config=")
    };
    if let Some(own) = crate::lint_javascript::named()
        && !config::reads_beside_named()
        && !oxlint.iter().any(names_a_config)
    {
        drop(oxlint.splice(0..0, ["--config".into(), own.into()]));
    }
    (ruff, oxlint)
}

fn config_owner(config: Option<&Path>) -> Owner {
    match config {
        Some(file) if file.is_file() && config::is_toml(file) => Owner::Ruff,
        Some(file) if file.is_file() => Owner::Oxlint,
        Some(setting) if setting.to_string_lossy().contains('=') => Owner::Ruff,
        _ => Owner::Both,
    }
}

fn json_for(rest: &[OsString], flag: &str) -> Vec<OsString> {
    let mut args = rest.to_vec();
    if std::env::var_os(LINT_JSON).is_some() {
        let end = args.iter().position(|arg| arg == "--");
        let end = end.unwrap_or(args.len());
        drop(args.splice(end..end, [flag, "json"].map(OsString::from)));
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
                    | "rdjson"
                    | "azure"
                    | "agent"
                    | "checkstyle"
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
    python_checked: usize,
    recall: Option<(Arc<Memory>, Trail, python::Reach)>,
    json: String,
    files_fixed: usize,
}

impl Reports {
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
            tools::add_to(&mut outcome.diagnostics, found);
            outcome.failed.extend(failed);
        }
        outcome
            .diagnostics
            .retain(|found| !is_unread(&setup.root, found));
        outcome.diagnostics.sort();
        outcome.add_fixed(self.files_fixed, rasp_write::take_fixed());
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
    let may_be = match found.rule.as_str() {
        "ruff/E902" => true,
        "oxlint/oxlint" => found.message.starts_with("Failed to open file"),
        _ => false,
    };
    if !may_be {
        return false;
    }
    let path = root.join(&found.path);
    let path = path.canonicalize().unwrap_or(path);
    let opened = rasp_write::once_let_go(&path, || std::fs::File::open(&path));
    let closed = opened.err().filter(|error| {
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
    let files_of_tools = crash::files_of_tools();
    let mut codes = Vec::new();
    if let Some(external) = &external {
        codes.push(crash::once("external notes", || external.settle(setup))?);
    }
    if let Some(script) = script {
        let mut script = as_json(setup, &script)?;
        if pick_scripts(setup, only.as_ref(), &mut script) {
            codes.push(setup.forgiven(script_report(setup, script, &mut json)?));
        }
    }
    let mut recall = None;
    let mut python_checked = 0;
    let (python_code, python) = match ruff {
        Python::Nothing => (0, None),
        Python::Known(known) => {
            again::say(&known.said)?;
            python_checked = known.checked;
            known.left_out.restore();
            (known.code, Some((known.found, Vec::new())))
        }
        Python::Fresh(first) => {
            let named_python = first.files.clone();
            let mut ruff_setup = setup.clone();
            ruff_setup.extras.rest = engine_args(&setup.extras.rest).0;
            let mut prepared = prepare_parsed(python::Mode::Check, ruff_setup, *first)?;
            if let Some(invocation) = prepared.invocation.take() {
                let linted = lint_python(invocation, scan, &prepared)?;
                if linted.ran {
                    note_python_read(setup, &named_python, only.as_ref());
                    python_checked = python::linted_files();
                }
                recall = prepared.memory.zip(linted.reach).zip(linted.asked).map(
                    |(((memory, mut trail), reach), asked)| {
                        trail.ask(&asked);
                        (memory, trail, reach)
                    },
                );
                (linted.code, linted.found)
            } else {
                (0, None)
            }
        }
    };
    codes.push(python_code);
    Ok(Reports {
        python_code,
        python_checked,
        recall,
        files_fixed: crash::updated_files().difference(&files_of_tools).count(),
        code: codes.into_iter().max().unwrap_or(0),
        external: external.map(|external| external.outcome),
        python,
        json: String::from_utf8(json)
            .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned()),
    })
}

#[derive(Default)]
struct LintedPython {
    ran: bool,
    code: u8,
    found: Option<engine::Found>,
    reach: Option<python::Reach>,
    asked: Option<Vec<PathBuf>>,
}

fn lint_python(
    invocation: python::Invocation,
    scan: &Scan,
    prepared: &Prepared,
) -> Result<LintedPython> {
    let files = if scan.nested {
        homes::ruff_files(&invocation)
    } else {
        Vec::new()
    };
    let (runs, asked) = homes::ruff_runs(python::Mode::Check, invocation, &files, prepared)?;
    let is_whole = runs.len() == 1;
    let mut all = LintedPython {
        asked,
        ..LintedPython::default()
    };
    for run in runs {
        let (code, found) = match python::lint(run, &prepared.root) {
            Ok(linted) => {
                all.ran = true;
                all.reach = linted.reach.filter(|_| is_whole);
                (linted.code, linted.found)
            }
            Err(error) => {
                let said = visible_but_colored(&format!("{error:#}"));
                crash::say_once(&format!("rasp: {said}"));
                let failed = vec![engine::ToolFailure::new("ruff", &error)];
                (2, Some((Vec::new(), failed)))
            }
        };
        all.code = all.code.max(code);
        if let Some((diagnostics, failed)) = found {
            let joined = all.found.get_or_insert_default();
            tools::add_to(&mut joined.0, diagnostics);
            joined.1.extend(failed);
        }
    }
    Ok(all)
}

fn scripts_without_diff(setup: &Setup, json: &[u8]) -> Option<tools::WithoutDiff> {
    if !setup.flag(DIFF) {
        return None;
    }
    let text = String::from_utf8_lossy(json);
    let (found, _) = pipeline::parse_lint(&text, &setup.root, &setup.cwd)?;
    let repaired: HashSet<details::Key> = details::take()
        .into_iter()
        .filter(details::Recorded::is_safely_repaired)
        .map(|recorded| recorded.key)
        .collect();
    let files: BTreeSet<String> = found
        .into_iter()
        .filter(|found| repaired.contains(&details::Key::of(found)))
        .map(|found| found.path.into())
        .collect();
    (!files.is_empty()).then_some(tools::WithoutDiff(files))
}

fn script_report(setup: &Setup, script: oxlint::Invocation, out: &mut Vec<u8>) -> Result<u8> {
    let mut is_partial = false;
    let error = match oxlint::run_into(script, out) {
        Ok(oxlint::Ran {
            code,
            incomplete: None,
        }) => match scripts_without_diff(setup, out) {
            Some(files) => files.into(),
            None => return Ok(code),
        },
        Ok(oxlint::Ran {
            incomplete: Some(incomplete),
            ..
        }) => {
            is_partial = true;
            anyhow::anyhow!(incomplete)
        }
        Err(error) => anyhow::anyhow!("{}", without_colors(&format!("{error:#}"))),
    };
    let said = visible_but_colored(&format!("{error:#}"));
    crash::say_once(&format!("rasp: {said}"));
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

fn note_unread_python(setup: &Setup, found: &[Diagnostic]) -> Vec<engine::ToolFailure> {
    let mut failed = Vec::new();
    let is_quiet = setup.extras.rest.iter().any(|arg| is_quiet(arg));
    let is_shown = |diagnostic: &Diagnostic| !is_quiet || diagnostic.rule != UNREADABLE_PYTHON;
    for (path, reason) in python::unread() {
        let path = path.canonicalize().unwrap_or(path);
        let rel = engine::relative(&setup.root, &path);
        let mut shown = found
            .iter()
            .filter(|diagnostic| diagnostic.path == rel && is_shown(diagnostic))
            .peekable();
        if shown.peek().is_none() {
            crate::skipped::unchecked(&path, &reason);
        } else if shown.any(|diagnostic| diagnostic.rule == UNREADABLE_PYTHON) {
            failed.push(unread_python(&path, &reason));
        }
    }
    failed
}

fn add_unread(failed: &mut Vec<engine::ToolFailure>, code: u8) -> Result<u8> {
    let unread = crate::skipped::failures("lint");
    for failure in &unread {
        let message = visible_but_colored(&failure.message);
        writeln!(rasp_write::stderr().lock(), "rasp: {message}")?;
    }
    let code = if unread.is_empty() && !python::has_unread() {
        code
    } else {
        2
    };
    failed.extend(unread);
    Ok(code)
}

fn unread_python(path: &Path, reason: &str) -> engine::ToolFailure {
    let message = format!("{} was not checked: {reason}", crate::skipped::shown(path));
    engine::ToolFailure {
        tool: "ruff".to_owned(),
        problem: engine::Problem::Unread,
        message: visible_but_colored(&message),
    }
}

fn merged_lint(
    setup: &Setup,
    ruff: Option<python::Invocation>,
    script: Option<oxlint::Invocation>,
) -> Result<ExitCode> {
    let started = std::time::Instant::now();
    let scan = scan(setup, script.is_some())?;
    let unreadable = unreadable_failures(setup, ruff.as_ref());
    let scripts = script.is_some();
    let mut reports = engine_reports(setup, &scan, ruff.into(), script)?;
    let remember = again::remember_lint(&mut reports, &scan, scripts);
    let show = || show_lint(setup, started, &scan, unreadable, reports);
    remembering(remember, show, Some)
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
    let python_checked = reports.python_checked;
    let passed_over = reports.scripts_passed_over(scan);
    let mut found = match reports.outcome(setup) {
        Ok(found) => found,
        Err(unread) => {
            unread.write_unread(&mut out, setup)?;
            out.flush()?;
            return Ok(ExitCode::from(code));
        }
    };
    found.failed.extend(unreadable);
    let unread = note_unread_python(setup, &found.diagnostics);
    setup.add_reported(&mut found.skipped);
    let python_checked = python_checked.saturating_sub(unread.len());
    let files_checked = scan.checked(&setup.root, &found, python_checked, passed_over);
    found.failed.extend(unread);
    let code = add_unread(&mut found.failed, code)?;
    found.failed.extend(crash::failures());
    let outcome = engine::Outcome {
        diagnostics: found.diagnostics,
        files_checked,
        duration: started.elapsed(),
        failed: found.failed,
        skipped: found.skipped,
        files_fixed: found.files_fixed,
        fixes_applied: found.fixes_applied,
        ..engine::Outcome::default()
    };
    let code = setup.denied(code, &outcome.diagnostics)?;
    nothing::linted(setup, &outcome)?;
    let format = lint_format(&setup.extras.rest);
    let quiet = setup
        .extras
        .rest
        .iter()
        .any(|arg| arg == "-q" || arg == "--quiet");
    let root = setup.root.to_string_lossy();
    let is_text = matches!(format, Format::Pretty | Format::Compact);
    if is_text && setup.extras.rest.iter().any(|arg| is_silent(arg)) {
        return Ok(ExitCode::from(code));
    }
    match format {
        _ if quiet => output::render_quiet(&mut out, format, &outcome, &root)?,
        Format::Pretty => {
            output::findings(&mut out, &outcome, Style::stdout())?;
            output::counts(&mut out, &outcome, Style::stdout())?;
            output::skipped(&mut out, &outcome, &root, Style::stdout())?;
            crate::footer::say(format!("Linted {}", plural(outcome.files_checked, "file")));
        }
        _ => output::render(&mut out, format, &outcome, &root)?,
    }
    out.flush()?;
    let has_failed = code != 0 || !outcome.failed.is_empty();
    let code = if setup.refuses(&outcome.skipped, has_failed)? {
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
    path: Option<&Path>,
    format: Format,
    setup: &Setup,
    ruff: Option<python::Invocation>,
    script: Option<oxlint::Invocation>,
) -> Result<ExitCode> {
    let started = std::time::Instant::now();
    rasp_write::start_workers(None)?;
    let found = setup.languages(&lint_targets(setup));
    let scan = scan(setup, found.scripts)?;
    let unreadable = unreadable_failures(setup, ruff.as_ref());
    let reports = engine_reports(setup, &scan, ruff.into(), script)?;
    let code = reports.code;
    let python_checked = reports.python_checked;
    let passed_over = reports.scripts_passed_over(&scan);
    let mut found = match reports.outcome(setup) {
        Ok(found) => found,
        Err(unread) => {
            unread.write_unread(&mut rasp_write::stdout().lock(), setup)?;
            return Ok(ExitCode::from(code));
        }
    };
    found.failed.extend(unreadable);
    let unread = note_unread_python(setup, &found.diagnostics);
    setup.add_reported(&mut found.skipped);
    let python_checked = python_checked.saturating_sub(unread.len());
    let files_checked = scan.checked(&setup.root, &found, python_checked, passed_over);
    found.failed.extend(unread);
    let code = add_unread(&mut found.failed, code)?;
    found.failed.extend(crash::failures());
    let outcome = engine::Outcome {
        diagnostics: found.diagnostics,
        files_checked,
        duration: started.elapsed(),
        failed: found.failed,
        skipped: found.skipped,
        files_fixed: found.files_fixed,
        fixes_applied: found.fixes_applied,
        ..engine::Outcome::default()
    };
    let code = setup.denied(code, &outcome.diagnostics)?;
    nothing::linted(setup, &outcome)?;
    let root = setup.root.to_string_lossy();
    let render = |out: &mut dyn Write| {
        if matches!(format, Format::Pretty) {
            output::pretty(out, &outcome, &root, Style { color: false })
        } else {
            output::render(out, format, &outcome, &root)
        }
    };
    if let Some(path) = path {
        let mut report = Vec::new();
        render(&mut report)?;
        crate::write::replace(&setup.cwd.join(path), report)
            .with_context(|| format!("cannot write {}", path.display()))?;
    } else {
        let mut out = std::io::BufWriter::new(rasp_write::stdout().lock());
        render(&mut out)?;
        out.flush()?;
    }
    if path.is_some() && std::env::var_os(ruff_capture::CHILD).is_none() {
        output::summary(
            &mut rasp_write::stdout().lock(),
            &outcome,
            &root,
            Style::stdout(),
        )?;
    }
    let has_failed = code != 0 || !outcome.failed.is_empty();
    let code = if setup.refuses(&outcome.skipped, has_failed)? {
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
        None if crate::variables::is_on("GITHUB_ACTIONS") => Format::Github,
        named => named
            .and_then(lint_formats::as_rasp)
            .unwrap_or(Format::Pretty),
    }
}

fn refuse_unknown_format(raw: &[OsString]) -> Result<()> {
    let end = raw.iter().position(|arg| arg == "--");
    let options = raw.get(..end.unwrap_or(raw.len())).unwrap_or_default();
    match format_value(options).and_then(lint_formats::why_unknown) {
        Some(why) => bail!(why),
        None => Ok(()),
    }
}

fn refuse_foreign_format(rest: &[OsString], ruff: bool, script: bool) -> Result<()> {
    let printer = match (ruff, script) {
        (true, _) => lint_formats::Engine::Ruff,
        (false, true) => lint_formats::Engine::Oxlint,
        (false, false) => return Ok(()),
    };
    match format_value(rest).and_then(|name| lint_formats::why_unprinted(name, printer)) {
        Some(why) => bail!(why),
        None => Ok(()),
    }
}

fn lint_external(setup: &Setup, files: &[PathBuf]) -> Result<(u8, Option<String>)> {
    let format = lint_format(&setup.extras.rest);
    let Some(mut external) = run_external(setup, files)? else {
        let fails = setup.refuses(&crate::skipped::reported(&setup.root), false)?;
        return Ok((if fails { 2 } else { 0 }, None));
    };
    let unread = add_unread(&mut external.outcome.failed, 0)?;
    let ending = external.ending(setup, format);
    let outcome = &external.outcome;
    let root = setup.root.to_string_lossy();
    let mut out = std::io::BufWriter::new(rasp_write::stdout().lock());
    if setup.flag("--quiet") || setup.flag("-q") {
        output::render_quiet(&mut out, format, outcome, &root)?;
    } else {
        output::render(&mut out, format, outcome, &root)?;
    }
    out.flush()?;
    let (code, incomplete) = ending?;
    Ok((code.max(unread), incomplete))
}

const SHORT_FLAGS: &str = "ehnqsvw";

struct External {
    outcome: engine::Outcome,
    failures: Vec<tools::EngineFailure>,
    warnings: Vec<String>,
}

fn compared(setup: &Setup, files: &[PathBuf]) -> Result<Option<Compared>> {
    let real = |target: PathBuf| hooks::git::real(&target);
    let targets: Vec<PathBuf> = lint_targets(setup).into_iter().map(real).collect();
    if setup.stdin || !tools::proto_breaking::is_on(&setup.tree, &targets, files)? {
        return Ok(None);
    }
    let extras = &setup.extras;
    let base = extras.changed.as_deref().or(extras.affected.as_deref());
    let deleted = (extras.staged || base.is_some())
        .then(|| crate::selection::deleted(&real_toplevel(&setup.root)?, extras.staged, base))
        .transpose()?;
    Ok(Some(Compared { targets, deleted }))
}

fn writes_fixes(rest: &[OsString]) -> bool {
    let mut switches = rest
        .iter()
        .filter(|arg| *arg == "--fix" || *arg == "--no-fix");
    switches.next_back().is_some_and(|last| last == "--fix")
        && !rest.iter().any(|arg| arg == "--diff")
}

fn run_external(setup: &Setup, files: &[PathBuf]) -> Result<Option<External>> {
    let files: Vec<PathBuf> = files
        .iter()
        .filter(|file| {
            rasp_write::once_let_go(file, || std::fs::File::open(file))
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
    let compared = compared(setup, &files)?;
    if files.is_empty() && compared.is_none() {
        for warning in tools::ruby::take_notes() {
            crash::say_once(&format!("warning: {}", crate::style::visible(&warning)));
        }
        return Ok(None);
    }
    let options = tools::LintOptions {
        fix: writes_fixes(&setup.extras.rest) && !setup.flag(DIFF),
        diff: setup.flag(DIFF),
        online: setup.extras.online,
        compared: compared.as_ref(),
    };
    let (outcome, failures, warnings) = tools::lint(&setup.root, &setup.tree, &files, options)?;
    Ok(Some(External {
        outcome,
        failures,
        warnings,
    }))
}

impl External {
    fn ending(&self, setup: &Setup, format: Format) -> Result<(u8, Option<String>)> {
        let outcome = &self.outcome;
        let incomplete = (!outcome.failed.is_empty()
            && matches!(format, Format::Pretty | Format::Compact | Format::Github))
        .then(|| engine::describe(&outcome.failed));
        let code = self.settle(setup)?;
        let has_failed = code != 0 || !outcome.failed.is_empty();
        let is_refused = setup.refuses(&outcome.skipped, has_failed)?;
        Ok((if is_refused { 2 } else { code }, incomplete))
    }

    fn settle(&self, setup: &Setup) -> Result<u8> {
        if !setup.extras.rest.iter().any(|arg| is_quiet(arg)) {
            tools::say_sql_dialects();
        }
        let mut err = rasp_write::stderr().lock();
        for warning in &self.warnings {
            writeln!(err, "warning: {}", crate::style::visible(warning))?;
        }
        for (linter, failure) in &self.failures {
            let said = first_line(&format!("{failure:#}"));
            let said = crate::style::visible(&said);
            if is_only_a_warning(failure) {
                writeln!(err, "warning: {said}")?;
                continue;
            }
            let named = failure.is::<tools::FileFailure>()
                || failure.is::<tools::Unusable>()
                || failure.is::<tools::missing::MissingProgram>()
                || failure.is::<tools::FixFailure>()
                || failure.is::<tools::ScriptsUnchecked>()
                || failure.is::<engine::Unsaved>()
                || tools::is_refused_fix(failure)
                || said.starts_with(linter.tool());
            if named {
                writeln!(err, "rasp: {said}")?;
            } else {
                writeln!(err, "rasp: {}: {said}", linter.runner())?;
            }
        }
        if self
            .failures
            .iter()
            .any(|(linter, failure)| linter.is_sqruff() && failure.is::<tools::FileFailure>())
        {
            writeln!(
                err,
                "to leave a SQL file out on purpose, list it in .sqlfluffignore"
            )?;
        }
        if self
            .failures
            .iter()
            .any(|(_, failure)| !is_only_a_warning(failure))
        {
            return Ok(2);
        }
        let failing = self.outcome.count(Severity::Error) > 0
            || (setup.flag(DENY_WARNINGS) && self.outcome.count(Severity::Warn) > 0);
        let code = setup.forgiven(u8::from(failing));
        setup.denied(code, &self.outcome.diagnostics)
    }
}

fn is_only_a_warning(failure: &anyhow::Error) -> bool {
    failure
        .downcast_ref::<tools::Unusable>()
        .is_some_and(|unusable| !unusable.fatal)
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
        let is_left_out = if setup.home.config.files.vendored {
            engine::is_installed
        } else {
            engine::is_not_linted
        };
        let is_walked = |file: &Path, from: &Path| {
            let mut folders = file.ancestors().skip(1);
            file.starts_with(from)
                && !folders
                    .any(|folder| folder != from && folder.starts_with(from) && is_left_out(folder))
        };
        let picked: Vec<PathBuf> = selected
            .iter()
            .filter(|file| oxlint::is_lintable(file))
            .filter(|file| {
                if roots.is_empty() {
                    is_walked(file, &setup.root)
                } else {
                    roots.iter().any(|root| is_walked(file, root))
                }
            })
            .filter(|file| !crate::skipped::is_excluded(file))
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
    for message in configs.iter().map(|config| config.message(root, undone)) {
        if crash::first_time("unreadable config", Path::new(&message)) {
            writeln!(err, "error: {message}")?;
        }
    }
    Ok(())
}

struct UnreadSetups {
    root: PathBuf,
    targets: Vec<PathBuf>,
    scripts: bool,
    styles: bool,
}

impl UnreadSetups {
    fn of(setup: &Setup, script: Option<&oxlint::Invocation>, reads_files: bool) -> Self {
        let asked = |names: &[&str]| {
            let mut args = setup.extras.rest.iter().filter_map(|arg| arg.to_str());
            args.any(|arg| names.contains(&arg.split('=').next().unwrap_or(arg)))
        };
        let is_quiet =
            std::env::var_os(LINT_JSON).is_some() || asked(&["-q", "--quiet", "--silent"]);
        Self {
            root: setup.root.clone(),
            targets: lint_targets(setup),
            scripts: !is_quiet
                && script.is_some_and(|scripts| !scripts.standalone())
                && !asked(&["-c", "--config"])
                && crate::lint_javascript::named().is_none(),
            styles: !is_quiet && reads_files,
        }
    }

    fn find(&self) -> Vec<String> {
        let mut unread = Vec::new();
        if self.scripts {
            unread = tools::other_setups::script_setups_left_unread(&self.root, &self.targets);
            if !unread.is_empty() && !languages(&self.targets).scripts {
                unread.clear();
            }
        }
        if self.styles {
            unread.extend(tools::other_setups::stylelint_left_unread(
                &self.root,
                &self.targets,
            ));
        }
        unread
    }

    fn name_after(&self, lint: impl FnOnce() -> Result<ExitCode>) -> Result<ExitCode> {
        let is_one_file = matches!(self.targets.as_slice(), [target] if !target.is_dir());
        let (code, unread) = if is_one_file {
            let unread = self.find();
            (lint(), unread)
        } else {
            std::thread::scope(|scope| {
                let unread = std::thread::Builder::new().spawn_scoped(scope, || self.find());
                let code = lint();
                let unread =
                    unread.map_or_else(|_| self.find(), |unread| unread.join().unwrap_or_default());
                (code, unread)
            })
        };
        let code = code?;
        for unread in unread {
            writeln!(
                rasp_write::stderr().lock(),
                "warning: {}",
                visible_lines(&unread)
            )?;
        }
        Ok(code)
    }
}

fn finish_lint(
    setup: Setup,
    ruff: Option<python::Invocation>,
    script: Option<oxlint::Invocation>,
    to_file: Option<Target>,
) -> Result<ExitCode> {
    let mut unreadable = setup.unreadable.clone();
    unreadable.retain(|config| config.holds_python && ruff.is_some());
    let may_fix = |arg: &OsString| arg.as_encoded_bytes().starts_with(b"--fix");
    if setup.extras.rest.iter().any(may_fix) {
        look::forget();
    }
    let root = setup.root.clone();
    let reads_files = ruff
        .as_ref()
        .is_none_or(|python| !python.stdin && !python.standalone);
    let unread = UnreadSetups::of(&setup, script.as_ref(), reads_files);
    let code = unread.name_after(|| lint_with(setup, ruff, script, to_file))?;
    if unreadable.is_empty() {
        return Ok(code);
    }
    say_unreadable(&unreadable, &root, "linted")?;
    Ok(ExitCode::from(2))
}

fn show_only_skipped(setup: &Setup, skipped: Vec<Skipped>) -> Result<ExitCode> {
    let outcome = engine::Outcome {
        skipped,
        ..engine::Outcome::default()
    };
    nothing::linted(setup, &outcome)?;
    let render = if setup.flag("--quiet") || setup.flag("-q") {
        output::render_quiet
    } else {
        output::render
    };
    render(
        &mut rasp_write::stdout().lock(),
        lint_format(&setup.extras.rest),
        &outcome,
        &setup.root.to_string_lossy(),
    )?;
    let fails = setup.refuses(&outcome.skipped, false)?;
    Ok(ExitCode::from(if fails { 2 } else { 0 }))
}

fn shown_beside_python(setup: &Setup, quiet: bool) -> Result<Option<usize>> {
    let format = lint_format(&setup.extras.rest);
    if quiet
        || !std::io::stderr().is_terminal()
        || !matches!(format, Format::Pretty | Format::Compact)
    {
        return Ok(None);
    }
    let found = setup.languages(&lint_targets(setup));
    Ok(Some(scan(setup, found.scripts)?.beside_python))
}

fn a_folder_denies(setup: &Setup) -> bool {
    let homes = setup.tree.homes();
    homes.iter().any(|home| home.config.lint.deny_warnings)
}

fn as_json(setup: &Setup, script: &oxlint::Invocation) -> Result<oxlint::Invocation> {
    let denies = a_folder_denies(setup);
    let args = without_format(script.args()).into_iter();
    let args: Vec<OsString> = [OsString::from("--format"), OsString::from("json")]
        .into_iter()
        .chain(args.filter(|arg| !denies || !is_quiet(arg)))
        .collect();
    script.as_json(&args)
}

fn said_by_oxlint(setup: &Setup, script: oxlint::Invocation) -> Result<u8> {
    let may_deny = !setup.flag(DENY_WARNINGS) && !setup.exits_zero() && a_folder_denies(setup);
    let again = may_deny.then(|| as_json(setup, &script)).transpose()?;
    let code = setup.settle(oxlint::run(script)?);
    let again = again.filter(|_| code == 0);
    again.map_or(Ok(code), |again| script_code(setup, again, &mut Vec::new()))
}

fn said_as_json(setup: &Setup, script: oxlint::Invocation) -> Result<u8> {
    let mut json = Vec::new();
    let code = script_code(setup, script, &mut json);
    rasp_write::stdout().lock().write_all(&json)?;
    code
}

fn script_code(setup: &Setup, script: oxlint::Invocation, json: &mut Vec<u8>) -> Result<u8> {
    let code = setup.forgiven(script_report(setup, script, json)?);
    let text = String::from_utf8_lossy(json);
    let found = pipeline::parse_lint(&text, &setup.root, &setup.cwd)
        .map_or_else(Vec::new, |(found, _)| found);
    setup.denied(code, &found)
}

fn shown_by_oxlint(setup: &Setup, script: oxlint::Invocation) -> Result<u8> {
    let code = crash::once("oxlint", || said_by_oxlint(setup, script))?;
    if !(setup.flag(DIFF) && details::has_safe_repairs()) {
        return Ok(code);
    }
    let files = BTreeSet::from(["the JavaScript and TypeScript files".to_owned()]);
    let error = tools::WithoutDiff(files);
    writeln!(rasp_write::stderr().lock(), "rasp: oxlint: {error}")?;
    Ok(2)
}

fn lint_with(
    setup: Setup,
    ruff: Option<python::Invocation>,
    script: Option<oxlint::Invocation>,
    to_file: Option<Target>,
) -> Result<ExitCode> {
    if let Some((path, format)) =
        to_file.filter(|_| ruff.as_ref().is_none_or(|python| !python.standalone))
    {
        return lint_to_file(path.as_deref(), format, &setup, ruff, script);
    }
    if ruff.is_none()
        && script.is_none()
        && external_files(&setup)?.is_empty()
        && compared(&setup, &[])?.is_none()
    {
        let skipped = crate::skipped::reported(&setup.root);
        if !skipped.is_empty() {
            return show_only_skipped(&setup, skipped);
        }
    }
    rasp_write::start_workers(None)?;
    let merging = merges(&setup.extras.rest)
        && ruff
            .as_ref()
            .is_none_or(|python| !python.stdin && !python.standalone);
    let format = format_value(&setup.extras.rest);
    let owner = format.and_then(lint_formats::only_of);
    let is_foreign = match owner {
        Some(lint_formats::Engine::Ruff) => ruff.is_none(),
        Some(lint_formats::Engine::Oxlint) => script.is_none(),
        None => false,
    };
    let is_own = owner.is_some() && !is_foreign && format != Some("json-lines");
    if merging
        && (((format.is_none_or(schema_format) || is_foreign)
            && (script.is_some() || ruff.is_some())
            && lint_targets(&setup)
                .iter()
                .all(|target| look::exists(target)))
            || (!is_own
                && lint_targets(&setup) != [setup.cwd.clone()]
                && project_engines(&setup.cwd) > 1))
    {
        return merged_lint(&setup, ruff, script);
    }
    let found = scan(&setup, false)?;
    let has_external = !found.external.is_empty() || compared(&setup, &[])?.is_some();
    let engines = [has_external, script.is_some(), ruff.is_some()];
    if merging
        && (engines.into_iter().filter(|used| *used).count() > 1
            || (owner != Some(lint_formats::Engine::Ruff)
                && homes::splits(&setup, &found, ruff.as_ref())?))
    {
        return merged_lint(&setup, ruff, script);
    }
    let only = selection(
        &setup.root,
        setup.extras.staged,
        setup.extras.changed.as_deref(),
        setup.extras.affected.as_deref(),
    )?;
    let only_shows = ruff.as_ref().is_some_and(|python| python.only_shows);
    let script = script.filter(|_| !only_shows);
    let is_piped = ruff.as_ref().is_some_and(|python| python.stdin);
    let (external, incomplete) = if only_shows || is_piped {
        (0, None)
    } else {
        crash::once("external", || lint_external(&setup, &found.external))?
    };
    let quiet = setup.extras.rest.iter().any(|arg| is_quiet(arg));
    if setup.extras.rest.iter().any(|arg| is_silent(arg)) {
        crate::keep::hush();
    }
    let linted = shown_beside_python(&setup, quiet)?;
    let only_python = (!has_external && script.is_none() && std::env::var_os(LINT_JSON).is_some())
        .then(|| setup.clone());
    let mut codes = vec![external];
    let mut python = 0;
    if let Some(mut script) = script
        && pick_scripts(&setup, only.as_ref(), &mut script)
    {
        codes.push(if std::env::var_os(LINT_JSON).is_some() {
            script.accept_no_files();
            crash::once("oxlint", || said_as_json(&setup, script))?
        } else {
            shown_by_oxlint(&setup, script)?
        });
    }
    if let Some(first) = ruff {
        let mut setup = setup;
        setup.extras.rest = json_for(&engine_args(&setup.extras.rest).0, "--output-format");
        let mut prepared = prepare_parsed(python::Mode::Check, setup, first)?;
        if let Some(invocation) = prepared.invocation.take() {
            crash::may_restart(!invocation.stdin && !invocation.standalone);
            let files = if found.nested {
                homes::ruff_files(&invocation)
            } else {
                Vec::new()
            };
            let (runs, _) = homes::ruff_runs(python::Mode::Check, invocation, &files, &prepared)?;
            let (code, files) = report_ruff(runs, &prepared.ruff_args)?;
            codes.push(code);
            python = files;
        }
    }
    if let Some(setup) = only_python.filter(|_| python == 0 && codes.iter().all(|code| *code == 0))
    {
        nothing::linted(&setup, &engine::Outcome::default())?;
        output::tell_nothing()?;
    }
    if let Some(text) = incomplete.filter(|_| codes.len() > 1 && !quiet) {
        let mut out = rasp_write::stdout().lock();
        writeln!(out, "{} lint incomplete: {text}", Style::stdout().red("✗"))?;
    }
    if let Some(linted) = linted.filter(|_| codes.len() > 1) {
        crate::footer::say_beside_data(format!("Linted {}", plural(linted + python, "file")));
    }
    Ok(combine(&codes))
}

fn ruff_step(at: usize) -> String {
    format!("ruff check {at}")
}

fn report_ruff(runs: Vec<python::Invocation>, args: &[OsString]) -> Result<(u8, usize)> {
    let format = output_format(args).filter(|format| crate::ruff_reports::joins(format));
    let Some(format) = format.filter(|_| runs.len() > 1) else {
        let (codes, failed, files) = in_every_folder(runs, python::run)?;
        return Ok((codes.into_iter().fold(failed, u8::max), files));
    };
    let (reports, failed, files) = in_every_folder(runs, |run| {
        let report = crash::file()?.into_temp_path();
        let mut args: Vec<OsString> = vec!["--output-file".into(), report.as_os_str().to_owned()];
        args.extend(run.user_args.iter().cloned());
        let code = python::run(run.with_args(&args)?)?;
        Ok((code, std::fs::read_to_string(&report)?))
    })?;
    let (codes, reports): (Vec<u8>, Vec<String>) = reports.into_iter().unzip();
    if !reports.is_empty() {
        let texts: Vec<&str> = reports.iter().map(String::as_str).collect();
        let report = crate::ruff_reports::join(format, &texts).unwrap_or_else(|| reports.concat());
        rasp_write::stdout().lock().write_all(report.as_bytes())?;
    }
    Ok((codes.into_iter().fold(failed, u8::max), files))
}

fn in_every_folder<T: Serialize + DeserializeOwned>(
    runs: Vec<python::Invocation>,
    run: impl Fn(python::Invocation) -> Result<T>,
) -> Result<(Vec<T>, u8, usize)> {
    let mut done = Vec::new();
    let mut files = 0;
    let counted = |invocation| {
        let before = python::linted_files();
        let ran = run(invocation)?;
        Ok((ran, python::linted_files() - before))
    };
    let mut failed = BTreeSet::new();
    for (at, invocation) in runs.into_iter().enumerate() {
        match crash::once(&ruff_step(at), || counted(invocation)) {
            Ok((ran, linted)) => {
                done.push(ran);
                files += linted;
            }
            Err(error) if crate::closed_stdout(&error) => return Err(error),
            Err(error) => {
                let error = format!("rasp: {}", visible_but_colored(&format!("{error:#}")));
                if failed.insert(error.clone()) {
                    crash::say_once(&error);
                }
            }
        }
    }
    Ok((done, if failed.is_empty() { 0 } else { 2 }, files))
}

pub(crate) fn output_format(args: &[OsString]) -> Option<&str> {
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

fn languages(targets: &[PathBuf]) -> Languages {
    let mut python = false;
    let mut scripts = false;
    let (present, missing): (Vec<PathBuf>, Vec<PathBuf>) = targets
        .iter()
        .cloned()
        .partition(|target| look::exists(target));
    let starts = LazyCell::new(|| targets.iter().map(PathBuf::as_path).collect::<HashSet<_>>());
    let is_below = |path: &Path, leaves_out: fn(&Path) -> bool| {
        path.ancestors().skip(1).any(leaves_out)
            && path
                .ancestors()
                .take_while(|dir| !starts.contains(dir))
                .skip(1)
                .any(leaves_out)
    };
    for path in missing.into_iter().chain(tools::walk_sources(&present)) {
        python = python
            || (python::is_python(&path) && !is_below(&path, crate::left_out::is_hidden_from_ruff));
        scripts = scripts || (oxlint::is_lintable(&path) && !is_below(&path, engine::is_installed));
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

fn web_flags(raw: Vec<OsString>) -> Result<(WebFlags, Vec<OsString>)> {
    let mut flags = WebFlags::default();
    let mut rest = Vec::with_capacity(raw.len());
    let mut args = fmt_output::apart(raw, fmt_output::FMT_LETTERS).into_iter();
    while let Some(arg) = args.next() {
        let Some(text) = arg.to_str().map(str::to_owned) else {
            rest.push(arg);
            continue;
        };
        let (name, inline) = match text.split_once('=') {
            Some((name, value)) if name.starts_with("--") => {
                (name.to_owned(), Some(value.to_owned()))
            }
            _ => (text.clone(), None),
        };
        let mut path = |flag: &str| -> Result<PathBuf> {
            inline
                .clone()
                .map(OsString::from)
                .or_else(|| args.next())
                .map(PathBuf::from)
                .with_context(|| format!("{flag} needs a value"))
        };
        let mut value = |flag: &str| -> Result<String> {
            let value = path(flag)?.into_os_string().into_string();
            value.map_err(|value| anyhow::anyhow!("{flag} cannot take {}", value.display()))
        };
        match name.as_str() {
            "-l" | "--list-different" => flags.list_different = true,
            "--no-config" => flags.no_config = true,
            "--strict" => flags.strict = true,
            "-u" | "--ignore-unknown" => flags.ignore_unknown = true,
            "--stdin-filepath" | "--stdin-filename" => {
                flags.stdin_filepath = Some(path(&name)?);
            }
            "--range-start" => flags.range_start = Some(parse_offset(&name, &value(&name)?)?),
            "--range-end" => flags.range_end = Some(parse_offset(&name, &value(&name)?)?),
            "--ignore-path" => flags.ignore_path.push(path(&name)?),
            "--log-level" => flags.log_level = Some(parse_log_level(&value(&name)?)?),
            "--range" => {
                let range = value(&name)?;
                let span = parse_line_range(&range)?;
                flags.range = Some(span);
                rest.push(match span {
                    fmt::Span::Lines(start, end) if !range.contains(':') => {
                        format!("--range={start}:1-{}:1", end.saturating_add(1)).into()
                    }
                    _ => format!("--range={range}").into(),
                });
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
    if let Some(fmt::Span::Bytes(start, end)) = flags.span()? {
        rest.insert(0, python::byte_range(start, end));
    }
    if flags.level() < LogLevel::Error {
        crate::keep::hush();
    }
    Ok((flags, rest))
}

fn is_markdown(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "md")
}

fn are_plain_files(paths: &[PathBuf]) -> bool {
    let is_plain = |path: &PathBuf| look::is_file(path) && !is_markdown(path);
    !paths.is_empty() && paths.iter().all(is_plain)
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
        && (engine::is_stream(path) || !starts_with_a_program(path))
}

fn starts_with_a_program(path: &Path) -> bool {
    let mut start = [0; 2];
    rasp_write::once_let_go(path, || std::fs::File::open(path)?.read_exact(&mut start)).is_ok()
        && start == *b"#!"
}

fn is_other_language(path: &Path) -> bool {
    oxlint::is_lintable(path)
        || tools::linter(path).is_some()
        || path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| fmt::Kind::detect(name).is_some())
}

pub(crate) fn formats_as_python(path: &Path) -> bool {
    python::is_python(path)
        || cfg!(feature = "python")
            && (python::is_named(path, python::Mode::Format)
                || path.is_file() && python_script(path).unwrap_or(false))
}

pub(crate) fn python_script(path: &Path) -> std::io::Result<bool> {
    Ok(ScriptKind::read(path)? == Some(ScriptKind::Python))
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
            is_python_file(file, mode)
                || !(oxlint::is_lintable(file) && look::is_file(file))
                    && file
                        .metadata()
                        .map_or_else(|_| !oxlint::is_lintable(file), |found| found.is_dir())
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
    for path in paths
        .iter()
        .filter(|path| crash::first_time("too deep", path))
    {
        writeln!(
            err,
            "error: Failed to format {}: {}, too deep to format",
            path.strip_prefix(&cwd).unwrap_or(path).display(),
            crate::nesting::fmt_reason()
        )?;
    }
    Ok(())
}

struct Ruff {
    captured: Option<ruff_capture::Captured>,
    others: Option<output::Others>,
    unexplained: bool,
}

impl Ruff {
    const STOPPED: Self = Self {
        captured: None,
        others: Some(output::Others {
            changed: 0,
            failed: 1,
            files: 1,
            duration: std::time::Duration::ZERO,
        }),
        unexplained: false,
    };

    fn of(captured: Option<ruff_capture::Captured>, too_deep: usize) -> Self {
        Self {
            others: python_tally(captured.as_ref(), too_deep),
            unexplained: captured
                .as_ref()
                .is_some_and(|captured| captured.code >= 2 && captured.failed == 0),
            captured,
        }
    }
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
    let tally = match captured.tally {
        Some(tally) => tally,
        None if captured.code >= 2 => captured.counted(),
        None => return None,
    };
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

fn stay_here(prepared: &mut Prepared) -> Result<()> {
    if prepared.only.is_none() && prepared.paths.is_empty() {
        let here = crate::canonical::Canonical::default().path(&std::env::current_dir()?)?;
        if here != prepared.root {
            prepared.paths.push(here);
        }
    }
    Ok(())
}

fn start_ruff(
    python: python::Invocation,
    flags: &WebFlags,
    summarized: bool,
) -> Result<ruff_capture::Run> {
    let own_format = if summarized && flags.dry() {
        fmt_output::for_ruff(&python.user_args)
    } else {
        None
    };
    let python = match own_format {
        Some(own) => python.with_args(&own)?,
        None => python,
    };
    let terse = summarized && (flags.list_different || flags.level() < LogLevel::Log);
    ruff_capture::Run::start(python, summarized, terse)
}

fn python_files<'run>(
    run: &'run ruff_capture::Run,
    prepared: &Prepared,
    flags: &WebFlags,
) -> Result<python::PythonFiles<'run>> {
    let mut found = run.find()?;
    let sources = found.sources();
    crate::left_out::read_by_ruff(&sources, &prepared.ruff_args);
    if sources.is_empty() {
        return Ok(found);
    }
    let resolver = Choice::of(prepared, flags).resolver()?;
    let mut left_out = HashSet::new();
    for path in sources.into_iter().filter(|path| !is_markdown(path)) {
        if let Some(reason) = resolver.python_left_out(&path, || fmt::size_of(&path)) {
            _ = crate::skipped::leave_out(&path, &reason);
            _ = left_out.insert(path);
        }
    }
    if !left_out.is_empty() {
        found.leave_out(&left_out);
    }
    Ok(found)
}

fn piped_python(python: python::Invocation, prepared: &Prepared, flags: &WebFlags) -> Result<u8> {
    let name = python
        .stdin_name
        .clone()
        .unwrap_or_else(|| PathBuf::from("-"));
    let path = crate::canonical::named(&name)?;
    let resolver = Choice::of(prepared, flags).resolver()?;
    let mut piped = None;
    let size = || {
        if python.relays() {
            return 0;
        }
        piped
            .insert(read_piped())
            .as_ref()
            .map_or(0, |bytes| fmt::length_of(bytes))
    };
    let left_out = resolver.python_left_out(&path, size);
    let piped = piped.transpose()?;
    let Some(reason) = left_out else {
        if let Some(bytes) = piped {
            python::give_standard_input(bytes);
        }
        return python::run(python);
    };
    let bytes = piped.map_or_else(read_piped, Ok)?;
    if flags.dry() {
        say_piped_left_out(flags, &name, &reason)?;
    } else {
        rasp_write::stdout().lock().write_all(&bytes)?;
    }
    Ok(0)
}

fn read_piped() -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    std::io::stdin().read_to_end(&mut bytes).map(|_| bytes)
}

fn say_piped_left_out_by_a_table(
    flags: &WebFlags,
    resolver: &fmt::Resolver,
    (path, absolute, rel): (&Path, &Path, &str),
    bytes: &[u8],
) -> Result<()> {
    if !flags.dry() {
        return Ok(());
    }
    match fmt::left_out_by_a_table(resolver, absolute, rel, bytes) {
        Some(reason) if !resolver.ignored(absolute) => say_piped_left_out(flags, path, &reason),
        _ => Ok(()),
    }
}

fn say_piped_left_out(flags: &WebFlags, path: &Path, reason: &str) -> Result<()> {
    if flags.level() >= LogLevel::Log {
        writeln!(
            rasp_write::stderr().lock(),
            "{}",
            visible_lines(&format!("{} {reason}", path.display()))
        )?;
    }
    Ok(())
}

fn say_unformatted(prepared: &Prepared, flags: &WebFlags) -> Result<()> {
    if flags.level() >= LogLevel::Error {
        say_unreadable(&prepared.unreadable, &prepared.root, "formatted")?;
    }
    Ok(())
}

fn format_apart(
    runs: Vec<python::Invocation>,
    flags: &WebFlags,
    prepared: &Prepared,
    summarized: bool,
) -> Result<(Option<ruff_capture::Captured>, Vec<PathBuf>)> {
    let mut all = Vec::with_capacity(runs.len());
    let mut too_deep = Vec::new();
    let mut format = None;
    for (at, python) in runs.into_iter().enumerate() {
        let run = start_ruff(python, flags, summarized)?;
        let found = python_files(&run, prepared, flags)?;
        let (captured, deep) = crash::once(&format!("ruff format {at}"), || run.format(found))?;
        all.extend(captured);
        too_deep.extend(deep);
        format = format.or(run.output_format);
    }
    Ok((ruff_capture::merge(all, format.as_deref()), too_deep))
}

fn all_blocks(prepared: &Prepared) -> python::Blocks {
    let Prepared {
        paths,
        ruff_args,
        overrides,
        ..
    } = prepared;
    python::blocks(ruff_args, overrides)
        .unwrap_or_else(|error| python::blocks_of_each(&error, paths, ruff_args, overrides))
}

fn report_python(
    formatted: Result<(Option<ruff_capture::Captured>, Vec<PathBuf>)>,
    (prepared, flags): (&Prepared, &WebFlags),
    summarized: bool,
    codes: &mut Vec<u8>,
) -> Result<Option<Ruff>> {
    let (captured, too_deep) = match formatted {
        Ok(formatted) => formatted,
        Err(error) => {
            codes.push(2);
            if flags.level() >= LogLevel::Error {
                let said = visible_but_colored(&format!("{error:#}"));
                crash::say_once(&format!("error: {said}"));
            }
            return Ok(summarized.then_some(Ruff::STOPPED));
        }
    };
    note_python_left(prepared);
    say_too_deep(&too_deep, flags.level())?;
    if !too_deep.is_empty() {
        codes.push(2);
    }
    codes.extend(captured.as_ref().map(|captured| captured.code));
    if summarized {
        return Ok(Some(Ruff::of(captured, too_deep.len())));
    }
    if let Some(captured) = captured {
        crash::once("ruff format report", || captured.print(false))?;
    }
    Ok(None)
}

fn codes_of_unreadable(prepared: &Prepared, flags: &WebFlags, stdin: bool) -> Result<Vec<u8>> {
    if stdin || prepared.unreadable.is_empty() {
        return Ok(Vec::new());
    }
    say_unformatted(prepared, flags)?;
    Ok(vec![2])
}

fn forget_unreached(prepared: &mut Prepared) {
    let Prepared {
        ruff_args,
        overrides,
        unreadable,
        ..
    } = prepared;
    unreadable.retain(|config| python::is_reached(config, ruff_args, overrides));
}

fn needs_one_file(paths: &[PathBuf]) -> Result<()> {
    if matches!(paths, [only] if only.is_file()) {
        return Ok(());
    }
    bail!("a range needs exactly one file or --stdin-filepath");
}

fn format_files(raw: Vec<OsString>) -> Result<ExitCode> {
    rasp_write::has_space_to_work("rasp fmt", 64)?;
    crash::may_restart(true);
    let raw = config::take_named(raw, &crate::canonical::working_folder()?);
    let command = raw.clone();
    let (flags, mut rest) = web_flags(raw)?;
    let has_dash = rest.iter().any(|arg| arg == "-");
    ruff_flags(&flags, &mut rest);
    let rest = with_real_names(rest);
    let cwd = crate::canonical::working_folder()?;
    let named = named(&rest, &cwd);
    let _looked = look::at(&named, &cwd);
    refuse_special(&named)?;
    let setup = match again::format(&command, rest.clone(), &flags)? {
        ControlFlow::Break(code) => return Ok(code),
        ControlFlow::Continue(setup) => setup,
    };
    let mut prepared = prepare(python::Mode::Format, setup)?;
    let stdin = flags.stdin_filepath.is_some() || prepared.reads_stdin();
    if !stdin {
        stay_here(&mut prepared)?;
        forget_unreached(&mut prepared);
    }
    let only_plain_files = are_plain_files(&prepared.paths);
    let range = flags.span()?;
    crash::name_every_file(flags.level() < LogLevel::Error);
    if range.is_some() && !stdin {
        needs_one_file(&prepared.paths)?;
    }
    drop(fmt::ignore_files(&prepared.root, &flags.ignore_path)?);
    let unreadable = prepared.unreadable.clone();
    prepared.unreadable.retain(|config| config.holds_python);
    let mut codes = codes_of_unreadable(&prepared, &flags, stdin)?;
    let python = prepared
        .invocation
        .take()
        .map(|invocation| python_targets(invocation, has_dash, &rest, &prepared.overrides))
        .transpose()?
        .flatten();
    let native = python
        .as_ref()
        .is_none_or(|python| !python.stdin && python.range.is_none());
    let summarized = native && !flags.diff;
    let python_args = python.as_ref().map(|python| python.user_args.clone());
    let whole = python_args.as_ref() == Some(&prepared.ruff_args);
    if !stdin && !only_plain_files {
        fmt::on_large_stacks(|| ())?;
    }
    let mut run = None;
    match python {
        Some(python) if python.stdin => {
            crash::may_restart(false);
            codes.push(piped_python(python, &prepared, &flags)?);
        }
        Some(python) => run = Some(start_ruff(python, &flags, summarized)),
        None => {}
    }
    let found = run.as_ref().map(|run| match run {
        Ok(run) => python_files(run, &prepared, &flags).map(|found| (run, found)),
        Err(error) => Err(anyhow::anyhow!("{error:#}")),
    });
    let mut blocks = if stdin || only_plain_files {
        python::Blocks::default()
    } else {
        match &found {
            Some(Ok((_, found))) if whole => found.blocks(),
            _ => all_blocks(&prepared),
        }
    };
    let mut asked = homes::blocks_by_home(&prepared, &mut blocks)?;
    blocks.skip(&prepared.root, &unreadable);
    let args = python_args.as_deref().unwrap_or_default();
    let apart = match &found {
        Some(Ok((_, found))) => homes::formats_apart(args, &found.sources(), &prepared, &mut asked),
        _ => Ok(None),
    };
    prepared.ask(asked.as_deref());
    let reads_all = whole && summarized && asked.is_some() && prepared.memory.is_some();
    let sources = found.as_ref().and_then(|found| found.as_ref().ok());
    let known = sources
        .filter(|_| reads_all)
        .map(|(_, found)| (found.reach(), blocks.keys()));
    let taken = sources.map_or_else(HashSet::new, |(_, found)| found.markdown_named_as_python());
    let mut begun = None;
    let ruff = if let Some(found) = found {
        let format = || {
            found.and_then(|(run, found)| {
                apart?.map_or_else(
                    || crash::once("ruff format", || run.format(found)),
                    |runs| format_apart(runs, &flags, &prepared, summarized),
                )
            })
        };
        let choice = Choice::of(&prepared, &flags).without(&taken);
        let early = native && flags.dry();
        let (formatted, chosen) = beside(early.then_some(|| choice.make()), format);
        begun = chosen;
        report_python(formatted, (&prepared, &flags), summarized, &mut codes)?
    } else {
        None
    };
    if native {
        let files = Files {
            selected: None,
            begun,
            blocks,
            taken,
        };
        let known = known.zip(ruff.as_ref());
        let remember = again::remember_format(&mut prepared, &codes, files.chosen(), known);
        let format = || format_web(&prepared, &flags, range, ruff.as_ref(), files);
        codes.push(remembering(remember, format, again::with_left_out)?);
    }
    Ok(combine(&codes))
}

struct Picked {
    files: Vec<PathBuf>,
    passed_by: Vec<PathBuf>,
}

struct Files {
    selected: Option<Picked>,
    begun: Option<Chosen>,
    taken: HashSet<PathBuf>,
    blocks: python::Blocks,
}

impl Files {
    fn chosen(&self) -> Option<Picked> {
        let (_, selected, passed_by) = self.begun.as_ref()?.as_ref().ok()?;
        let files = selected.iter().flat_map(|group| &group.files);
        Some(Picked {
            files: files.cloned().collect(),
            passed_by: passed_by.clone(),
        })
    }
}

const MANY_SKIPPED: usize = 10;

fn warn_notes(report: &fmt::Report, level: LogLevel) -> Result<()> {
    if level >= LogLevel::Warn {
        let mut err = rasp_write::stderr().lock();
        for note in &report.notes {
            writeln!(err, "warning: {}", visible_lines(note))?;
        }
        let mut by_reason: BTreeMap<&str, Vec<&Skipped>> = BTreeMap::new();
        let to_say = |file: &&Skipped| !file.said && !fmt::is_partly_formatted(file);
        for file in report.skipped.iter().filter(to_say) {
            by_reason
                .entry(crate::skipped::kind(&file.reason))
                .or_default()
                .push(file);
        }
        for files in by_reason.into_values() {
            let named = if files.len() > MANY_SKIPPED {
                1
            } else {
                files.len()
            };
            for Skipped { path, reason, .. } in files.iter().take(named) {
                let note = fmt::left_unformatted(path, reason);
                writeln!(err, "warning: {}", visible_lines(&note))?;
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

fn note_python_left(prepared: &Prepared) {
    if prepared.only.is_some() {
        return;
    }
    for path in &prepared.paths {
        if python::is_python(path)
            && !crate::left_out::was_read(path)
            && !prepared.unreadable.iter().any(|config| config.covers(path))
            && path.is_file()
        {
            crate::skipped::asked(path, crate::skipped::passed_over_by_ruff(path));
        }
    }
}

fn format_web(
    prepared: &Prepared,
    flags: &WebFlags,
    range: Option<fmt::Span>,
    ruff: Option<&Ruff>,
    files: Files,
) -> Result<u8> {
    let native = native_report(prepared, flags, range, files);
    web_code(prepared, flags, ruff, native)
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
    if let Ok(Native::Report(report)) = &native {
        let python_ran = captured.is_some() || ruff.is_some_and(|ruff| ruff.others.is_some());
        nothing::formatted(prepared, flags, report, python_ran)?;
    }
    if let Some(style) =
        fmt_output::style(&prepared.ruff_args).filter(|_| flags.dry() && !flags.diff)
    {
        return match native? {
            Native::Stdin(code) => {
                if let Some(captured) = captured {
                    captured.print(false)?;
                }
                Ok(code)
            }
            Native::Report(report) => {
                warn_notes(&report, flags.level())?;
                let python = fmt_output::Python {
                    captured,
                    files: captured.map_or(0, |captured| captured.attempted),
                    stopped: captured.is_none()
                        && ruff
                            .and_then(|ruff| ruff.others)
                            .is_some_and(|others| others.failed > 0),
                };
                let code = fmt_output::write(&prepared.root, &python, &report, style)?;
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
                writeln!(out, "{}", crate::style::exact_in_a_pipe(&changed.path))?;
            }
        }
        if level >= LogLevel::Error {
            for failed in &report.failed {
                let (gap, reason) = failed.after_the_path(": ");
                let line = format!("{}{gap}{reason}", failed.path);
                writeln!(err, "error: {}", visible_but_colored(&line))?;
            }
        }
    } else if report.has_summary() {
        if flags.diff {
            for changed in &report.changed {
                if let Some(diff) = &changed.diff {
                    write!(out, "{}", crate::style::painted_or_patch(diff))?;
                }
            }
        }
        output::fmt_report(
            &mut out,
            &report,
            &prepared.root.to_string_lossy(),
            others.unwrap_or_default(),
            dry,
            Style::stdout(),
        )?;
    } else if !flags.diff {
        output::nothing(&mut out, Style::stdout())?;
        output::left_out(&mut out, &prepared.root.to_string_lossy(), Style::stdout())?;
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
    let gate = Gate::of(strict, flags.dry());
    let quiet = flags.level() < LogLevel::Error;
    let unchecked = strict::conclude(&report.skipped, gate, gate == Gate::Open || quiet)?;
    let is_unparsed = gate == Gate::Open && unchecked;
    if is_unparsed && flags.level() == LogLevel::Error {
        let mut err = rasp_write::stderr().lock();
        for file in report.skipped.iter().filter(|file| file.is_unparsed()) {
            let note = fmt::left_unformatted(&file.path, &file.reason);
            writeln!(err, "error: {}", visible_but_colored(&note))?;
        }
    }
    let left = |failed: &fmt::Failed| failed.missing.is_none() && !failed.unread;
    let stops = flags.dry()
        && report.failed.iter().filter(|failed| left(failed)).count() > report.broken_configs;
    let is_told = unchecked && !is_unparsed;
    if !quiet && !is_told && (stops || is_unparsed || crate::keep::has_left()) {
        strict::name_the_way_out()?;
    }
    Ok(unchecked)
}

fn native_report(
    prepared: &Prepared,
    flags: &WebFlags,
    range: Option<fmt::Span>,
    files: Files,
) -> Result<Native> {
    let level = flags.level();
    let choice = Choice::of(prepared, flags).without(&files.taken);
    let (resolver, selected) = match files.begun {
        Some(chosen) => {
            let (resolver, selected, _) = chosen?;
            (resolver, Some(selected))
        }
        None => (choice.resolver()?, None),
    };
    if let Some(path) = flags.stdin_filepath.as_ref() {
        let blocks = if is_markdown(path) {
            homes::stdin_blocks(prepared, path)?
        } else {
            python::Blocks::default()
        };
        let resolver = resolver.with_blocks(blocks);
        let configured = prepared.home.config.fmt.strict;
        return format_stdin(flags, &resolver, &prepared.root, path, range, configured)
            .map(Native::Stdin);
    }
    let dry = flags.dry();
    let mode = fmt::Mode {
        saves: (!dry).then(crate::write::formatted),
        diff: flags.diff,
        range,
        trace: level >= LogLevel::Debug,
        unknown: if flags.ignore_unknown || crate::variables::is_on(crate::skipped::IGNORE_UNKNOWN)
        {
            fmt::Unknown::Ignored
        } else {
            fmt::Unknown::Fails
        },
        python_blocks: files.blocks,
    };
    let request = choice.request();
    let selected = match (selected, files.selected) {
        (Some(selected), _) => selected,
        (None, Some(known))
            if known
                .passed_by
                .iter()
                .all(|folder| resolver.is_listed(folder, true)) =>
        {
            prepared.tree.one_group(known.files)?
        }
        _ => choice.select(&resolver)?.0,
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
            "error: {}",
            visible_lines(&format!("{}: {reason}", path.display()))
        )?;
    }
    Ok(())
}

fn show_piped(
    flags: &WebFlags,
    (path, rel): (&Path, &str),
    text: &str,
    formatted: &str,
    differs: bool,
) -> Result<()> {
    let mut out = rasp_write::stdout().lock();
    if flags.list_different {
        if differs {
            writeln!(out, "{}", path.display())?;
        }
    } else if flags.diff {
        let diff = fmt::unified_diff(rel, text, formatted);
        write!(out, "{}", crate::style::painted_or_patch(&diff))?;
    } else if flags.check {
        if differs && flags.level() >= LogLevel::Log {
            writeln!(out, "{} is not formatted", path.display())?;
        }
    } else {
        out.write_all(formatted.as_bytes())?;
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
    crash::may_restart(false);
    let level = flags.level();
    let gate = Gate::of(strict::requested(flags.strict, strict), flags.dry());
    let quiet = level < LogLevel::Error;
    let bytes = read_piped()?;
    let absolute = crate::canonical::named(path)?;
    if tools::reads_neighbours(&absolute) {
        rasp_write::hold(rasp_write::names_of(&absolute), bytes.clone());
    }
    let rel = engine::relative(root, &absolute);
    say_piped_left_out_by_a_table(flags, resolver, (path, &absolute, &rel), &bytes)?;
    let written = engine::without_parents(&crate::canonical::as_written(root, path)?);
    let ignored = is_left_out(resolver, root, &absolute, &bytes)?
        || (written != absolute
            && (is_left_out(resolver, root, &written, &bytes)?
                || tools::ruby::excludes_link(root, &written)));
    if let Some(reason) = fmt::not_text(&rel, &bytes) {
        if !flags.dry() {
            rasp_write::stdout().lock().write_all(&bytes)?;
        }
        let size = || fmt::length_of(&bytes);
        if ignored || fmt::skips_the_name(&rel) || fmt::left_out(root, &rel, resolver, size)? {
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
                visible_lines(&fmt::left_unformatted(&path.display().to_string(), reason))
            )?;
        }
        let is_told = quiet || gate == Gate::Open;
        let fails = strict::conclude(&[Skipped::new(&rel, reason)], gate, is_told)?;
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
    let is_wanted = |_: &&str| !ignored && fmt::formats_blocks(resolver, &absolute);
    let unread = resolver.blocks.problem(&text).filter(is_wanted);
    let unread = unread.map(|problem| format!("its Python code was left as written: {problem}"));
    if let Some(reason) = &unread {
        resolver.warn(format!("{rel}: {reason}"));
    }
    if level >= LogLevel::Log && resolver.unchecked().is_some() {
        tools::say_sql_dialects();
    }
    if flags.dry()
        && let Some(reason) = resolver.unchecked().or(unread)
    {
        piped_error(level, path, &reason)?;
        return Ok(2);
    }
    let untouched = resolver.untouched();
    skipped.extend(untouched.map(|reason| Skipped::new(&rel, reason)));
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
    let is_told_by_the_project = |note: &str| {
        let mut left_out = skipped
            .iter()
            .filter(|file| crate::skipped::is_left_out_by_project(file));
        left_out.any(|file| note.contains(&file.reason))
    };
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
            .filter(|note| !is_told_by_the_project(note))
            .chain(built)
        {
            writeln!(err, "warning: {}", visible_lines(&note))?;
        }
    }
    let differs = kept.is_some() || formatted != text;
    show_piped(flags, (path, &rel), &text, &formatted, differs)?;
    if strict::conclude(&skipped, gate, quiet)? {
        return Ok(2);
    }
    Ok(u8::from(kept.is_some() || flags.dry() && differs))
}

fn print_licenses() -> Result<ExitCode> {
    const OWN: &str = include_str!("../LICENSE");
    const OTHERS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/licenses.gz"));
    let mut out = rasp_write::stdout().lock();
    writeln!(out, "{OWN}")?;
    _ = std::io::copy(&mut flate2::read::GzDecoder::new(OTHERS), &mut out)?;
    crate::footer::say_beside_data("Printed the licenses");
    Ok(ExitCode::SUCCESS)
}

fn list_rules(json: bool) -> Result<ExitCode> {
    let mut out = rasp_write::stdout().lock();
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
    let longest = CATALOG.iter().map(|m| m.id.len()).max();
    let width = longest.unwrap_or_default() + 2;
    for m in CATALOG {
        let fix = if m.fixable {
            style.green(" fix")
        } else {
            "    ".to_owned()
        };
        writeln!(
            out,
            "{:<width$}{:<9}{:<9}{}  {}",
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

pub(crate) fn explained_elsewhere(rule: &str) -> Option<String> {
    let code = rule.strip_prefix("ruff/").unwrap_or(rule);
    let is_code = code.ends_with(|c: char| c.is_ascii_digit());
    if cfg!(feature = "python") && is_code && python::ruff_code(code).is_some() {
        return Some(format!(
            "`{rule}` is a rule of ruff; run `rasp lint --explain {code}` to read about it"
        ));
    }
    let name = rule.strip_prefix("oxlint/").unwrap_or(rule);
    let Some((id, _)) = oxlint::rule(name).filter(|_| cfg!(feature = "js")) else {
        return rules::explained_by_its_message(rule);
    };
    let (plugin, name) = id.split_once('/').unwrap_or(("eslint", &id));
    if plugin == crate::lint_javascript::OF_BIOME {
        return Some(format!(
            "`{rule}` is a rule of Biome that rasp has built in; read about it at {}",
            oxlint::page_of_rule(plugin, name)
        ));
    }
    let plugin = match plugin {
        "next" => "nextjs".to_owned(),
        plugin => plugin.replace('-', "_"),
    };
    Some(format!(
        "`{rule}` is a rule of oxlint; read about it at https://oxc.rs/docs/guide/usage/linter/rules/{plugin}/{name}"
    ))
}

fn explain(rule: &str) -> Result<ExitCode> {
    let Some(meta) = rules::meta(rule) else {
        if let Some(text) = i18n::rule_text(rule) {
            write!(rasp_write::stdout().lock(), "{text}")?;
            crate::footer::say(format!("Explained {rule}"));
            return Ok(ExitCode::SUCCESS);
        }
        if let Some(place) = explained_elsewhere(rule) {
            bail!("{place}");
        }
        if let Some(custom) = rules::custom(rule)? {
            write!(
                rasp_write::stdout().lock(),
                "{}",
                rules::custom_text(&custom)
            )?;
            crate::footer::say(format!("Explained {}{}", rules::CUSTOM, custom.id));
            return Ok(ExitCode::SUCCESS);
        }
        let ids: Vec<&str> = CATALOG.iter().map(|meta| meta.id).collect();
        bail!("{}", rules::unknown(rule, "", &ids));
    };
    let mut out = rasp_write::stdout().lock();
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
        "\nConfigure in rasp.toml:\n\n[rules]\n{} = \"error\"\n\n{}",
        meta.id,
        meta.suppression()
    )?;
    crate::footer::say(format!("Explained {}", meta.id));
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use clap::Parser as _;

    use super::{CheckArgs, Cli, pass_on};

    #[test]
    fn arguments_that_are_passed_on_are_the_ones_clap_reads() {
        let words = [
            "",
            "-",
            "--",
            "-V",
            "-Vq",
            "-qV",
            "-h",
            "--help",
            "--version",
            "--version=1",
            "--check",
            "--fix",
            "--config",
            "a b.py",
            "fmt",
            "help",
            "-é",
            "--no-fix",
        ];
        let mut count = 0;
        for command in ["fmt", "lint"] {
            let lines = words
                .iter()
                .flat_map(|first| words.map(|second| vec!["rasp", command, first, second]));
            for line in lines.chain([vec!["rasp", command], vec!["rasp", command, "."]]) {
                let args: Vec<OsString> = line.iter().map(OsString::from).collect();
                let Some(command) = pass_on(args.clone()) else {
                    continue;
                };
                count += 1;
                let direct = Cli {
                    command: Some(command),
                    check: CheckArgs::default(),
                };
                let parsed = Cli::try_parse_from(args).unwrap();
                assert_eq!(format!("{direct:?}"), format!("{parsed:?}"), "{line:?}");
            }
        }
        assert!(count > 300, "{count}");
        for line in [
            &["rasp"][..],
            &["rasp", "fmt", "--", "a.py"],
            &["rasp", "fmt", "--version", "--", "a.py"],
            &["rasp", "check"],
        ] {
            assert!(
                pass_on(line.iter().map(OsString::from)).is_none(),
                "{line:?}"
            );
        }
    }
}

mod arguments;
mod commit_msg;
pub(crate) mod config;
pub(crate) mod git;
pub(crate) mod install;
mod lint_staged;
mod migrate;
pub(crate) mod run;
mod unstaged;

pub(crate) use git::toplevel;

pub(crate) use migrate::ESLINT_CONFIGS;
use std::path::Path;
use std::process::ExitCode;

use anyhow::{Result, bail};
use clap::Subcommand;

use self::config::HookConfig;

#[derive(Debug, Subcommand)]
pub(crate) enum HooksCommand {
    #[command(about = "Write git hook scripts for every [hooks.<name>] table in rasp.toml")]
    Install {
        #[arg(long, help = "Back up and replace hooks that rasp did not write")]
        force: bool,
        #[arg(
            long,
            help = "First add hooks to rasp.toml that check staged files before a commit and run the ci pipeline before a push"
        )]
        local_ci: bool,
    },
    #[command(about = "Remove the git hook scripts rasp wrote and restore any backups")]
    Uninstall {
        #[arg(
            long,
            help = "Only undo `rasp hooks install --local-ci`: take its commands out of rasp.toml and keep every other hook"
        )]
        local_ci: bool,
    },
    #[command(about = "Run one hook now, the way git runs it")]
    Run {
        #[arg(
            long,
            help = "Use every tracked file instead of the files git would pass"
        )]
        all_files: bool,
        #[arg(help = "Hook name, like pre-commit or commit-msg")]
        hook: String,
        #[arg(
            trailing_var_arg = true,
            allow_hyphen_values = true,
            help = "Arguments git passes to the hook"
        )]
        args: Vec<String>,
    },
    #[command(about = "List configured hooks and whether they are installed")]
    List {
        #[arg(long, help = "Print the hooks as JSON")]
        json: bool,
    },
    #[command(
        about = "Import hooks from .husky/, lefthook.yml, .pre-commit-config.yaml, simple-git-hooks and lint-staged"
    )]
    Migrate {
        #[arg(long, help = "Print the rasp.toml tables instead of writing them")]
        dry_run: bool,
        #[arg(long, help = "Delete the old configs and unset a husky core.hooksPath")]
        remove_sources: bool,
    },
}

pub(crate) fn command(command: HooksCommand) -> Result<ExitCode> {
    match command {
        HooksCommand::Install {
            force,
            local_ci: false,
        } => install::install(force),
        HooksCommand::Install { force, .. } => {
            install_local_ci(&crate::canonical::current_folder()?, force)
        }
        HooksCommand::Uninstall { local_ci: false } => install::uninstall(),
        HooksCommand::Uninstall { .. } => {
            let from = crate::canonical::current_folder()?;
            if crate::ci::hooks::remove(&toplevel(&from)?, &from)? {
                install::prune()
            } else {
                Ok(ExitCode::SUCCESS)
            }
        }
        HooksCommand::Run {
            all_files,
            hook,
            args,
        } => run::run(&run::Options {
            hook,
            args,
            all_files,
        }),
        HooksCommand::List { json } => install::list(json),
        HooksCommand::Migrate {
            dry_run,
            remove_sources,
        } => migrate::run(dry_run, remove_sources),
    }
}

pub(crate) fn install_local_ci(from: &Path, force: bool) -> Result<ExitCode> {
    let top = toplevel(from)?;
    if !force && let Some(shared) = install::shared_folder(&top)? {
        bail!(
            "git reads the hooks of this project from {}, a folder other projects may use too; run `git config core.hooksPath '{}'` to give this project its own, or `rasp hooks install --local-ci --force`",
            shared.folder.display(),
            shared.own.display()
        );
    }
    crate::ci::hooks::add(&top, from)?;
    install::install(force)
}

fn config_summary(hook: &HookConfig) -> String {
    let mut parts = Vec::new();
    if hook
        .conventional
        .as_ref()
        .and_then(config::Conventional::rules)
        .is_some()
    {
        parts.push("conventional commits".to_owned());
    }
    if !hook.commands.is_empty() {
        parts.push(crate::style::plural(hook.commands.len(), "command"));
    }
    parts.join(", ")
}

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context as _, Result, bail};
use serde_json::json;

use super::config::{GIT_HOOKS, Hooks};
use super::git;
use super::run::quote;
use crate::config;

pub(crate) const MARKER: &str = ": rasp-managed-hook";
const BACKUP: &str = ".pre-rasp";

pub(crate) fn script(hook: &str) -> String {
    let exe = std::env::current_exe()
        .ok()
        .and_then(|path| path.canonicalize().ok())
        .map(|path| quoted(&path));
    let mut text = format!("#!/bin/sh\n{MARKER}\n");
    _ = writeln!(
        text,
        "if [ -n \"$RASP_BIN\" ]; then exec \"$RASP_BIN\" hooks run {hook} \"$@\"; fi"
    );
    if let Some(quoted) = exe {
        _ = writeln!(
            text,
            "if [ -x {quoted} ]; then exec {quoted} hooks run {hook} \"$@\"; fi"
        );
    }
    _ = writeln!(
        text,
        "if command -v rasp >/dev/null 2>&1; then exec rasp hooks run {hook} \"$@\"; fi"
    );
    _ = writeln!(
        text,
        "echo \"rasp: not found on PATH, skipping the {hook} hook\" >&2\nexit 0"
    );
    text
}

fn quoted(exe: &Path) -> String {
    let Some(text) = exe.to_str() else {
        let mut printed = String::new();
        for byte in exe.as_os_str().as_encoded_bytes() {
            _ = write!(printed, "\\{byte:03o}");
        }
        return format!("\"$(printf '{printed}')\"");
    };
    let text = text.replace('\\', "/");
    quote(text.strip_prefix("//?/").unwrap_or(&text))
}

pub(crate) fn managed(path: &Path) -> bool {
    managed_text(path).is_some()
}

pub(crate) fn managed_in(root: &Path) -> Vec<String> {
    let folder = git::toplevel(root).and_then(|top| git::hooks_dir(&top));
    let entries = folder.map(|folder| rasp_write::own_folder(&folder));
    let mut found: Vec<String> = entries.map_or_default(|entries| {
        entries
            .into_iter()
            .filter(|entry| managed(&entry.path()))
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect()
    });
    found.sort_unstable();
    found
}

fn managed_text(path: &Path) -> Option<String> {
    rasp_write::own_utf8(path).filter(|text| text.lines().any(|line| line == MARKER))
}

#[cfg(unix)]
fn make_executable(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))?;
    Ok(())
}

#[cfg(not(unix))]
#[expect(clippy::unnecessary_wraps, reason = "it can fail on Unix")]
const fn make_executable(_: &Path) -> Result<()> {
    Ok(())
}

fn backup_of(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(BACKUP);
    PathBuf::from(name)
}

fn same_text(path: &Path, backup: &Path) -> Option<String> {
    let is_file = |path: &Path| path.symlink_metadata().is_ok_and(|found| found.is_file());
    let text = rasp_write::own_utf8(path).filter(|_| is_file(path) && is_file(backup))?;
    (rasp_write::own_utf8(backup).as_ref() == Some(&text)).then_some(text)
}

fn load(top: &Path) -> Result<Hooks> {
    let loaded = config::load(top, None)?;
    Ok(loaded.config.hooks)
}

fn unused_below(top: &Path, folder: &Path) -> Option<String> {
    let folder = resolved(folder);
    let top = resolved(top);
    let below = folder.ancestors().take_while(|above| **above != *top);
    let file = below
        .filter(|above| above.starts_with(&top))
        .flat_map(|above| ["rasp.toml", ".rasp.toml"].map(|name| above.join(name)))
        .find(|file| {
            let text = rasp_write::own_text(file).unwrap_or_default();
            let table: toml::Table = text.parse().unwrap_or_default();
            table.contains_key("hooks")
        })?;
    Some(format!(
        "the [hooks] of {} are not used: rasp reads them only from the rasp.toml at the top of the repository",
        shown(&top, &file)
    ))
}

fn shown(top: &Path, path: &Path) -> String {
    path.strip_prefix(top)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

pub(crate) struct Shared {
    pub(crate) folder: PathBuf,
    pub(crate) own: PathBuf,
}

fn resolved(path: &Path) -> PathBuf {
    path.ancestors()
        .find_map(|there| {
            let rest = path.strip_prefix(there).ok()?;
            Some(there.canonicalize().ok()?.join(rest))
        })
        .unwrap_or_else(|| path.to_path_buf())
}

pub(crate) fn shared_folder(top: &Path) -> Result<Option<Shared>> {
    let folder = top.join(git::hooks_dir(top)?);
    let common = top.join(git::text(top, &["rev-parse", "--git-common-dir"])?);
    let is_ours = [top, &common]
        .iter()
        .any(|own| resolved(&folder).starts_with(resolved(own)));
    Ok((!is_ours).then(|| Shared {
        folder,
        own: git::real(&common).join("hooks"),
    }))
}

pub(crate) fn install(force: bool) -> Result<ExitCode> {
    let folder = std::env::current_dir()?;
    let top = git::toplevel(&folder)?;
    let hooks = load(&top)?;
    let dir = git::hooks_dir(&top)?;
    std::fs::create_dir_all(&dir).with_context(|| format!("cannot create {}", dir.display()))?;
    let mut out = std::io::stdout().lock();
    if let Some(custom) = git::config(&top, "core.hooksPath") {
        writeln!(out, "core.hooksPath is set to {custom}, installing there")?;
    }
    if let Some(unused) = unused_below(&top, &folder) {
        writeln!(out, "{}", crate::style::visible(&unused))?;
    } else if hooks.is_empty() {
        writeln!(
            out,
            "no hooks configured; add a [hooks.pre-commit] table to rasp.toml, or run `rasp hooks migrate`"
        )?;
    }
    let mut blocked = Vec::new();
    for name in hooks.keys() {
        let path = dir.join(name);
        if path.symlink_metadata().is_ok() && !managed(&path) {
            if force {
                let backup = backup_of(&path);
                let kept = shown(&top, &backup);
                if let Some(same) = same_text(&path, &backup) {
                    crate::write::take_away(&path, same)
                        .with_context(|| format!("cannot replace your {name} hook"))?;
                    writeln!(out, "the existing {name} hook is kept in {kept} already")?;
                } else if backup.symlink_metadata().is_ok() {
                    bail!(
                        "{kept} is an older hook that rasp kept; move or delete it first, so that your {name} hook can be kept there"
                    );
                } else {
                    rasp_write::move_new(&path, &backup)
                        .with_context(|| format!("cannot move your {name} hook to {kept}"))?;
                    writeln!(out, "moved the existing {name} hook to {kept}")?;
                }
            } else {
                blocked.push(name.clone());
                continue;
            }
        }
        managed_text(&path)
            .map_or_else(
                || crate::write::create_new(&path, script(name)),
                |read| crate::write::update(&path, read, script(name)),
            )
            .with_context(|| format!("cannot write {}", path.display()))?;
        make_executable(&path)?;
        writeln!(out, "installed {name} -> {}", shown(&top, &path))?;
    }
    _ = remove_unconfigured(&top, &dir, &hooks, &mut out)?;
    crate::footer::say(format!(
        "Installed {}",
        crate::style::plural(hooks.len() - blocked.len(), "hook")
    ));
    if blocked.is_empty() {
        Ok(ExitCode::SUCCESS)
    } else {
        writeln!(
            out,
            "kept existing hooks not written by rasp: {}; run `rasp hooks install --force` to back them up and replace them, or `rasp hooks migrate` to import them",
            blocked.join(", ")
        )?;
        Ok(ExitCode::from(1))
    }
}

fn remove_unconfigured(
    top: &Path,
    dir: &Path,
    hooks: &Hooks,
    out: &mut impl std::io::Write,
) -> Result<usize> {
    let mut removed = 0;
    for name in GIT_HOOKS {
        let path = dir.join(name);
        if !hooks.contains_key(*name)
            && let Some(text) = managed_text(&path)
        {
            crate::write::take_away(&path, text)
                .with_context(|| format!("cannot remove {}", path.display()))?;
            removed += 1;
            writeln!(out, "removed {name}, it is no longer configured")?;
            restore_backup(&path, out, top)?;
        }
    }
    Ok(removed)
}

pub(crate) fn prune() -> Result<ExitCode> {
    let top = git::toplevel(&std::env::current_dir()?)?;
    let hooks = load(&top)?;
    let dir = git::hooks_dir(&top)?;
    let removed = remove_unconfigured(&top, &dir, &hooks, &mut std::io::stdout().lock())?;
    crate::footer::say(format!("Removed {}", crate::style::plural(removed, "hook")));
    Ok(ExitCode::SUCCESS)
}

fn restore_backup(path: &Path, out: &mut impl std::io::Write, top: &Path) -> Result<()> {
    let backup = backup_of(path);
    if backup.symlink_metadata().is_ok() {
        rasp_write::move_new(&backup, path)
            .with_context(|| format!("cannot restore {}", path.display()))?;
        writeln!(out, "restored {}", shown(top, path))?;
    }
    Ok(())
}

pub(crate) fn uninstall() -> Result<ExitCode> {
    let top = git::toplevel(&std::env::current_dir()?)?;
    let dir = git::hooks_dir(&top)?;
    let mut out = std::io::stdout().lock();
    let mut removed = 0;
    for name in GIT_HOOKS {
        let path = dir.join(name);
        if let Some(text) = managed_text(&path) {
            crate::write::take_away(&path, text)
                .with_context(|| format!("cannot remove {}", path.display()))?;
            removed += 1;
            writeln!(out, "removed {name}")?;
        }
        if path.symlink_metadata().is_err() {
            restore_backup(&path, &mut out, &top)?;
        }
    }
    if removed == 0 {
        writeln!(out, "no rasp hooks installed in {}", shown(&top, &dir))?;
    }
    crate::footer::say(format!("Removed {}", crate::style::plural(removed, "hook")));
    Ok(ExitCode::SUCCESS)
}

pub(crate) fn list(json_output: bool) -> Result<ExitCode> {
    let folder = std::env::current_dir()?;
    let top = git::toplevel(&folder)?;
    let hooks = load(&top)?;
    let dir = git::hooks_dir(&top)?;
    let mut out = std::io::stdout().lock();
    if json_output {
        let items: Vec<_> = hooks
            .iter()
            .map(|(name, hook)| {
                json!({
                    "hook": name,
                    "installed": managed(&dir.join(name)),
                    "parallel": hook.parallel,
                    "fail_fast": hook.fail_fast.unwrap_or(true),
                    "commands": hook.commands.iter().enumerate().map(|(i, c)| json!({
                        "name": c.label(i),
                        "run": c.run,
                        "glob": c.glob,
                        "shebang": c.shebang,
                        "exclude": c.exclude,
                        "root": c.root,
                    })).collect::<Vec<_>>(),
                })
            })
            .collect();
        writeln!(
            out,
            "{}",
            serde_json::to_string_pretty(&json!({ "hooks_dir": dir, "hooks": items }))?
        )?;
        return Ok(ExitCode::SUCCESS);
    }
    crate::footer::say(format!(
        "Listed {}",
        crate::style::plural(hooks.len(), "hook")
    ));
    if let Some(unused) = unused_below(&top, &folder) {
        writeln!(out, "{}", crate::style::visible(&unused))?;
    }
    if hooks.is_empty() {
        writeln!(out, "no hooks configured in rasp.toml")?;
        return Ok(ExitCode::SUCCESS);
    }
    for (name, hook) in &hooks {
        let installed = if managed(&dir.join(name)) {
            "installed"
        } else {
            "not installed"
        };
        let mode = if hook.parallel {
            "parallel"
        } else {
            "sequential"
        };
        writeln!(out, "{name} ({installed}, {mode})")?;
        if let Some(rules) = hook
            .conventional
            .as_ref()
            .and_then(super::config::Conventional::rules)
        {
            let types = if rules.types.is_empty() {
                "default types".to_owned()
            } else {
                rules.types.join(", ")
            };
            writeln!(out, "  conventional commits ({types})")?;
        }
        for command in &hook.commands {
            let run = command.run.trim();
            let mut line = command
                .name
                .as_ref()
                .map_or_else(|| format!("  {run}"), |name| format!("  {name}: {run}"));
            if !command.glob.is_empty() {
                _ = write!(line, " [glob {}]", command.glob.join(", "));
            }
            if !command.shebang.is_empty() {
                _ = write!(line, " [shebang {}]", command.shebang.join(", "));
            }
            if let Some(root) = &command.root {
                _ = write!(line, " [root {root}]");
            }
            if command.always_run {
                line.push_str(" [always run]");
            }
            writeln!(out, "{}", crate::style::visible_lines(&line))?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

use std::io::Write as _;
use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context as _, Result, bail};

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum Provider {
    Github,
}

fn action_ref() -> String {
    format!("v{}", env!("CARGO_PKG_VERSION"))
}

pub(crate) fn default_branch(root: &Path) -> String {
    crate::hooks::git::look(root, &["symbolic-ref", "-q", "refs/remotes/origin/HEAD"])
        .ok()
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .and_then(|name| {
            name.trim()
                .strip_prefix("refs/remotes/origin/")
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "main".to_owned())
}

pub(crate) fn workflow(pipeline: &str, reusable: bool, branch: &str) -> String {
    let version = action_ref();
    let branch = if branch == "main" {
        branch.to_owned()
    } else {
        let name = branch.replace('+', "\\+");
        let name = if name.starts_with('!') {
            format!("\\{name}")
        } else {
            name
        };
        serde_json::json!(name).to_string()
    };
    let header = format!(
        "name: rasp\n\non:\n  pull_request:\n  push:\n    branches: [{branch}]\n\npermissions:\n  contents: read\n\n"
    );
    if reusable {
        return format!(
            "{header}jobs:\n  rasp:\n    uses: pulkitxm/rasp/.github/workflows/rasp.yml@{version}\n    with:\n      pipeline: {pipeline}\n      version: {version}\n"
        );
    }
    format!(
        "{header}jobs:\n  rasp:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v5\n        with:\n          fetch-depth: 0\n      - uses: pulkitxm/rasp@{version}\n        with:\n          version: {version}\n          pipeline: {pipeline}\n"
    )
}

pub(crate) fn run(
    root: &Path,
    provider: Provider,
    pipeline: &str,
    reusable: bool,
    force: bool,
) -> Result<ExitCode> {
    match provider {
        Provider::Github => {
            let dir = root.join(".github").join("workflows");
            let path = dir.join("rasp.yml");
            let branch = default_branch(root);
            let plain = workflow(pipeline, reusable, &branch);
            let text = crate::agents::setup::keep_formatted(
                root,
                ".github/workflows/rasp.yml",
                "",
                plain.clone(),
            );
            let is_written = !force
                && rasp_write::read_disk_to_string(&path).is_ok_and(|old| {
                    let old = old.replace("\r\n", "\n");
                    old == plain || old == text.replace("\r\n", "\n")
                });
            if path.exists() && !force && !is_written {
                bail!(
                    "{} already exists; pass --force to replace it",
                    path.display()
                );
            }
            let gitignore = root.join(".gitignore");
            let read = match rasp_write::read_disk_to_string(&gitignore) {
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                read => Some(read.context("cannot read .gitignore")?),
            };
            let existing = read.clone().unwrap_or_default();
            let is_ignored = existing.lines().any(|line| {
                matches!(
                    line.trim(),
                    ".rasp" | ".rasp/" | ".rasp/cache" | ".rasp/cache/"
                )
            });
            if !is_ignored {
                let newline = if existing.contains("\r\n") {
                    "\r\n"
                } else {
                    "\n"
                };
                let mut text = existing;
                if !text.is_empty() && !text.ends_with('\n') {
                    text.push_str(newline);
                }
                text.push_str(".rasp/cache/");
                text.push_str(newline);
                crate::write::amend(&gitignore, read.as_deref(), &text)
                    .context("cannot write .gitignore")?;
                writeln!(std::io::stdout(), ".gitignore: added .rasp/cache/")?;
            }
            if is_written {
                writeln!(
                    std::io::stdout(),
                    ".github/workflows/rasp.yml already runs `rasp run {pipeline}` on pull requests and pushes to {branch}, nothing changed"
                )?;
                return Ok(ExitCode::SUCCESS);
            }
            rasp_write::stay_in_the_project(&path)
                .with_context(|| format!("cannot write {}", path.display()))?;
            std::fs::create_dir_all(&dir)
                .with_context(|| format!("cannot create {}", dir.display()))?;
            if force {
                crate::write::replace(&path, text)
            } else {
                crate::write::create_new(&path, text)
            }
            .with_context(|| format!("cannot write {}", path.display()))?;
            let mut out = std::io::stdout().lock();
            crate::footer::say("Wrote .github/workflows/rasp.yml");
            writeln!(
                out,
                ".github/workflows/rasp.yml: runs `rasp run {pipeline}` on pull requests and pushes to {branch}{}",
                if reusable {
                    " through the reusable workflow"
                } else {
                    ""
                }
            )?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

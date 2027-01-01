#![expect(
    clippy::disallowed_methods,
    reason = "it starts one program after another"
)]

use std::io::{Read as _, Write as _};
use std::path::PathBuf;
use std::process::{Command, Stdio};

use rasp_ci::Severity;
use rasp_ci::actions::{Project, lint};
use rasp_ci::shell::{Dialect, Issue, NoShellLinter, Script, ShellLinter};
use serde::Deserialize;

#[derive(Debug)]
struct Shellcheck {
    binary: PathBuf,
    root: PathBuf,
}

#[derive(Deserialize)]
struct Found {
    code: u32,
    level: String,
    line: usize,
    column: usize,
    message: String,
}

impl Shellcheck {
    fn run(&self, script: &Script) -> Result<Vec<Issue>, String> {
        let dialect = match script.dialect.unwrap_or(Dialect::Sh) {
            Dialect::Sh => "sh",
            Dialect::Bash => "bash",
            Dialect::Dash => "dash",
            Dialect::Ksh => "ksh",
        };
        let excluded: Vec<String> = script.excluded.iter().map(u32::to_string).collect();
        let mut child = Command::new(&self.binary)
            .current_dir(&self.root)
            .args(["--norc", "-f", "json", "-x", "--shell", dialect, "-e"])
            .args([&excluded.join(","), "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| e.to_string())?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(script.text.as_bytes())
                .map_err(|e| e.to_string())?;
        }
        let mut output = String::new();
        if let Some(mut stdout) = child.stdout.take() {
            _ = stdout
                .read_to_string(&mut output)
                .map_err(|e| e.to_string())?;
        }
        _ = child.wait().map_err(|e| e.to_string())?;
        let found: Vec<Found> = serde_json::from_str(&output).map_err(|e| e.to_string())?;
        Ok(found
            .into_iter()
            .map(|issue| Issue {
                code: issue.code,
                severity: match issue.level.as_str() {
                    "error" => Severity::Error,
                    "warning" => Severity::Warning,
                    "info" => Severity::Info,
                    _ => Severity::Style,
                },
                line: issue.line,
                column: issue.column,
                message: issue.message,
            })
            .collect())
    }
}

impl ShellLinter for Shellcheck {
    fn lint(&self, scripts: &[Script]) -> Result<Vec<Vec<Issue>>, String> {
        scripts.iter().map(|script| self.run(script)).collect()
    }
}

fn main() -> Result<(), String> {
    let shellcheck = std::env::var_os("SHELLCHECK").map(PathBuf::from);
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lines() {
        let line = line.map_err(|e| e.to_string())?;
        let (root, relative) = line.split_once('\t').ok_or("expected ROOT<TAB>PATH")?;
        let root = PathBuf::from(root);
        let path = root.join(relative);
        let shell: Box<dyn ShellLinter> = match shellcheck.clone() {
            Some(binary) => Box::new(Shellcheck { binary, root }),
            None => Box::new(NoShellLinter),
        };
        let result = std::fs::read(&path)
            .map_err(|e| e.to_string())
            .and_then(|source| {
                let project = Project::find(&path)?;
                lint(&source, &path, relative, project.as_ref(), shell.as_ref())
            });
        let findings: Vec<_> = match result {
            Ok(checked) => checked
                .findings
                .iter()
                .map(|f| serde_json::json!([f.line, f.column, f.rule, f.message, f.end_column]))
                .chain(
                    checked
                        .unchecked
                        .iter()
                        .map(|reason| serde_json::json!([0, 0, "error", reason.to_string(), 0])),
                )
                .collect(),
            Err(error) => vec![serde_json::json!([0, 0, "error", error, 0])],
        };
        writeln!(out, "{}", serde_json::json!([line, findings])).map_err(|e| e.to_string())?;
    }
    Ok(())
}

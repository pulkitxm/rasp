use std::io::Write as _;

use anyhow::Result;

pub(crate) const CHILD: &str = "RASP_RUFF_CHILD";
const RUFF_ONLY: &str = "RASP_RUFF_ONLY";
const OVERRIDES: &str = "RASP_RUFF_OVERRIDES";

pub(crate) fn ruff_only() -> bool {
    std::env::var_os(RUFF_ONLY).is_some()
}

pub(crate) fn passed_overrides() -> Option<Vec<String>> {
    let text = std::env::var(OVERRIDES).ok().filter(|_| ruff_only())?;
    serde_json::from_str(&text).ok()
}

pub(crate) fn run_lint(invocation: &crate::python::Invocation) -> Result<u8> {
    let status = crate::child::rasp()?
        .arg("lint")
        .args(&invocation.user_args)
        .env(CHILD, "1")
        .env(RUFF_ONLY, "1")
        .env(OVERRIDES, serde_json::to_string(&invocation.overrides)?)
        .stdin(std::process::Stdio::null())
        .status()?;
    Ok(status
        .code()
        .and_then(|code| u8::try_from(code).ok())
        .unwrap_or(2))
}

pub(crate) fn merge(runs: Vec<Captured>) -> Option<Captured> {
    if runs.len() < 2 {
        return runs.into_iter().next();
    }
    let dry = runs
        .iter()
        .flat_map(|run| run.stdout.lines())
        .find(|line| summary(line.trim_end()).is_some())
        .map(|line| line.contains("would be reformatted") || line.contains("already formatted"));
    let mut stdout = String::new();
    for line in runs.iter().flat_map(|run| run.stdout.split_inclusive('\n')) {
        if summary(line.trim_end()).is_none() {
            stdout.push_str(line);
        }
    }
    let tally = runs
        .iter()
        .filter_map(|run| run.tally)
        .reduce(|left, right| Tally {
            changed: left.changed + right.changed,
            unchanged: left.unchanged + right.unchanged,
        });
    if let (Some(tally), Some(dry)) = (tally, dry) {
        stdout.push_str(&summary_line(tally, dry));
        stdout.push('\n');
    }
    Some(Captured {
        code: runs.iter().map(|run| run.code).max().unwrap_or_default(),
        stdout,
        tally,
        duration: runs.iter().map(|run| run.duration).sum(),
        terse: runs.iter().any(|run| run.terse),
    })
}

fn summary_line(tally: Tally, dry: bool) -> String {
    let (changed, unchanged) = if dry {
        ("would be reformatted", "already formatted")
    } else {
        ("reformatted", "left unchanged")
    };
    let count = |files: usize, phrase: &str| {
        let noun = if files == 1 { "file" } else { "files" };
        format!("{files} {noun} {phrase}")
    };
    match (tally.changed, tally.unchanged) {
        (0, kept) => count(kept, unchanged),
        (fixed, 0) => count(fixed, changed),
        (fixed, kept) => format!("{}, {}", count(fixed, changed), count(kept, unchanged)),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Tally {
    pub(crate) changed: usize,
    pub(crate) unchanged: usize,
}

pub(crate) struct Captured {
    pub(crate) code: u8,
    pub(crate) stdout: String,
    pub(crate) tally: Option<Tally>,
    pub(crate) duration: std::time::Duration,
    pub(crate) terse: bool,
}

impl Captured {
    pub(crate) fn print(&self, without_summary: bool) -> Result<()> {
        let mut out = std::io::stdout().lock();
        for line in self.stdout.split_inclusive('\n') {
            if without_summary && summary(line.trim_end()).is_some() {
                continue;
            }
            out.write_all(line.as_bytes())?;
        }
        Ok(())
    }

    pub(crate) fn print_terse(&self, paths: bool, errors: bool) -> Result<()> {
        let mut out = std::io::stdout().lock();
        let mut err = std::io::stderr().lock();
        for line in self.stdout.lines() {
            if line.trim().is_empty() || summary(line).is_some() {
                continue;
            }
            match unformatted(line) {
                Some(path) => {
                    if paths {
                        writeln!(out, "{path}")?;
                    }
                }
                None => {
                    if errors {
                        writeln!(err, "error: {line}")?;
                    }
                }
            }
        }
        Ok(())
    }
}

fn unformatted(line: &str) -> Option<&str> {
    let (location, _) = line.split_once(": unformatted: ")?;
    let (location, _column) = location.rsplit_once(':')?;
    let (path, _line) = location.rsplit_once(':')?;
    Some(path)
}

fn sets_output_format(args: &[std::ffi::OsString]) -> bool {
    args.iter().any(|arg| {
        arg.to_str()
            .is_some_and(|text| text.starts_with("--output-format"))
    })
}

const WAIT: &str = "RASP_RUFF_WAIT";
const GO: &[u8] = b"go";

pub(crate) fn run_captured(
    invocation: &crate::python::Invocation,
    terse: bool,
) -> Result<Captured> {
    let (mut command, terse) = command(invocation, terse)?;
    let started = std::time::Instant::now();
    let output = command.output()?;
    Ok(captured(&output, started, terse))
}

pub(crate) struct Waiting {
    child: std::process::Child,
    terse: bool,
}

pub(crate) fn spawn_waiting(
    invocation: &crate::python::Invocation,
    terse: bool,
) -> Result<Waiting> {
    let (mut command, terse) = command(invocation, terse)?;
    _ = command
        .env(WAIT, "1")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped());
    Ok(Waiting {
        child: command.spawn()?,
        terse,
    })
}

impl Waiting {
    pub(crate) fn go(mut self) -> Result<Captured> {
        let started = std::time::Instant::now();
        if let Some(mut stdin) = self.child.stdin.take() {
            stdin.write_all(GO)?;
        }
        let output = self.child.wait_with_output()?;
        Ok(captured(&output, started, self.terse))
    }

    pub(crate) fn skip(mut self) {
        drop(self.child.stdin.take());
        drop(self.child.wait_with_output());
    }
}

pub(crate) fn wait_for_go() -> Result<bool> {
    if std::env::var_os(WAIT).is_none() {
        return Ok(true);
    }
    let mut signal = Vec::new();
    _ = std::io::Read::read_to_end(&mut std::io::stdin().lock(), &mut signal)?;
    Ok(signal == GO)
}

fn command(
    invocation: &crate::python::Invocation,
    terse: bool,
) -> Result<(std::process::Command, bool)> {
    let terse = terse && !sets_output_format(&invocation.user_args);
    let mut args = invocation.user_args.clone();
    if terse {
        args.retain(|arg| arg != "-q" && arg != "--quiet");
        args.insert(0, "concise".into());
        args.insert(0, "--output-format".into());
    }
    let mut command = crate::child::rasp()?;
    _ = command
        .arg("fmt")
        .args(&args)
        .env(CHILD, "1")
        .env(RUFF_ONLY, "1")
        .env(OVERRIDES, serde_json::to_string(&invocation.overrides)?)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::inherit());
    if terse {
        _ = command.env_remove("CLICOLOR_FORCE").env("NO_COLOR", "1");
    } else if crate::style::Style::stdout().color {
        _ = command.env("CLICOLOR_FORCE", "1");
    }
    Ok((command, terse))
}

fn captured(output: &std::process::Output, started: std::time::Instant, terse: bool) -> Captured {
    let stdout = crate::slash::tool_text(&String::from_utf8_lossy(&output.stdout)).into_owned();
    let tally = stdout.lines().rev().find_map(summary);
    Captured {
        code: output
            .status
            .code()
            .and_then(|code| u8::try_from(code).ok())
            .unwrap_or(2),
        stdout,
        tally,
        duration: started.elapsed(),
        terse,
    }
}

fn summary(line: &str) -> Option<Tally> {
    let mut tally = Tally::default();
    for part in line.split(", ") {
        let (count, rest) = part.split_once(' ')?;
        let count: usize = count.parse().ok()?;
        let phrase = rest
            .strip_prefix("files ")
            .or_else(|| rest.strip_prefix("file "))?;
        match phrase {
            "would be reformatted" | "reformatted" => tally.changed = count,
            "already formatted" | "left unchanged" => tally.unchanged = count,
            _ => return None,
        }
    }
    Some(tally)
}

#[cfg(test)]
mod summary_tests {
    use super::{Captured, Tally, merge, summary};

    fn run(code: u8, stdout: &str) -> Captured {
        Captured {
            code,
            stdout: stdout.to_owned(),
            tally: stdout.lines().rev().find_map(summary),
            duration: std::time::Duration::from_millis(5),
            terse: false,
        }
    }

    #[test]
    fn merging_runs_keeps_their_lines_and_writes_one_summary() {
        let merged = merge(vec![
            run(
                1,
                "Would reformat: web/a.py\n1 file would be reformatted, 1 file already formatted\n",
            ),
            run(0, "2 files already formatted\n"),
        ])
        .unwrap();
        assert_eq!(
            merged.stdout,
            "Would reformat: web/a.py\n1 file would be reformatted, 3 files already formatted\n"
        );
        assert_eq!(merged.code, 1);
        assert_eq!(
            merged.tally,
            Some(Tally {
                changed: 1,
                unchanged: 3
            })
        );
        assert_eq!(merged.duration, std::time::Duration::from_millis(10));
        let written = merge(vec![
            run(0, "1 file reformatted\n"),
            run(0, "1 file reformatted\n"),
        ])
        .unwrap();
        assert_eq!(written.stdout, "2 files reformatted\n");
    }

    #[test]
    fn reads_every_summary_ruff_writes() {
        let tally = |changed, unchanged| Some(Tally { changed, unchanged });
        assert_eq!(
            summary("1 file would be reformatted, 2 files already formatted"),
            tally(1, 2)
        );
        assert_eq!(
            summary("3 files reformatted, 1 file left unchanged"),
            tally(3, 1)
        );
        assert_eq!(summary("2 files would be reformatted"), tally(2, 0));
        assert_eq!(summary("1 file reformatted"), tally(1, 0));
        assert_eq!(summary("4 files already formatted"), tally(0, 4));
        assert_eq!(summary("1 file left unchanged"), tally(0, 1));
    }

    #[test]
    fn ignores_lines_that_are_not_a_summary() {
        for line in [
            "",
            "[]",
            "unformatted: File would be reformatted",
            " --> ugly.py:1:6",
            "1 + x = {}",
            "2 files need formatting",
            "x files reformatted",
        ] {
            assert_eq!(summary(line), None, "{line}");
        }
    }
}

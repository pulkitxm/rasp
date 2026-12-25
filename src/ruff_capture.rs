use std::io::Write as _;
use std::sync::{Mutex, MutexGuard, PoisonError};

use anyhow::Result;
use serde::{Deserialize, Serialize};

pub(crate) const CHILD: &str = "RASP_RUFF_CHILD";

pub(crate) fn merge(runs: Vec<Captured>, format: Option<&str>) -> Option<Captured> {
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
    let texts: Vec<&str> = runs.iter().map(|run| run.stdout.as_str()).collect();
    if let Some(document) = format.and_then(|format| crate::ruff_reports::join(format, &texts)) {
        stdout = document;
    } else if let (Some(tally), Some(dry)) = (tally, dry) {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub(crate) struct Tally {
    pub(crate) changed: usize,
    pub(crate) unchanged: usize,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Captured {
    pub(crate) code: u8,
    pub(crate) stdout: String,
    pub(crate) tally: Option<Tally>,
    pub(crate) duration: std::time::Duration,
    pub(crate) terse: bool,
}

impl Captured {
    pub(crate) fn print(&self, without_summary: bool) -> Result<()> {
        let mut out = std::io::BufWriter::with_capacity(1 << 16, std::io::stdout().lock());
        for line in self.stdout.split_inclusive('\n') {
            if without_summary && summary(line.trim_end()).is_some() {
                continue;
            }
            out.write_all(line.as_bytes())?;
        }
        out.flush()?;
        Ok(())
    }

    pub(crate) fn print_terse(&self, paths: bool, errors: bool) -> Result<()> {
        let mut out = std::io::BufWriter::with_capacity(1 << 16, std::io::stdout().lock());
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
                        out.flush()?;
                        writeln!(err, "error: {line}")?;
                    }
                }
            }
        }
        out.flush()?;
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

pub(crate) fn run_captured(
    invocation: &crate::python::Invocation,
    terse: bool,
) -> Result<Captured> {
    let terse = terse && !sets_output_format(&invocation.user_args);
    let mut args = invocation.user_args.clone();
    if terse {
        args.retain(|arg| arg != "-q" && arg != "--quiet");
        args.insert(0, "concise".into());
        args.insert(0, "--output-format".into());
    }
    if let Some(color) = color(&args, terse) {
        args.insert(0, color.into());
    }
    let invocation = invocation.with_args(&args)?;
    let started = std::time::Instant::now();
    let (code, stdout) = stdout_of(|| crate::python::run_here(invocation))?;
    let stdout = crate::slash::tool_text(&String::from_utf8_lossy(&stdout)).into_owned();
    let tally = stdout.lines().rev().find_map(summary);
    Ok(Captured {
        code,
        stdout,
        tally,
        duration: started.elapsed(),
        terse,
    })
}

fn color(args: &[std::ffi::OsString], terse: bool) -> Option<&'static str> {
    let chosen = args
        .iter()
        .any(|arg| arg.to_str().is_some_and(|text| text.starts_with("--color")));
    if chosen {
        None
    } else if terse {
        Some("--color=never")
    } else if crate::style::Style::stdout().color
        && std::env::var_os("NO_COLOR").is_none_or(|value| value.is_empty())
    {
        Some("--color=always")
    } else {
        None
    }
}

static BEFORE_CAPTURE: Mutex<Option<filedescriptor::FileDescriptor>> = Mutex::new(None);

fn before_capture() -> MutexGuard<'static, Option<filedescriptor::FileDescriptor>> {
    BEFORE_CAPTURE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn restore_stdout() {
    use filedescriptor::{FileDescriptor, StdioDescriptor};
    let original = before_capture().take();
    if let Some(original) = original {
        drop(FileDescriptor::redirect_stdio(
            &original,
            StdioDescriptor::Stdout,
        ));
    }
}

fn stdout_of(run: impl FnOnce() -> Result<u8>) -> Result<(u8, Vec<u8>)> {
    use filedescriptor::{FileDescriptor, Pipe, StdioDescriptor};
    let Pipe { mut read, write } = Pipe::new()?;
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        std::io::Read::read_to_end(&mut read, &mut bytes).map(|_| bytes)
    });
    std::io::stdout().flush()?;
    let original = FileDescriptor::redirect_stdio(&write, StdioDescriptor::Stdout)?;
    drop(write);
    *before_capture() = original.try_clone().ok();
    let code = run();
    *before_capture() = None;
    let flushed = std::io::stdout().flush();
    drop(FileDescriptor::redirect_stdio(
        &original,
        StdioDescriptor::Stdout,
    )?);
    let bytes = reader
        .join()
        .map_err(|_| anyhow::anyhow!("cannot read ruff's output"))??;
    flushed?;
    Ok((code?, bytes))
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
        ], None)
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
        let written = merge(
            vec![
                run(0, "1 file reformatted\n"),
                run(0, "1 file reformatted\n"),
            ],
            None,
        )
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

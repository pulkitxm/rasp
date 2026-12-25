use std::ffi::OsString;
use std::io::{IsTerminal as _, Write as _};
use std::path::PathBuf;

use anyhow::Result;

use crate::python::{Invocation, PythonFiles, Session};

pub(crate) const CHILD: &str = "RASP_RUFF_CHILD";

pub(crate) fn merge(runs: Vec<Captured>, format: Option<&str>) -> Option<Captured> {
    if runs.len() < 2 {
        return runs.into_iter().next();
    }
    let texts: Vec<&str> = runs.iter().map(|run| run.stdout.as_str()).collect();
    let summaries: Vec<String> = runs
        .iter()
        .map(|run| String::from_utf8_lossy(&run.summary).into_owned())
        .collect();
    let summaries: Vec<&str> = summaries.iter().map(String::as_str).collect();
    let tally = runs.iter().filter_map(|run| run.tally).reduce(Tally::plus);
    Some(Captured {
        code: runs.iter().map(|run| run.code).max().unwrap_or_default(),
        stdout: format
            .and_then(|format| crate::ruff_reports::join(format, &texts))
            .unwrap_or_else(|| with_one_summary(&texts)),
        summary: with_one_summary(&summaries).into_bytes(),
        tally,
        failed: runs.iter().map(|run| run.failed).sum(),
        duration: runs.iter().map(|run| run.duration).sum(),
        terse: runs.iter().any(|run| run.terse),
        repeatable: runs.iter().all(|run| run.repeatable),
    })
}

fn with_one_summary(texts: &[&str]) -> String {
    let mut joined = String::new();
    let mut total: Option<Tally> = None;
    let mut dry = false;
    for line in texts.iter().flat_map(|text| text.split_inclusive('\n')) {
        if let Some(tally) = summary(line.trim_end()) {
            dry |= line.contains("would be reformatted") || line.contains("already formatted");
            total = Some(total.map_or(tally, |total| total.plus(tally)));
        } else {
            joined.push_str(line);
        }
    }
    if let Some(total) = total {
        joined.push_str(&summary_line(total, dry));
        joined.push('\n');
    }
    joined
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct Tally {
    pub(crate) changed: usize,
    pub(crate) unchanged: usize,
}

impl Tally {
    const fn plus(self, other: Self) -> Self {
        Self {
            changed: self.changed + other.changed,
            unchanged: self.unchanged + other.unchanged,
        }
    }
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct Captured {
    pub(crate) code: u8,
    pub(crate) stdout: String,
    summary: Vec<u8>,
    pub(crate) tally: Option<Tally>,
    pub(crate) failed: usize,
    pub(crate) duration: std::time::Duration,
    pub(crate) terse: bool,
    pub(crate) repeatable: bool,
}

impl Captured {
    pub(crate) fn print(&self, without_summary: bool) -> Result<()> {
        let mut out = std::io::BufWriter::with_capacity(1 << 16, rasp_write::stdout().lock());
        for line in self.stdout.split_inclusive('\n') {
            if without_summary && summary(line.trim_end()).is_some() {
                continue;
            }
            out.write_all(line.as_bytes())?;
        }
        out.flush()?;
        rasp_write::stderr().lock().write_all(&self.summary)?;
        Ok(())
    }

    pub(crate) fn print_terse(&self, paths: bool, errors: bool) -> Result<()> {
        let mut out = std::io::BufWriter::with_capacity(1 << 16, rasp_write::stdout().lock());
        let mut err = rasp_write::stderr().lock();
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

fn sets_output_format(args: &[OsString]) -> bool {
    args.iter().any(|arg| {
        arg.to_str()
            .is_some_and(|text| text.starts_with("--output-format"))
    })
}

pub(crate) fn use_json(args: &mut [OsString]) {
    const REPORTS: [&str; 4] = ["sarif", "github", "junit", "gitlab"];
    let mut follows = false;
    for arg in args {
        let text = arg.to_str().unwrap_or_default().to_owned();
        if follows && REPORTS.contains(&text.as_str()) {
            *arg = "json".into();
        } else if let Some(value) = text.strip_prefix("--output-format=")
            && REPORTS.contains(&value)
        {
            *arg = "--output-format=json".into();
        }
        follows = text == "--output-format";
    }
}

pub(crate) struct Run {
    session: Session,
    terse: bool,
    started: std::time::Instant,
}

impl Run {
    pub(crate) fn start(invocation: Invocation, summarized: bool, terse: bool) -> Result<Self> {
        let started = std::time::Instant::now();
        let terse = terse && !sets_output_format(&invocation.user_args);
        let mut args = invocation.user_args.clone();
        if terse {
            args.retain(|arg| arg != "-q" && arg != "--quiet");
            args.insert(0, "concise".into());
            args.insert(0, "--output-format".into());
        }
        if summarized && let Some(color) = color(&args, terse) {
            args.insert(0, color.into());
        }
        let invocation = if args == invocation.user_args {
            invocation
        } else {
            invocation.with_args(&args)?
        };
        Ok(Self {
            session: Session::start(invocation)?,
            terse,
            started,
        })
    }

    pub(crate) fn find(&self) -> Result<PythonFiles<'_>> {
        self.session.find()
    }

    pub(crate) fn format(
        &self,
        found: PythonFiles<'_>,
    ) -> Result<(Option<Captured>, Vec<PathBuf>)> {
        let mut stdout = Vec::new();
        let formatted = found.format(&mut stdout)?;
        let stdout = crate::slash::tool_text(&String::from_utf8_lossy(&stdout)).into_owned();
        let captured = (formatted.attempted > 0).then(|| Captured {
            code: formatted.code,
            tally: stdout.lines().rev().find_map(summary),
            stdout,
            summary: formatted.summary,
            failed: formatted.failed,
            duration: self.started.elapsed(),
            terse: self.terse,
            repeatable: formatted.repeatable,
        });
        Ok((captured, formatted.too_deep))
    }
}

fn color(args: &[OsString], terse: bool) -> Option<&'static str> {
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
    } else if std::io::stdout().is_terminal() {
        Some("--color=never")
    } else {
        None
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
            summary: Vec::new(),
            tally: stdout.lines().rev().find_map(summary),
            failed: 0,
            duration: std::time::Duration::from_millis(5),
            terse: false,
            repeatable: true,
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

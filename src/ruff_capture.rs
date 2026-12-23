use std::io::Write as _;

use anyhow::Result;

pub(crate) const CHILD: &str = "RASP_RUFF_CHILD";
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

fn code_and_path(line: &str) -> Option<(&str, &str)> {
    if let Some(fields) = line.strip_prefix("##vso[") {
        let field = |name: &str| {
            fields
                .split(';')
                .find_map(|field| field.strip_prefix(name)?.strip_prefix('='))
        };
        return Some((field("code")?, field("sourcepath")?));
    }
    let (place, rest) = line.split_once(": [")?;
    let (path, _line) = place.rsplit_once(':')?;
    Some((rest.split_once(']')?.0, path))
}

impl Captured {
    pub(crate) fn counted(&self, files: usize) -> Tally {
        let found: Vec<(&str, &str)> = self.stdout.lines().filter_map(code_and_path).collect();
        let changed = found
            .iter()
            .filter(|(code, _)| *code == "unformatted")
            .count();
        let failed: std::collections::BTreeSet<&str> = found
            .iter()
            .filter(|(code, _)| *code != "unformatted")
            .map(|(_, path)| *path)
            .collect();
        Tally {
            changed,
            unchanged: files.saturating_sub(changed + failed.len().max(1)),
        }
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
    let code = run();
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
    use super::{Tally, code_and_path, summary};

    #[test]
    fn reads_the_formats_without_a_summary() {
        assert_eq!(
            code_and_path("lib/a.py:1: [unformatted] File would be reformatted"),
            Some(("unformatted", "lib/a.py"))
        );
        assert_eq!(
            code_and_path(
                "##vso[task.logissue type=error;sourcepath=/p/b.py;linenumber=2;columnnumber=1;code=invalid-syntax;]unexpected EOF"
            ),
            Some(("invalid-syntax", "/p/b.py"))
        );
        assert_eq!(code_and_path("a line: of [text]"), None);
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

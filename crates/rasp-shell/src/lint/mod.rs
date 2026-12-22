mod checks;
mod context;
mod directive;
mod flow;
mod reader;
mod shell;
mod tree;
mod words;

use std::path::Path;

use crate::ast::File;
use crate::error::ParseError;
use crate::parser::{self, Lang};
use flow::Flow;
use reader::End;
use shell::{Shebang, Shell};
use tree::{Id, Tree};

const DEEP_STACK: usize = 1 << 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
    Info,
    Style,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub code: u16,
    pub severity: Severity,
    pub line: usize,
    pub column: usize,
    pub end_line: usize,
    pub end_column: usize,
    pub message: String,
}

struct Raw {
    code: u16,
    severity: Severity,
    start: usize,
    stop: usize,
    message: String,
}

struct Lint<'t, 'a> {
    tree: &'t Tree<'a>,
    flow: &'t Flow<'a>,
    shell: Shell,
    found: Vec<Raw>,
}

impl Lint<'_, '_> {
    fn at(&mut self, code: u16, severity: Severity, id: Id, message: impl Into<String>) {
        let span = self.tree.span(id);
        self.span(code, severity, span, message);
    }

    fn span(
        &mut self,
        code: u16,
        severity: Severity,
        (start, stop): (usize, usize),
        message: impl Into<String>,
    ) {
        self.found.push(Raw {
            code,
            severity,
            start,
            stop,
            message: message.into(),
        });
    }
}

pub fn lint(path: &Path, text: &str) -> Result<Vec<Finding>, String> {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(DEEP_STACK)
            .spawn_scoped(scope, || run(path, text))
            .map_err(|error| error.to_string())?
            .join()
            .map_err(|_| "the shell linter panicked".to_owned())
    })
}

struct Header {
    shell: Option<Shell>,
    found: Option<Raw>,
    stop: bool,
}

fn header(shebang: Option<&str>) -> Header {
    let report = |code, stop, message: &str| {
        Some(Raw {
            code,
            severity: Severity::Error,
            start: 0,
            stop,
            message: message.to_owned(),
        })
    };
    let mut header = Header {
        shell: None,
        found: None,
        stop: false,
    };
    let Some(rest) = shebang else {
        header.found = report(
            2148,
            0,
            "No shell is named. Add a first line such as `#!/bin/sh` or a `shell` directive.",
        );
        return header;
    };
    match shell::shebang(rest) {
        Shebang::Missing => {
            header.found = report(2148, rest.len() + 2, "The first line names no shell.");
        }
        Shebang::Unsupported => {
            header.found = report(
                1071,
                0,
                "Only sh, bash, dash, ksh and BusyBox sh scripts are checked.",
            );
            header.stop = true;
        }
        Shebang::Unknown => {
            header.found = report(
                1008,
                0,
                "The first line names a program that is not a known shell. Add a `shell` directive to name the dialect.",
            );
        }
        Shebang::Known(shell) => header.shell = Some(shell),
    }
    header
}

fn run(path: &Path, text: &str) -> Vec<Finding> {
    let reading = reader::read(text);
    let header = header(reading.shebang.as_deref());
    let named = reading
        .directives
        .shell
        .or(header.shell)
        .or_else(|| Shell::from_path(path).filter(|_| reading.shebang.is_none()));
    if header.stop && named.is_none() {
        let tree = Tree::new(text, &File::default()).position(0);
        return header
            .found
            .into_iter()
            .map(|raw| place(raw, tree, tree))
            .collect();
    }
    let lang = if path
        .extension()
        .is_some_and(|extension| extension == "bats")
        || text
            .lines()
            .next()
            .is_some_and(|line| line.starts_with("#!") && line.contains("bats"))
    {
        Lang::Bats
    } else {
        Lang::Bash
    };
    let readable = match reading.end {
        End::Whole => text,
        End::Stopped(at) => text.get(..at).unwrap_or(text),
        End::Broken => "",
    };
    let file = parse(readable, lang, header.shell, &reading.repairs.negations()).or_else(|_| {
        let repaired = reading.repairs.apply(readable);
        parse(&repaired, lang, header.shell, &reading.repairs.plain())
    });
    let checked = reading.end != End::Broken && file.is_ok();
    let file = file.unwrap_or_default();
    let mut tree = Tree::new(text, &file);
    if !checked {
        tree = tree.with_backquotes(&reading.backquotes);
    }
    let directives = reading.directives;
    let mut found = reading.notes;
    if named.is_none() {
        found.extend(header.found);
    }
    if checked {
        let flow = flow::analyse(&tree, lang == Lang::Bats);
        let mut lint = Lint {
            tree: &tree,
            flow: &flow,
            shell: named.unwrap_or(Shell::Bash),
            found,
        };
        checks::run(&mut lint);
        found = lint.found;
    }
    let mut found: Vec<Finding> = found
        .into_iter()
        .filter(|raw| !directives.disables(raw.code, raw.start))
        .map(|raw| {
            let (start, stop) = (tree.position(raw.start), tree.position(raw.stop));
            place(raw, start, stop)
        })
        .collect();
    found.sort_by_key(|found| (found.line, found.column, found.code));
    found.dedup();
    found
}

fn parse(
    text: &str,
    lang: Lang,
    shell: Option<Shell>,
    plain: &[usize],
) -> Result<File, ParseError> {
    parser::parse_plain(text, lang, parser::MAX_NESTING, plain).or_else(|error| {
        if shell == Some(Shell::Ksh) {
            parser::parse_plain(text, Lang::Mksh, parser::MAX_NESTING, plain)
        } else {
            Err(error)
        }
    })
}

fn place(raw: Raw, start: (usize, usize), stop: (usize, usize)) -> Finding {
    Finding {
        code: raw.code,
        severity: raw.severity,
        line: start.0,
        column: start.1,
        end_line: stop.0,
        end_column: stop.1,
        message: raw.message,
    }
}

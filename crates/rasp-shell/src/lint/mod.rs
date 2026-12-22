mod checks;
mod context;
mod directive;
mod flow;
mod shell;
mod tree;
mod words;

use std::path::Path;

use crate::parser::{self, Lang};
use flow::Flow;
use shell::{Program, Shell};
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
            .unwrap_or_else(|_| Err("the shell linter panicked".to_owned()))
    })
}

#[derive(Default)]
struct Header {
    shell: Option<Shell>,
    found: Vec<Raw>,
    foreign: bool,
    stop: usize,
}

impl Header {
    fn report(&mut self, code: u16, span: (usize, usize), message: &str) {
        self.found.push(Raw {
            code,
            severity: Severity::Error,
            start: span.0,
            stop: span.1,
            message: message.to_owned(),
        });
    }
}

fn header(text: &str) -> Header {
    let mut header = Header::default();
    let Some(shebang) = shell::find(text) else {
        return header;
    };
    let span = (shebang.start, shebang.stop);
    header.stop = shebang.stop;
    let named = shell::header_comments(text, shebang.stop)
        .filter_map(directive::body)
        .any(|body| directive::keys(body).any(|(key, _)| key == "shell"));
    match shell::program(shebang.line) {
        Program::Missing => return header,
        Program::Known(shell) => header.shell = Some(shell),
        Program::Unsupported if !named => {
            header.report(
                1071,
                (0, 0),
                "Only sh, bash, dash, ksh and BusyBox sh scripts are checked.",
            );
            header.foreign = true;
        }
        Program::Unknown if !named => header.report(
            1008,
            (0, 0),
            "The first line names a program that is not a known shell. Add a `shell` directive to name the dialect.",
        ),
        _ => {}
    }
    checks::shebang(&mut header, shebang.line, span, named);
    header
}

fn run(path: &Path, text: &str) -> Result<Vec<Finding>, String> {
    let header = header(text);
    if header.foreign {
        let empty = crate::ast::File::default();
        let tree = Tree::new(text, &empty);
        let hidden = shell::header_comments(text, header.stop)
            .filter_map(directive::body)
            .any(|body| directive::disables(body, 1071));
        return Ok(header
            .found
            .into_iter()
            .filter(|raw| raw.code != 1071 || !hidden)
            .map(|raw| {
                let (start, stop) = (tree.position(raw.start), tree.position(raw.stop));
                place(raw, start, stop)
            })
            .collect());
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
    let file = parser::parse(text, lang, parser::MAX_NESTING)
        .or_else(|error| {
            if header.shell == Some(Shell::Ksh) {
                parser::parse(text, Lang::Mksh, parser::MAX_NESTING)
            } else {
                Err(error)
            }
        })
        .map_err(|error| error.to_string())?;
    let tree = Tree::new(text, &file);
    let flow = flow::analyse(&tree, lang == Lang::Bats);
    let directives = directive::read(&tree, header.stop);
    let named = directives
        .shell
        .or(header.shell)
        .or_else(|| Shell::from_path(path));
    let mut lint = Lint {
        tree: &tree,
        flow: &flow,
        shell: named.unwrap_or(Shell::Bash),
        found: header.found,
    };
    if named.is_none() && !lint.found.iter().any(|raw| raw.code == 1008) {
        lint.span(
            2148,
            Severity::Error,
            (0, header.stop),
            "No shell is named. Add a first line such as `#!/bin/sh` or a `shell` directive.",
        );
    }
    checks::run(&mut lint);
    let mut found: Vec<Finding> = lint
        .found
        .into_iter()
        .filter(|raw| {
            !directives.disabled.iter().any(|off| {
                (off.from..=off.to).contains(&raw.code)
                    && (off.start..off.stop).contains(&raw.start)
            })
        })
        .map(|raw| {
            let (start, stop) = (tree.position(raw.start), tree.position(raw.stop));
            place(raw, start, stop)
        })
        .collect();
    found.sort_by_key(|found| (found.line, found.column, found.code));
    found.dedup();
    Ok(found)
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

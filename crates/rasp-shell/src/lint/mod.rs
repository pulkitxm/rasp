mod backquotes;
mod checks;
mod config;
mod context;
mod decode;
mod depth;
mod directive;
mod fix;
mod flow;
mod names;
mod options;
mod pages;
mod reader;
mod shell;
mod sourced;
mod tree;
mod vars;
mod words;

use std::borrow::Cow;
use std::cell::OnceCell;
use std::path::Path;

use crate::ast::File;
use crate::error::ParseError;
use crate::parser::{self, Lang};
use depth::Depths;
use directive::{Analysis, Directives};
use fix::Edit;
use flow::Flow;
use reader::{End, Reading};
use shell::{Named, Program, Shell};
use sourced::{Library, Shelf};
use tree::{Id, Tree, ends_with_return};

pub use config::{CONFIG_NAMES, Config, LintOptions, Source};
pub use decode::decode;
pub use fix::{Insertion, Replacement};

const REPEATED: u16 = 2213;
const EXTENDED: [u16; 5] = [2317, 2319, 2320, 2324, 2329];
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
    pub start: usize,
    pub end: usize,
    pub message: String,
    pub fix: Vec<Replacement>,
    pub in_config: bool,
}

struct Raw {
    code: u16,
    severity: Severity,
    start: usize,
    stop: usize,
    message: String,
    fix: Vec<Edit>,
}

struct Lint<'t, 'a> {
    tree: &'t Tree<'a>,
    flow: &'t Flow<'a>,
    directives: &'t Directives,
    shell: Shell,
    depths: OnceCell<Depths>,
    found: Vec<Raw>,
}

impl Lint<'_, '_> {
    fn at(&mut self, code: u16, severity: Severity, id: Id, message: impl Into<String>) {
        let (start, stop) = self.tree.span(id);
        let stop = match self.tree.node(id) {
            crate::walk::Node::Word(_) => self.tree.joined(stop),
            _ => stop,
        };
        self.span(code, severity, (start, stop), message);
    }

    fn span(
        &mut self,
        code: u16,
        severity: Severity,
        span: (usize, usize),
        message: impl Into<String>,
    ) {
        self.fixable(code, severity, span, message, Vec::new());
    }

    fn depth(&self, id: Id) -> usize {
        self.depths
            .get_or_init(|| Depths::new(self.tree, self.directives))
            .of(id)
    }

    fn fixable(
        &mut self,
        code: u16,
        severity: Severity,
        (start, stop): (usize, usize),
        message: impl Into<String>,
        fix: Vec<Edit>,
    ) {
        self.found.push(Raw {
            code,
            severity,
            start,
            stop,
            message: message.into(),
            fix,
        });
    }
}

pub fn lint(path: &Path, text: &str, options: LintOptions<'_>) -> Result<Vec<Finding>, String> {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(DEEP_STACK)
            .spawn_scoped(scope, || run(path, text, options))
            .map_err(|error| error.to_string())?
            .join()
            .map_err(|_| "the shell linter panicked".to_owned())
    })
}

#[derive(Default)]
struct Header {
    shell: Option<Shell>,
    found: Vec<Raw>,
    foreign: bool,
    ksh: bool,
}

impl Header {
    fn report(&mut self, code: u16, span: (usize, usize), message: &str) {
        self.found.push(Raw {
            code,
            severity: Severity::Error,
            start: span.0,
            stop: span.1,
            message: message.to_owned(),
            fix: Vec::new(),
        });
    }
}

const UNNAMED: &str =
    "No shell is named. Add a first line such as `#!/bin/sh` or a `shell` directive.";

fn header(path: &Path, text: &str, reading: &Reading) -> Header {
    let mut header = Header {
        shell: reading.directives.shell,
        ..Header::default()
    };
    let start = if text.starts_with('\u{feff}') { 3 } else { 0 };
    let Some(shebang) = &reading.shebang else {
        header.shell = header.shell.or_else(|| Shell::from_path(path));
        if header.shell.is_none() {
            header.report(2148, (0, 0), UNNAMED);
        }
        return header;
    };
    let span = (start, shebang.stop);
    let named = header.shell.is_some();
    match shell::program(&shebang.line) {
        Program::Known(shell) => {
            header.ksh = shell == Shell::Ksh;
            header.shell = header.shell.or(Some(shell));
        }
        _ if named => {}
        Program::Missing => {
            header.shell = Shell::from_path(path);
            if header.shell.is_none() {
                header.report(2148, (0, shebang.stop), UNNAMED);
            }
            return header;
        }
        Program::Unsupported => {
            header.report(
                1071,
                (0, 0),
                "Only sh, bash, dash, ksh and BusyBox sh scripts are checked.",
            );
            header.foreign = true;
        }
        Program::Unknown => header.report(
            1008,
            (0, 0),
            "The first line names a program that is not a known shell. Add a `shell` directive to name the dialect.",
        ),
    }
    checks::shebang(&mut header, &shebang.line, span, named);
    header
}

fn run(path: &Path, text: &str, options: LintOptions<'_>) -> Vec<Finding> {
    let wanted = options.shell.and_then(Shell::from_name);
    let mut reading = reader::read(
        text,
        options.config.and_then(|config| config.source.clone()),
        options
            .config
            .map_or_else(Vec::new, |config| config.folders.clone()),
        Named {
            wanted,
            configured: options.config.and_then(|config| config.directives.shell),
            by_path: Shell::from_path(path),
        },
    );
    let mut notes = options.config.map_or_else(Vec::new, |config| {
        reading.directives.add(&config.directives);
        config.findings(&reading.directives, reading.end == End::Broken)
    });
    if let Some(shell) = wanted {
        reading.directives.shell = Some(shell);
    }
    let mut found = script(path, text, reading, options);
    found.append(&mut notes);
    found
}

fn script(path: &Path, text: &str, mut reading: Reading, options: LintOptions<'_>) -> Vec<Finding> {
    let header = header(path, text, &reading);
    if header.foreign {
        let empty = File::default();
        let library = Library::default();
        let tree = Tree::new(text, &empty, &library);
        let read = leading_comments(text);
        let mut found = reading.notes;
        found.retain(|raw| raw.start < read);
        if found.iter().all(|raw| raw.code != 1072) {
            found.extend(header.found);
        }
        found.retain(|raw| !reading.directives.disables(raw.code, raw.start));
        return places(&tree, found);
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
    let mut shelf = Shelf::new(path, text, options, lang, header.ksh);
    if options.source.is_some() {
        shelf.link(&mut reading, 0);
    }
    let library = shelf.finish();
    reading
        .directives
        .annotated
        .extend(library.annotated.iter().copied());
    reading.directives.annotated.sort_unstable();
    reading
        .directives
        .disabled
        .extend(library.disabled.iter().copied());
    let file = read_file(text, &reading, 0, lang, header.ksh);
    let checked = reading.end != End::Broken && file.is_some();
    let file = file.unwrap_or_default();
    let mut tree = Tree::new(&library.text, &file, &library);
    if !checked {
        tree = tree.with_backquotes(&reading.backquotes);
    }
    let broken = reading.end == End::Broken;
    let mut found = reading.notes;
    found.retain(|raw| !broken || raw.code < 2000);
    found.extend(
        header
            .found
            .into_iter()
            .filter(|raw| !broken || raw.code < 2000),
    );
    let analysis = reading.directives.analysis.unwrap_or_default();
    if checked {
        let flow = if analysis == Analysis::Off {
            Flow::without_analysis(&tree)
        } else {
            flow::analyse(&tree, analysis)
        };
        let mut lint = Lint {
            tree: &tree,
            flow: &flow,
            directives: &reading.directives,
            shell: header.shell.unwrap_or(Shell::Bash),
            depths: OnceCell::new(),
            found,
        };
        checks::run(&mut lint);
        found = lint.found;
    }
    let extended = analysis != Analysis::Off;
    found.retain(|raw| {
        raw.start <= text.len()
            && (extended || !EXTENDED.contains(&raw.code))
            && !reading.directives.disables(raw.code, raw.start)
    });
    places(&tree, found)
}

fn leading_comments(text: &str) -> usize {
    text.split_inclusive('\n')
        .take_while(|line| {
            let line = line.trim();
            line.is_empty() || line.starts_with(['#', '\u{feff}'])
        })
        .map(str::len)
        .sum()
}

fn places(tree: &Tree<'_>, found: Vec<Raw>) -> Vec<Finding> {
    let mut found: Vec<Finding> = found
        .into_iter()
        .map(|raw| {
            let returns = raw.code >= 2000 && ends_with_return(tree.src, raw.start, raw.stop);
            let stop = raw.stop - usize::from(returns);
            let fix = raw
                .fix
                .iter()
                .map(|edit| edit.place(tree, returns.then_some(raw.stop)))
                .collect();
            let (start, stop) = (tree.position(raw.start), tree.position(stop));
            place(raw, start, stop, fix)
        })
        .collect();
    found.sort_by_key(|found| {
        let start = (found.line, found.column, found.severity, found.code);
        (start, found.end_line, found.end_column)
    });
    found.dedup_by(|next, found| next == found && next.code != REPEATED);
    found
}

fn read_file(text: &str, reading: &Reading, base: usize, lang: Lang, ksh: bool) -> Option<File> {
    let readable = match reading.end {
        End::Whole => text,
        End::Stopped(at) => text.get(..at).unwrap_or(text),
        End::Broken => "",
    };
    let placed = |text: Cow<'_, str>| {
        if base == 0 {
            text.into_owned()
        } else {
            ["\n".repeat(base).as_str(), &text].concat()
        }
    };
    let mut plain = reading.repairs.plain();
    for (at, _) in &mut plain {
        *at += base;
    }
    let repaired = || {
        let repaired = placed(reading.repairs.all(readable));
        let loose = |_| {
            let modes = (true, true);
            parser::parse_plain(&repaired, Lang::Bats, parser::MAX_NESTING, &plain, modes)
        };
        parse(&repaired, lang, ksh, &plain).or_else(loose).ok()
    };
    if reading.repairs.forced() {
        return repaired();
    }
    parse(&placed(reading.repairs.needed(readable)), lang, ksh, &plain)
        .ok()
        .or_else(repaired)
}

fn parse(text: &str, lang: Lang, ksh: bool, plain: &[(usize, usize)]) -> Result<File, ParseError> {
    parser::parse_plain(text, lang, parser::MAX_NESTING, plain, (true, false)).or_else(|error| {
        if ksh {
            parser::parse_plain(text, Lang::Mksh, parser::MAX_NESTING, plain, (true, false))
        } else {
            Err(error)
        }
    })
}

fn place(raw: Raw, start: (usize, usize), stop: (usize, usize), fix: Vec<Replacement>) -> Finding {
    Finding {
        code: raw.code,
        severity: raw.severity,
        line: start.0,
        column: start.1,
        end_line: stop.0,
        end_column: stop.1,
        start: raw.start,
        end: raw.stop,
        message: raw.message,
        fix,
        in_config: false,
    }
}

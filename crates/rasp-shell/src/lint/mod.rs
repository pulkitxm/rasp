mod backquotes;
mod checks;
mod config;
mod context;
mod decode;
mod depth;
mod directive;
mod ending;
mod fix;
mod flow;
mod names;
mod numbers;
mod options;
mod own_file;
mod pages;
mod reader;
mod shell;
mod sourced;
mod tree;
mod vars;
mod words;

use std::cell::OnceCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use crate::ast::File;
use crate::error::ParseError;
use crate::parser::{self, Lang};
use depth::Depths;
use directive::{Analysis, Directives, Silenced};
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
const END_QUOTE: u16 = 1079;
const STRAY_KEYWORD: u16 = 1010;
const EXTENDED: [u16; 5] = [2317, 2319, 2320, 2324, 2329];
const INLINE_NESTING: u32 = 24;
const INLINE_BYTES: usize = 32 << 10;
const STEPS_IN_A_LEVEL: u32 = 12;
const STACK: usize = 64 << 20;
const NESTING: u32 = 400;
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
    pub editable: bool,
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
    silenced: &'t Silenced,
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
    let panicked = |_| Err(Failure::Other("the shell linter panicked".to_owned()));
    let here = || run(path, text, options, INLINE_NESTING);
    let read = |stack, max_nesting| {
        std::thread::scope(|scope| {
            std::thread::Builder::new()
                .stack_size(stack)
                .spawn_scoped(scope, move || run(path, text, options, max_nesting))
                .map_err(|error| Failure::Other(error.to_string()))?
                .join()
                .unwrap_or_else(panicked)
        })
    };
    let mut outcome = if text.len() > INLINE_BYTES {
        Err(Failure::TooDeep)
    } else {
        catch_unwind(AssertUnwindSafe(here)).unwrap_or_else(panicked)
    };
    for (stack, max_nesting) in [(STACK, NESTING), (DEEP_STACK, parser::MAX_NESTING)] {
        if matches!(outcome, Err(Failure::TooDeep)) {
            outcome = read(stack, max_nesting);
        }
    }
    outcome.map_err(|failure| match failure {
        Failure::TooDeep => "nesting is too deep to check".to_owned(),
        Failure::Other(reason) => reason,
    })
}

enum Failure {
    TooDeep,
    Other(String),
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
            header.report(2148, (start, start), UNNAMED);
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

fn run(
    path: &Path,
    text: &str,
    options: LintOptions<'_>,
    max_nesting: u32,
) -> Result<Vec<Finding>, Failure> {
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
        max_nesting,
    );
    if reading.too_deep {
        return Err(Failure::TooDeep);
    }
    let mut notes = options.config.map_or_else(Vec::new, |config| {
        reading.directives.add(&config.directives);
        config.findings(&reading.directives, reading.end == End::Broken)
    });
    if let Some(shell) = wanted {
        reading.directives.shell = Some(shell);
    }
    let mut found = script(path, text, reading, options, max_nesting)?;
    found.append(&mut notes);
    Ok(found)
}

fn script(
    path: &Path,
    text: &str,
    mut reading: Reading,
    options: LintOptions<'_>,
    max_nesting: u32,
) -> Result<Vec<Finding>, Failure> {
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
        let silenced = Silenced::new(&reading.directives);
        found.retain(|raw| !silenced.covers(raw.code, raw.start));
        return Ok(places(&tree, found, 0));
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
    let mut shelf = Shelf::new(path, text, options, lang, header.ksh, max_nesting);
    if options.source.is_some() {
        shelf.link(&mut reading, 0);
    }
    if shelf.too_deep && max_nesting < parser::MAX_NESTING {
        return Err(Failure::TooDeep);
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
    let broken = reading.end == End::Broken;
    let explained = broken
        || reading
            .notes
            .iter()
            .any(|raw| raw.severity == Severity::Error || raw.code == STRAY_KEYWORD);
    let (file, checked) = match read_file(
        text,
        &reading,
        (&mut Room::default(), 0),
        (lang, header.ksh),
        max_nesting,
    ) {
        Ok(file) => (file, !broken),
        Err(error) if !broken && error.is_too_deep() => return Err(Failure::TooDeep),
        Err(_) if explained => (File::default(), false),
        Err(error) => return Err(Failure::Other(error.to_string())),
    };
    let mut tree = Tree::new(&library.text, &file, &library);
    if max_nesting == INLINE_NESTING && tree.has_let() {
        return Err(Failure::TooDeep);
    }
    if !checked {
        tree = tree.with_backquotes(&reading.backquotes);
    }
    let mut found = reading.notes;
    found.retain(|raw| !broken || raw.code < 2000);
    found.extend(
        header
            .found
            .into_iter()
            .filter(|raw| !broken || raw.code < 2000),
    );
    let silenced = Silenced::new(&reading.directives);
    let analysis = reading.directives.analysis.unwrap_or_default();
    let mut editable = 0;
    if checked {
        let flow = if analysis == Analysis::Off {
            Flow::without_analysis(&tree)
        } else {
            let last_stays = checks::last_stays(&tree, header.shell);
            flow::analyse(&tree, analysis, last_stays, max_nesting * STEPS_IN_A_LEVEL)
                .ok_or(Failure::TooDeep)?
        };
        editable = ending::editable(&tree, &flow, text.len());
        let mut lint = Lint {
            tree: &tree,
            flow: &flow,
            directives: &reading.directives,
            silenced: &silenced,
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
            && !silenced.covers(raw.code, raw.start)
    });
    Ok(places(&tree, found, editable))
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

fn places(tree: &Tree<'_>, found: Vec<Raw>, editable: usize) -> Vec<Finding> {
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
            let closes = raw.code == END_QUOTE;
            let (start, stop) = (tree.place(raw.start, closes), tree.place(stop, closes));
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
                editable: raw.stop <= editable,
            }
        })
        .collect();
    found.sort_by_key(|found| {
        let start = (found.line, found.column, found.severity, found.code);
        (start, found.end_line, found.end_column)
    });
    found.dedup_by(|next, found| next == found && next.code != REPEATED);
    found
}

#[derive(Default)]
struct Room(String);

impl Room {
    fn place(&mut self, base: usize, text: &str) {
        self.0
            .truncate(self.0.floor_char_boundary(base.saturating_sub(1)));
        let missing = base - self.0.len();
        self.0.extend(std::iter::repeat_n('\n', missing));
        self.0.push_str(text);
    }
}

fn read_file(
    text: &str,
    reading: &Reading,
    (room, base): (&mut Room, usize),
    dialect: (Lang, bool),
    max_nesting: u32,
) -> Result<File, ParseError> {
    let readable = match reading.end {
        End::Whole => text,
        End::Stopped(at) => text.get(..at).unwrap_or(text),
        End::Broken => "",
    };
    let mut plain = reading.repairs.plain();
    for (at, _) in &mut plain {
        *at += base;
    }
    if !reading.repairs.forced() {
        room.place(base, &reading.repairs.needed(readable));
        let read = parse((&room.0, base), dialect, max_nesting, &plain);
        if read.as_ref().map_or_else(ParseError::is_too_deep, |_| true) {
            return read;
        }
    }
    room.place(base, &reading.repairs.all(readable));
    let source = (room.0.as_str(), base);
    parse(source, dialect, max_nesting, &plain)
        .or_else(|_| parser::parse_plain(source, Lang::Bats, max_nesting, &plain, (true, true)))
}

fn parse(
    text: (&str, usize),
    (lang, ksh): (Lang, bool),
    max_nesting: u32,
    plain: &[(usize, usize)],
) -> Result<File, ParseError> {
    parser::parse_plain(text, lang, max_nesting, plain, (true, false)).or_else(|error| {
        if ksh {
            parser::parse_plain(text, Lang::Mksh, max_nesting, plain, (true, false))
        } else {
            Err(error)
        }
    })
}

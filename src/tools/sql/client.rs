use std::ops::Range;

use sqruff_lib_core::dialects::init::DialectKind;
use sqruff_lib_core::templaters::{
    RawFileSlice, TemplateSliceKind, TemplatedFile, TemplatedFileSlice,
};

use super::lexer::{Kind, Lexer, Syntax, is_line_command};

const POSTGRES: &[DialectKind] = &[
    DialectKind::Ansi,
    DialectKind::Postgres,
    DialectKind::Redshift,
    DialectKind::Greenplum,
    DialectKind::Materialize,
];

const PSQL: &[&str] = &[
    "!",
    "?",
    "H",
    "C",
    "T",
    "a",
    "bind",
    "c",
    "cd",
    "close",
    "conninfo",
    "connect",
    "copyright",
    "echo",
    "elif",
    "else",
    "encoding",
    "endif",
    "errverbose",
    "exit",
    "getenv",
    "h",
    "help",
    "html",
    "i",
    "if",
    "include",
    "include_relative",
    "ir",
    "l",
    "list",
    "lo_export",
    "lo_import",
    "lo_list",
    "lo_unlink",
    "o",
    "out",
    "p",
    "parse",
    "password",
    "print",
    "prompt",
    "pset",
    "q",
    "qecho",
    "quit",
    "r",
    "reset",
    "restrict",
    "s",
    "set",
    "setenv",
    "sf",
    "sv",
    "t",
    "timing",
    "unrestrict",
    "unset",
    "w",
    "warn",
    "write",
    "x",
    "z",
];

const PSQL_DESCRIBES: &[&str] = &[
    "", "A", "Ac", "Af", "Ao", "Ap", "C", "D", "F", "Fd", "Fp", "Ft", "L", "O", "P", "Pi", "Pin",
    "Pn", "Pt", "Ptn", "Rp", "Rs", "T", "X", "a", "b", "c", "config", "d", "dp", "es", "et", "eu",
    "ew", "f", "fa", "fn", "fp", "ft", "fw", "g", "l", "n", "o", "p", "rds", "rg", "u", "x", "y",
];

const PSQL_SENDS: &[&str] = &["crosstabview", "g", "gdesc", "gexec", "gset", "gx", "watch"];

const SQLITE: &[&str] = &[
    "archive",
    "auth",
    "backup",
    "bail",
    "binary",
    "cd",
    "changes",
    "check",
    "clone",
    "connection",
    "crlf",
    "crnl",
    "databases",
    "dbconfig",
    "dbinfo",
    "dbtotxt",
    "dump",
    "echo",
    "eqp",
    "excel",
    "exit",
    "expert",
    "explain",
    "filectrl",
    "fullschema",
    "headers",
    "help",
    "import",
    "imposter",
    "indexes",
    "indices",
    "intck",
    "iotrace",
    "limit",
    "lint",
    "load",
    "log",
    "mode",
    "nonce",
    "nullvalue",
    "once",
    "open",
    "output",
    "parameter",
    "print",
    "progress",
    "prompt",
    "quit",
    "read",
    "recover",
    "restore",
    "save",
    "scanstats",
    "schema",
    "separator",
    "session",
    "sha3sum",
    "shell",
    "show",
    "stats",
    "system",
    "tables",
    "testcase",
    "testctrl",
    "timeout",
    "timer",
    "trace",
    "unmodule",
    "version",
    "vfsinfo",
    "vfslist",
    "vfsname",
    "width",
    "www",
];

const SQLCMD: &[&str] = &[
    "connect",
    "ed",
    "error",
    "exit",
    "help",
    "list",
    "listvar",
    "on",
    "out",
    "perftrace",
    "quit",
    "r",
    "reset",
    "serverlist",
    "setvar",
    "xml",
];

const LINE_ENDS_OF_PSQL: &[&str] = &["echo", "qecho", "warn", "set"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Command {
    Local,
    Sends,
}

fn name_of(rest: &str) -> &str {
    let end = rest
        .char_indices()
        .find(|(at, letter)| *at > 0 && !(letter.is_ascii_alphanumeric() || *letter == '_'))
        .map_or(rest.len(), |(at, _)| at);
    rest.get(..end).unwrap_or(rest)
}

fn describes(name: &str) -> bool {
    name.strip_prefix('d').is_some_and(|what| {
        let is_known = |what| PSQL_DESCRIBES.contains(&what);
        let relations = |letter: char| "tsivmESx".contains(letter);
        is_known(what) || is_known(what.trim_end_matches(['S', 'x'])) || what.chars().all(relations)
    })
}

fn psql(rest: &str) -> Option<Command> {
    let name = name_of(rest);
    let more = rest.get(name.len()..).unwrap_or("");
    let has_another = more.contains('\\') && !LINE_ENDS_OF_PSQL.contains(&name);
    if has_another || more.contains("\\\\") {
        return None;
    }
    if PSQL_SENDS.contains(&name) {
        return Some(Command::Sends);
    }
    (describes(name) || PSQL.contains(&name)).then_some(Command::Local)
}

fn command(text: &str, dialect: DialectKind, starts_line: bool) -> Option<Command> {
    let is_of = |dialects: &[DialectKind]| dialects.contains(&dialect);
    if let Some(rest) = text.strip_prefix('\\') {
        if is_of(&[DialectKind::Mysql, DialectKind::Mariadb]) {
            return matches!(rest.trim_end(), "g" | "G").then_some(Command::Sends);
        }
        return is_of(POSTGRES).then(|| psql(rest)).flatten();
    }
    if let Some(rest) = text.strip_prefix('.') {
        let name = name_of(rest);
        let known = name.len() > 1 && SQLITE.iter().any(|command| command.starts_with(name));
        return (starts_line && known).then_some(Command::Local);
    }
    if let Some(rest) = text.strip_prefix(':') {
        let name = name_of(rest).to_ascii_lowercase();
        return SQLCMD.contains(&name.as_str()).then_some(Command::Local);
    }
    if text == "/" {
        return Some(Command::Sends);
    }
    let first = name_of(text);
    let is = |name: &str| first.eq_ignore_ascii_case(name);
    if is("go") {
        return (dialect != DialectKind::Tsql).then_some(Command::Sends);
    }
    if is("delimiter") || is("source") {
        return Some(Command::Local);
    }
    let takes_text = is("prompt") || is("remark") || is("rem");
    let hides_code = text
        .split_once(';')
        .is_some_and(|(_, after)| !takes_text && !after.trim().is_empty());
    let runs_code = is("exec") || is("execute") || hides_code;
    (dialect == DialectKind::Oracle && is_line_command(first) && !runs_code && !text.ends_with('-'))
        .then_some(Command::Local)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Block {
    Begin,
    Case,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Last {
    #[default]
    Start,
    Code,
    Edge,
    End {
        after_an_edge: bool,
    },
}

#[derive(Debug, Default)]
struct Blocks {
    is_routine: bool,
    open: Vec<Block>,
    last: Last,
    is_wrong: bool,
}

impl Blocks {
    fn take(&mut self, text: &str) {
        let is = |word: &str| text.eq_ignore_ascii_case(word);
        if self.last == Last::Start {
            self.is_routine = is("create");
        }
        let ends_a_statement = ["if", "while", "loop", "repeat"].into_iter().any(is);
        if let Last::End { .. } = self.last
            && (ends_a_statement || is("case"))
        {
            if is("case") {
                self.is_wrong |= self.open.pop() != Some(Block::Case);
            }
            self.last = Last::Code;
            return;
        }
        self.close();
        self.last = if is("begin") {
            self.open.push(Block::Begin);
            Last::Edge
        } else if is("end") {
            Last::End {
                after_an_edge: self.last == Last::Edge,
            }
        } else if text == ";" {
            Last::Edge
        } else {
            if is("case") {
                self.open.push(Block::Case);
            }
            Last::Code
        };
    }

    fn close(&mut self) {
        if let Last::End { after_an_edge } = self.last {
            self.is_wrong |= match self.open.pop() {
                Some(Block::Begin) => !after_an_edge,
                Some(Block::Case) => false,
                None => true,
            };
        }
    }

    fn are_whole(mut self) -> bool {
        self.close();
        !self.is_routine || (self.open.is_empty() && !self.is_wrong)
    }
}

struct Piece {
    source: Range<usize>,
    shown: &'static str,
}

fn pieces(text: &str, dialect: DialectKind) -> Vec<Piece> {
    let mut found = Vec::new();
    let Some(syntax) = Syntax::readings(dialect, false).into_iter().next() else {
        return found;
    };
    let mut is_open = false;
    let mut blocks = Blocks::default();
    for token in Lexer::new(text, syntax) {
        if token.kind == Kind::Comment {
            continue;
        }
        if token.kind != Kind::Raw {
            is_open = token.text != ";";
            blocks.take(token.text);
            continue;
        }
        let before = text.get(..token.start).unwrap_or("");
        let command = if token.separates {
            std::mem::take(&mut blocks)
                .are_whole()
                .then_some(Command::Sends)
        } else {
            command(
                token.text,
                dialect,
                before.is_empty() || before.ends_with('\n'),
            )
        };
        let Some(command) = command else {
            continue;
        };
        let ends = command == Command::Sends && is_open;
        let blank = [' ', '\t'];
        let start = before.trim_end_matches(blank).len();
        let end = token.start + token.text.len();
        let after = text.get(end..).unwrap_or("");
        let rest = after.trim_start_matches(blank);
        let ends_line = rest.is_empty() || rest.starts_with(['\r', '\n']);
        let end = if ends_line {
            text.len() - rest.len()
        } else {
            end
        };
        found.push(Piece {
            source: start..end,
            shown: if ends { ";" } else { "" },
        });
        is_open &= command == Command::Local;
    }
    found
}

pub(super) fn without_commands(text: &str, dialect: DialectKind) -> Option<TemplatedFile> {
    let pieces = pieces(text, dialect);
    if pieces.is_empty() {
        return None;
    }
    let mut shown = String::with_capacity(text.len());
    let (mut slices, mut raw) = (Vec::new(), Vec::new());
    let mut add = |source: Range<usize>, replaced: Option<&str>| {
        let start = shown.len();
        let part = text.get(source.clone()).unwrap_or("");
        shown.push_str(replaced.unwrap_or(part));
        let kind = match replaced {
            None => TemplateSliceKind::Literal,
            Some("") => TemplateSliceKind::Comment,
            Some(_) => TemplateSliceKind::Templated,
        };
        raw.push(RawFileSlice::new(
            part.to_owned(),
            kind,
            source.start,
            None,
            None,
        ));
        slices.push(TemplatedFileSlice::new(kind, source, start..shown.len()));
    };
    let mut at = 0;
    for piece in pieces {
        if at < piece.source.start {
            add(at..piece.source.start, None);
        }
        at = piece.source.end;
        add(piece.source, Some(piece.shown));
    }
    if at < text.len() {
        add(at..text.len(), None);
    }
    TemplatedFile::new(
        text.to_owned(),
        String::new(),
        Some(shown),
        Some(slices),
        Some(raw),
    )
    .ok()
}

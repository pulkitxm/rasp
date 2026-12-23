use std::ops::Range;

use sqruff_lib_core::dialects::init::DialectKind;
use sqruff_lib_core::templaters::{
    RawFileSlice, TemplateSliceKind, TemplatedFile, TemplatedFileSlice,
};

use super::blocks::Blocks;
use super::lexer::{Kind, Lexer, Syntax, chosen_separator, is_line_command};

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

const SQLPLUS_TEXTS: &[&str] = &[
    "prompt", "rem", "remark", "pause", "host", "ho", "ttitle", "btitle",
];

const CODE: &[&str] = &["select", "from", "where", "insert", "update", "delete"];

const SQLPLUS_OPTIONS: &[&str] = &[
    "appinfo",
    "arraysize",
    "autocommit",
    "autoprint",
    "autorecovery",
    "autotrace",
    "blockterminator",
    "cmdsep",
    "colinvisible",
    "colsep",
    "concat",
    "copycommit",
    "copytypecheck",
    "define",
    "describe",
    "echo",
    "editfile",
    "embedded",
    "errorlogging",
    "escape",
    "escchar",
    "exitcommit",
    "feedback",
    "flagger",
    "flush",
    "heading",
    "headsep",
    "history",
    "instance",
    "linesize",
    "lobof",
    "loboffset",
    "logsource",
    "long",
    "longchunksize",
    "markup",
    "newpage",
    "null",
    "numformat",
    "numwidth",
    "pagesize",
    "pause",
    "recsep",
    "recsepchar",
    "rowlimit",
    "rowprefetch",
    "securedcol",
    "serveroutput",
    "shiftinout",
    "showmode",
    "sqlblanklines",
    "sqlcase",
    "sqlcontinue",
    "sqlnumber",
    "sqlpluscompatibility",
    "sqlprefix",
    "sqlprompt",
    "sqlterminator",
    "statementcache",
    "suffix",
    "tab",
    "termout",
    "time",
    "timing",
    "trimout",
    "trimspool",
    "underline",
    "verify",
    "wrap",
    "xmloptimizationcheck",
    "xquery",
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
    (dialect == DialectKind::Oracle && is_line_command(first) && sqlplus(first, text))
        .then_some(Command::Local)
}

fn without_quoted(text: &str) -> String {
    let mut quote = None;
    let kept = text.chars().filter(|&letter| match quote {
        Some(open) => {
            if letter == open {
                quote = None;
            }
            false
        }
        None => {
            quote = matches!(letter, '\'' | '"').then_some(letter);
            quote.is_none()
        }
    });
    kept.collect()
}

fn sqlplus(name: &str, text: &str) -> bool {
    let is_one_of = |names: &[&str]| names.iter().any(|known| name.eq_ignore_ascii_case(known));
    if is_one_of(SQLPLUS_TEXTS) {
        return !text.ends_with('-');
    }
    let is_code = |word: &str| CODE.iter().any(|code| word.eq_ignore_ascii_case(code));
    let bare = without_quoted(text);
    let hides_code = (bare.contains('(') && !is_one_of(&["var", "variable"]))
        || bare.split_whitespace().any(is_code)
        || bare
            .split_once(';')
            .is_some_and(|(_, after)| !after.trim().is_empty());
    if hides_code || is_one_of(&["exec", "execute"]) || text.ends_with('-') {
        return false;
    }
    let mut words = text.split(|letter: char| !letter.is_ascii_alphanumeric());
    let argument = words.nth(1).unwrap_or("").to_ascii_lowercase();
    if is_one_of(&["set"]) {
        let is_known = |option: &&str| option.starts_with(&argument);
        let value = bare.split_whitespace().nth(2).unwrap_or("");
        return argument.len() > 2
            && !value.starts_with('=')
            && SQLPLUS_OPTIONS.iter().any(is_known);
    }
    !(is_one_of(&["start"]) && argument == "with")
}

struct Piece {
    source: Range<usize>,
    shown: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Buffer {
    #[default]
    Statement,
    Create,
    Block,
}

impl Buffer {
    fn take(&mut self, word: &str, starts_a_statement: bool) {
        let is_one_of = |words: &[&str]| words.iter().any(|other| word.eq_ignore_ascii_case(other));
        *self = match self {
            Self::Block => Self::Block,
            _ if starts_a_statement && is_one_of(&["begin", "declare"]) => Self::Block,
            _ if starts_a_statement && is_one_of(&["create"]) => Self::Create,
            Self::Create if is_one_of(&["or", "replace", "editionable", "noneditionable"]) => {
                Self::Create
            }
            Self::Create if is_one_of(&["procedure", "function", "package", "trigger", "type"]) => {
                Self::Block
            }
            Self::Statement | Self::Create => Self::Statement,
        };
    }
}

fn pieces(text: &str, dialect: DialectKind) -> (Vec<Piece>, Blocks) {
    let mut found = Vec::new();
    let Some(syntax) = Syntax::readings(dialect, false).into_iter().next() else {
        return (found, Blocks::default());
    };
    let mut is_open = false;
    let mut blocks = Blocks::default();
    let mut buffer = Buffer::default();
    for token in Lexer::new(text, syntax) {
        if token.kind == Kind::Comment {
            continue;
        }
        if token.kind != Kind::Raw {
            if dialect == DialectKind::Oracle {
                buffer.take(token.text, !is_open);
            }
            is_open = token.text != ";";
            blocks.take(&token);
            continue;
        }
        if token.text == "/" {
            buffer = Buffer::default();
        } else if buffer == Buffer::Block {
            continue;
        }
        let before = text.get(..token.start).unwrap_or("");
        let separator = chosen_separator(token.text);
        if token.separates || separator.is_some() {
            blocks.finish(token.start);
        }
        if let Some(separator) = separator {
            blocks.is_on = separator != ";";
        }
        if blocks.is_on && hides_a_routine(token.text) {
            let problem = "hides a routine from sqruff in a comment that MySQL runs";
            let found = Some((token.start, problem.to_owned()));
            blocks.problem = blocks.problem.take().or(found);
        }
        let command = if token.separates {
            Some(Command::Sends)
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
    blocks.finish(text.len());
    (found, blocks)
}

fn hides_a_routine(text: &str) -> bool {
    let is_routine = |word: &str| {
        super::blocks::ROUTINES
            .iter()
            .any(|routine| word.eq_ignore_ascii_case(routine))
    };
    (text.starts_with("/*!") || text.starts_with("/*M!"))
        && !text
            .split_whitespace()
            .any(|word| word.eq_ignore_ascii_case("drop"))
        && text.split_whitespace().any(is_routine)
}

#[derive(Default)]
pub(super) struct Script {
    pub(super) file: Option<TemplatedFile>,
    pub(super) routines: Vec<Range<usize>>,
    pub(super) problem: Option<String>,
}

pub(super) fn without_commands(text: &str, dialect: DialectKind) -> Script {
    let (pieces, blocks) = pieces(text, dialect);
    if pieces.is_empty() {
        return Script::default();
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
    let problem = blocks.problem.map(|(start, problem)| {
        let before = text.as_bytes().get(..start).unwrap_or_default();
        let line = memchr::memchr_iter(b'\n', before).count() + 1;
        format!("{problem} at line {line}")
    });
    Script {
        file: TemplatedFile::new(
            text.to_owned(),
            String::new(),
            Some(shown),
            Some(slices),
            Some(raw),
        )
        .ok(),
        routines: blocks.routines,
        problem,
    }
}

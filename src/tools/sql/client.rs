use std::ops::Range;

use sqruff_lib_core::dialects::init::DialectKind;
use sqruff_lib_core::templaters::{
    RawFileSlice, TemplateSliceKind, TemplatedFile, TemplatedFileSlice,
};

use super::blocks::{Blocks, OBJECTS, ROUTINES};
use super::lexer::{Kind, Lexer, Syntax, chosen_separator, is_line_command};
use super::plsql::Plsql;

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

const COLUMN_OPTIONS: &[&str] = &[
    "alias",
    "clear",
    "entmap",
    "fold_after",
    "fold_before",
    "format",
    "heading",
    "justify",
    "like",
    "newline",
    "new_value",
    "noprint",
    "null",
    "off",
    "old_value",
    "on",
    "print",
    "truncated",
    "word_wrapped",
    "wrapped",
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

pub(super) fn chooses_a_sign(text: &str, dialect: DialectKind) -> bool {
    matches!(dialect, DialectKind::Mysql | DialectKind::Mariadb)
        && text.lines().any(|line| {
            let separator = chosen_separator(line);
            separator.is_some_and(|separator| matches!(separator, "//" | "$$"))
        })
}

pub(super) fn owner(line: &str) -> Option<DialectKind> {
    if let Some(rest) = line.strip_prefix('\\') {
        return psql(rest).map(|_| DialectKind::Postgres);
    }
    let name = name_of(line.strip_prefix('.')?);
    SQLITE.contains(&name).then_some(DialectKind::Sqlite)
}

fn without_quoted(text: &str) -> String {
    let mut quote = None;
    let mut kept = String::with_capacity(text.len());
    for letter in text.chars() {
        if quote.is_some() {
            quote = quote.filter(|open| *open != letter);
        } else if matches!(letter, '\'' | '"' | '`') {
            quote = Some(letter);
            kept.push('_');
        } else {
            kept.push(letter);
        }
    }
    kept
}

pub(super) fn sqlplus(name: &str, text: &str) -> bool {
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
    let words: Vec<_> = bare
        .split_whitespace()
        .map(str::to_ascii_lowercase)
        .collect();
    let word = |at: usize| words.get(at).map_or("", |word| word.trim_end_matches(';'));
    let argument = word(1);
    if is_one_of(&["set"]) {
        let assigned = words.iter().position(|word| word.starts_with('='));
        let is_assigned = assigned.is_some_and(|at| at + 1 < words.len());
        let is_known = |option: &&str| option.starts_with(argument);
        return argument.len() > 2 && !is_assigned && SQLPLUS_OPTIONS.iter().any(is_known);
    }
    if is_one_of(&["col", "column"]) && !word(2).is_empty() {
        let is_known = |option: &&str| option.starts_with(word(2));
        return word(2).len() > 1 && COLUMN_OPTIONS.iter().any(is_known);
    }
    !(is_one_of(&["start"]) && argument == "with"
        || is_one_of(&["conn", "connect"]) && argument == "by")
}

struct Piece {
    source: Range<usize>,
    shown: &'static str,
}

fn pieces(text: &str, dialect: DialectKind) -> (Vec<Piece>, Blocks) {
    let mut found = Vec::new();
    let Some(syntax) = Syntax::readings(dialect, false).into_iter().next() else {
        return (found, Blocks::default());
    };
    let mut is_open = false;
    let mut code_end = 0;
    let mut before_commands = 0;
    let mut blocks = Blocks::default();
    let mut plsql = Plsql::default();
    for token in Lexer::new(text, syntax) {
        if token.kind == Kind::Comment {
            continue;
        }
        if token.kind != Kind::Raw {
            if dialect == DialectKind::Oracle {
                plsql.take(&token, !is_open);
            }
            is_open = token.text != ";";
            code_end = token.start + token.text.len();
            before_commands = found.len();
            blocks.take(&token);
            continue;
        }
        if token.text == "/" {
            let problem = "has a block without its END in front of the `/`, which starts";
            let found = plsql.finish().map(|start| (start, problem.to_owned()));
            blocks.problem = blocks.problem.take().or(found);
        } else if plsql.is_in_a_block() {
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
        let gap = before.get(code_end..).unwrap_or("");
        let ends_far_away = ends && gap.contains('\n');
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
        if ends_far_away {
            let end_of_the_statement = Piece {
                source: code_end..code_end,
                shown: ";",
            };
            found.insert(before_commands, end_of_the_statement);
        }
        found.push(Piece {
            source: start..end,
            shown: if ends && !ends_far_away { ";" } else { "" },
        });
        is_open &= command == Command::Local;
    }
    blocks.finish(text.len());
    (found, blocks)
}

fn hides_a_routine(text: &str) -> bool {
    let Some(code) = text
        .strip_prefix("/*!")
        .or_else(|| text.strip_prefix("/*M!"))
    else {
        return false;
    };
    let code = code.trim_start_matches(|letter: char| letter.is_ascii_digit());
    without_quoted(code).split(';').any(defines_a_routine)
}

fn defines_a_routine(code: &str) -> bool {
    let is_definer = |word: &&str| {
        let start = word.get(.."definer".len());
        start.is_some_and(|start| start.eq_ignore_ascii_case("definer"))
    };
    let first = code.split_whitespace().next().unwrap_or("");
    let has_a_definer = is_definer(&first);
    let words: Vec<_> = code
        .split_whitespace()
        .filter(|word| !is_definer(word))
        .flat_map(|part| part.split(|letter: char| !(letter.is_alphanumeric() || letter == '_')))
        .filter(|word| !word.is_empty())
        .collect();
    let is_in =
        |names: &[&str], word: &str| names.iter().any(|name| word.eq_ignore_ascii_case(name));
    let first = words.first().copied().unwrap_or("");
    let creates = has_a_definer
        || is_in(ROUTINES, first)
        || is_in(&["create"], first)
        || (is_in(&["alter"], first) && words.iter().any(|word| is_in(&["do"], word)));
    let object = words
        .iter()
        .find(|word| is_in(ROUTINES, word) || is_in(OBJECTS, word));
    creates && object.is_some_and(|word| is_in(ROUTINES, word))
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

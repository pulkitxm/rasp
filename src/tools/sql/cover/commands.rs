use std::ops::Range;

use sqruff_lib_core::dialects::init::DialectKind;

use super::super::lexer::{self, Kind, Token};
use super::{Cover, Covers, first_word, span, tokens};

const COMMAND: &str = "--";
const COMMAND_THAT_SENDS: &str = ";--";
const SENDS: &[&str] = &[
    "\\g",
    "\\G",
    "\\gexec",
    "\\gset",
    "\\gx",
    "\\gdesc",
    "\\crosstabview",
    "\\watch",
];

const PSQL: &[&str] = &[
    "a",
    "bind",
    "bind_named",
    "c",
    "C",
    "cd",
    "close_prepared",
    "connect",
    "conninfo",
    "copy",
    "copyright",
    "crosstabview",
    "e",
    "echo",
    "edit",
    "ef",
    "elif",
    "else",
    "encoding",
    "endif",
    "endpipeline",
    "errverbose",
    "ev",
    "f",
    "flush",
    "flushrequest",
    "g",
    "gdesc",
    "getenv",
    "getresults",
    "gexec",
    "gset",
    "gx",
    "h",
    "H",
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
    "sendpipeline",
    "set",
    "setenv",
    "sf",
    "startpipeline",
    "sv",
    "sync",
    "syncpipeline",
    "t",
    "T",
    "timing",
    "unrestrict",
    "unset",
    "w",
    "warn",
    "watch",
    "write",
    "x",
    "z",
];
const PSQL_LISTS: &[&str] = &[
    "a", "A", "Ac", "Af", "Ao", "Ap", "b", "c", "C", "config", "d", "D", "dp", "e", "E", "es",
    "et", "eu", "ew", "F", "Fd", "Fp", "Ft", "g", "l", "L", "n", "o", "O", "p", "rds", "rg", "Rp",
    "Rs", "T", "u", "v", "x", "X", "y",
];
const DOT_COMMANDS: &str = " .archive .ar .auth .backup .bail .binary .cd .changes .check .clone \
    .columns .connection .constant .constantcolor .cont .crlf .crnl .databases .dbconfig .dbinfo \
    .dbtotxt .decimal_sep .display_colors .dump .echo .edit .eqp .excel .exit .expert .explain \
    .filectrl .fullschema .headers .help .highlight .highlight_colors .highlight_errors \
    .highlight_results .import .imposter .indexes .indices .intck .iotrace .keyword \
    .keywordcolor .large_number_rendering .last .limit .lint .load .log .maxrows .maxwidth .mode \
    .multiline .nonce .nullvalue .once .open .output .pager .parameter .print .progress .prompt \
    .quit .read .recover .render_completion .render_errors .restore .rows .safe_mode .save \
    .scanstats .schema .selftest .separator .session .sha3sum .shell .show .singleline \
    .startup_text .stats .system .tables .testcase .testctrl .thousand_sep .timeout .timer .trace \
    .ui_command .unmodule .version .vfsinfo .vfslist .vfsname .width .www ";

fn is_known(command: &str, dialect: DialectKind) -> bool {
    let mut words = command.split_whitespace();
    let first = words.next().unwrap_or_default();
    match dialect {
        DialectKind::Sqlite | DialectKind::Duckdb if first.starts_with('.') => {
            DOT_COMMANDS.contains(&[" ", first].concat())
        }
        DialectKind::Oracle => {
            let first = first.to_ascii_lowercase();
            let second = words.next().unwrap_or_default().to_ascii_lowercase();
            match first.as_str() {
                "connect" => second != "by",
                "start" => second != "with",
                "set" | "show" => {
                    second != "=" && !words.any(|word| matches!(word, "=" | "from" | "FROM"))
                }
                _ => true,
            }
        }
        _ if command.starts_with('\\') => {
            let name = first.trim_start_matches('\\');
            let of_mysql = || {
                let mut letters = name.chars();
                letters.next().is_some_and(|letter| {
                    matches!(letter, '.' | '!' | '?' | '#')
                        || "gGceudhnpPqrRstTCwWx".contains(letter)
                }) && (matches!(name.as_bytes().first(), Some(b'.' | b'!'))
                    || letters.next().is_none())
            };
            let of_psql = || {
                let list = name.trim_end_matches(['+', 'S', 'x']);
                let among = |kinds: &str, list: &str| list.chars().all(|kind| kinds.contains(kind));
                name.is_empty()
                    || name.starts_with(['!', '?', ';'])
                    || PSQL.contains(&name.trim_end_matches('+'))
                    || matches!(list, "l" | "z")
                    || list.strip_prefix('d').is_some_and(|list| {
                        among("imstvE", list)
                            || PSQL_LISTS.contains(&list)
                            || list
                                .strip_prefix('f')
                                .is_some_and(|list| among("anptw", list))
                            || list
                                .strip_prefix('P')
                                .is_some_and(|list| among("int", list))
                    })
            };
            match dialect {
                DialectKind::Mysql | DialectKind::Mariadb => of_mysql(),
                DialectKind::Ansi => of_mysql() || of_psql(),
                _ => of_psql(),
            }
        }
        _ => true,
    }
}

fn holds_sql(command: &str) -> bool {
    let mut words = command.split_whitespace();
    let first = words.next().unwrap_or_default();
    match first.to_ascii_lowercase().as_str() {
        "exec" | "execute" => true,
        "\\copy" => words.next().is_some_and(|word| word.starts_with('(')),
        _ => false,
    }
}

const fn has_backslash_commands(dialect: DialectKind) -> bool {
    use DialectKind as Kind;
    matches!(
        dialect,
        Kind::Ansi
            | Kind::Postgres
            | Kind::Redshift
            | Kind::Greenplum
            | Kind::Materialize
            | Kind::Vertica
            | Kind::Mysql
            | Kind::Mariadb
    )
}

fn before<'a>(text: &'a str, token: &Token<'_>) -> &'a str {
    let head = text.get(..token.start).unwrap_or_default();
    let start = head.rfind('\n').map_or(0, |found| found + 1);
    head.get(start..).unwrap_or_default()
}

fn is_command(text: &str, token: &Token<'_>, dialect: DialectKind) -> bool {
    if token.kind != Kind::Raw || token.text.contains('\n') || token.text.starts_with("/*") {
        return false;
    }
    if token.text.starts_with('\\') {
        let after_code = !before(text, token).trim().is_empty();
        let sends = SENDS.contains(&first_word(token.text));
        let only_there = match dialect {
            DialectKind::Ansi => after_code,
            DialectKind::Mysql | DialectKind::Mariadb => after_code && !sends,
            _ => false,
        };
        if only_there || !has_backslash_commands(dialect) {
            return false;
        }
    }
    if !is_known(token.text, dialect) {
        return false;
    }
    let is_batch = first_word(token.text).eq_ignore_ascii_case("go");
    if dialect == DialectKind::Tsql && is_batch {
        return false;
    }
    let after = text
        .get(token.start + token.text.len()..)
        .unwrap_or_default();
    let rest = after.split('\n').next().unwrap_or_default().trim_start();
    rest.is_empty() || rest.starts_with("--")
}

const fn has_delimiters(dialect: DialectKind) -> bool {
    matches!(dialect, DialectKind::Mysql | DialectKind::Mariadb)
}

pub(super) fn delimiter<'a>(command: &Token<'a>, dialect: DialectKind) -> Option<&'a str> {
    if command.kind != Kind::Raw || !has_delimiters(dialect) {
        return None;
    }
    lexer::delimiter(command.text)
}

pub(in super::super) fn sets_a_delimiter(text: &str, dialect: DialectKind) -> bool {
    has_delimiters(dialect)
        && text.lines().any(|line| {
            let word = line.trim_start().get(.."delimiter".len());
            word.is_some_and(|word| word.eq_ignore_ascii_case("delimiter"))
        })
}

pub(super) fn end_mark(token: &Token<'_>, text: &str, mark: &str) -> Option<Range<usize>> {
    let start = match token.kind {
        Kind::Raw | Kind::Comment => return None,
        _ if text.get(token.start..)?.starts_with(mark) => token.start,
        Kind::Word => token.start + token.text.find(mark)?,
        _ => return None,
    };
    Some(start..start + mark.len())
}

pub(super) fn cover(text: &str, tokens: &[Token<'_>], dialect: DialectKind, covers: &mut Covers) {
    let mut open = false;
    let mut mark = None;
    let mut rows_follow = false;
    for token in tokens {
        if std::mem::take(&mut rows_follow) && token.kind == Kind::Raw {
            hide_rows(token, covers);
            continue;
        }
        if token.kind != Kind::Raw && mark == Some(token.text) {
            covers.add(if open {
                Cover::new(span(token), ";")
            } else {
                Cover::hiding(span(token), text)
            });
            open = false;
            continue;
        }
        if !is_command(text, token, dialect) {
            open = token.text != ";" && token.kind != Kind::Raw;
            continue;
        }
        if let Some(next) = delimiter(token, dialect) {
            mark = Some(next).filter(|next| *next != ";");
        }
        let word = first_word(token.text);
        let sends = SENDS.contains(&word) || word.eq_ignore_ascii_case("go") || token.text == "/";
        let shown = if open && sends {
            COMMAND_THAT_SENDS
        } else {
            COMMAND
        };
        covers.add(Cover::new(span(token), shown));
        rows_follow = token.text.starts_with('\\') && lexer::copies_rows(token.text);
        if holds_sql(token.text) {
            covers.unjudged.push(span(token));
        }
        open &= token.text.starts_with('\\') && !sends && word != "\\r";
    }
}

fn hide_rows(rows: &Token<'_>, covers: &mut Covers) {
    let first = rows.text.find('\n').map_or(0, |line| line + 1);
    covers.add(Cover::new(
        rows.start + first..rows.start + rows.text.len(),
        COMMAND,
    ));
}

fn command_lines(text: &str, dialect: DialectKind) -> Vec<(Option<&str>, &str)> {
    tokens(text, dialect)
        .iter()
        .filter(|token| is_command(text, token, dialect))
        .map(|token| {
            let indent = before(text, token);
            (indent.trim().is_empty().then_some(indent), token.text)
        })
        .collect()
}

pub(in super::super) fn lost_command(
    before: &str,
    after: &str,
    dialect: DialectKind,
    keeps_indent: bool,
) -> Option<String> {
    let place = |(indent, command): (Option<&str>, &str)| {
        let indent = indent.map(|indent| if keeps_indent { indent } else { "" });
        let command = match lexer::delimiter(command) {
            Some(mark) if !keeps_indent => format!("delimiter {mark}"),
            _ => command.to_owned(),
        };
        (indent.map(str::to_owned), command)
    };
    let mut left = command_lines(after, dialect).into_iter().map(place);
    let mut lines = command_lines(before, dialect).into_iter().map(place);
    let lost = lines.find(|line| left.next().as_ref() != Some(line));
    lost.or_else(|| left.next()).map(|(_, command)| command)
}

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;

use crate::comments::{Comment, Lexed, Marks, position as find};
use crate::grammars::{
    DOCKERFILE, Dialect, FISH_SHELL, Grammar, Interpolation, MAKEFILE, MYSQL, MYSQL_COMMENTS, NIX,
    PHP, POSTGRES, POWERSHELL, Quote, RUBY, SHELL, SQL, TERRAFORM, TOML, TSQL, YAML, quote,
};
use crate::lang::Lang;

pub(crate) fn lex(text: &str, lang: Lang) -> Option<Lexed> {
    let grammar = match lang {
        Lang::Shell => return Some(shell(text)),
        Lang::Dockerfile => &DOCKERFILE,
        Lang::Makefile if text.contains(".ONESHELL") => {
            return Some(doubtful(scan(text, 0, &MAKEFILE)));
        }
        Lang::Makefile => &MAKEFILE,
        Lang::Ruby => &RUBY,
        Lang::Php => return Some(php(text)),
        Lang::PowerShell => return Some(powershell(text)),
        Lang::Terraform => &TERRAFORM,
        Lang::Nix => &NIX,
        Lang::Sql => return Some(sql(text)),
        Lang::Toml => &TOML,
        Lang::Yaml => return Some(yaml(text)),
        Lang::Text => return Some(Lexed::default()),
        _ => return None,
    };
    Some(scan(text, 0, grammar))
}

pub(crate) fn fish(path: &str, text: &str) -> Option<Lexed> {
    let name = path.as_bytes();
    let ending = name.get(name.len().checked_sub(5)?..)?;
    ending
        .eq_ignore_ascii_case(b".fish")
        .then(|| scan(text, 0, &FISH_SHELL))
}

const fn doubtful(mut found: Lexed) -> Lexed {
    found.is_doubtful = true;
    found
}

static UNSURE_POWERSHELL: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"--%|\$\{|[=+*/>!\[\].-]#").ok());

fn may_hide_a_quote_from_powershell(text: &str, start: usize, opener: &str) -> bool {
    if opener == "--%" {
        return true;
    }
    let rest = text.get(start + opener.len()..).unwrap_or("");
    let end = if opener == "${" { '}' } else { '\n' };
    let rest = rest.split([end, '\n']).next().unwrap_or("");
    rest.contains(['\'', '"'])
}

fn powershell(text: &str) -> Lexed {
    let found = scan(text, 0, &POWERSHELL);
    let is_curly = |c: char| matches!(c, '\u{2018}'..='\u{201E}');
    let mut quotes = text.match_indices(is_curly);
    let is_verbatim = UNSURE_POWERSHELL.as_ref().is_none_or(|regex| {
        regex.find_iter(text).any(|unsure| {
            may_hide_a_quote_from_powershell(text, unsure.start(), unsure.as_str())
                && found.comment_at(unsure.start()).is_none()
                && !found.in_string(unsure.start())
        })
    });
    if is_verbatim || quotes.any(|(at, _)| found.comment_at(at).is_none()) {
        return doubtful(found);
    }
    found
}

static LAST_EXIT: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?m)^exit\b[^\n]*\n").ok());

static READS_ITSELF: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r#"\b(?:sed|[ef]?grep|g?awk|cat|head|tail|cut|tr|less|more|split|csplit|tar|dd|unzip|base64|openssl|uudecode|perl|python3?|ruby)\b[^\n]*(?:\$\{?0|\$\{?BASH_SOURCE)|[<'][ \t]*"?(?:\$\{?0|\$\{?BASH_SOURCE)"#,
    )
    .ok()
});

pub(crate) fn reads_itself(text: &str) -> bool {
    READS_ITSELF
        .as_ref()
        .is_none_or(|regex| regex.is_match(text))
}

static NAMES_ITSELF: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\$\{?0|BASH_SOURCE").ok());

pub(crate) fn may_read_its_comments(text: &str) -> bool {
    let is_harmless = |line: &str| {
        ["dirname", "basename", "echo", "printf", "0##", "0%", "exec"]
            .iter()
            .any(|word| line.contains(word))
    };
    reads_itself(text)
        || NAMES_ITSELF.as_ref().is_none_or(|regex| {
            regex.is_match(text)
                && text
                    .lines()
                    .any(|line| regex.is_match(line) && !is_harmless(line))
        })
}

static UNSURE_SHELL: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\$\([ \t]*![ \t]+case\b").ok());

fn shell(text: &str) -> Lexed {
    if UNSURE_SHELL
        .as_ref()
        .is_none_or(|regex| regex.is_match(text))
    {
        return doubtful(scan(text, 0, &SHELL));
    }
    let mut found = scan(text, 0, &SHELL);
    let reads_itself = text.contains("$0") || text.contains("${0") || text.contains("BASH_SOURCE");
    let last_exit = LAST_EXIT
        .as_ref()
        .filter(|_| reads_itself)
        .and_then(|regex| regex.find_iter(text).last());
    if let Some(exit) = last_exit {
        if !found.in_string(exit.end()) {
            found.strings.push((exit.end(), text.len()));
            join(&mut found.strings);
        }
    } else if self::reads_itself(text) {
        return doubtful(found);
    }
    found
}

fn cut_off(found: &mut Lexed, start: usize, end: usize) {
    if start < end && !found.in_string(start) {
        found.comments.retain(|comment| comment.start < start);
        found.strings.retain(|string| string.0 < start);
        found.strings.push((start, end));
    }
}

fn yaml(text: &str) -> Lexed {
    let mut scanner = Scanner::new(text, &YAML);
    scanner.skips = crate::kept_spaces::yaml_block_spans(text);
    let is_template = |line: &str| {
        let line = line.trim_start().trim_start_matches('#');
        ["{{", "{%", "{#", "<%"]
            .iter()
            .any(|mark| line.starts_with(mark))
    };
    let is_doubtful = !scanner.skips.is_empty() && text.lines().any(is_template);
    _ = scanner.code(0, None);
    let mut found = scanner.finish();
    found.is_doubtful |= is_doubtful;
    let spans_lines = |&(start, end): &(usize, usize)| {
        text.get(start..end)
            .is_none_or(|string| string.contains('\n'))
    };
    if found.strings.iter().any(spans_lines) {
        found.has_doubtful_comments = true;
    }
    found
}

static UNSURE_SQL: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r#"(?m)(?:^|[^\w'])[nN]?[qQ]'[^\w\s]|"""|/\*!(?s:[^*]|\*[^/])*\n"#).ok()
});

static FROM_STDIN: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?i)\bfrom\s+p?stdin\b").ok());

static CLIENT_LINE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?im)^[ \t]*(?:(?:rem|remark|prompt|spool|host|accept|ttitle|btitle)\b|\\[a-z!?]|\.[a-z]|//)[^\n]*",
    )
    .ok()
});

static DOUBLED_BRACKET: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r#"\]\][\w$#@]*['"]"#).ok());

fn has_an_odd_quote(line: &str) -> bool {
    b"'\""
        .iter()
        .any(|&quote| memchr::memchr_iter(quote, line.as_bytes()).count() % 2 == 1)
}

fn is_in_quotes(text: &str, found: &Lexed, at: usize) -> bool {
    found.strings.iter().any(|&(start, end)| {
        start < at && at < end && matches!(text.as_bytes().get(start), Some(b'\'' | b'"' | b'$'))
    })
}

fn misleads_a_sql_reader(text: &str, found: &Lexed) -> bool {
    UNSURE_SQL.as_ref().is_none_or(|regex| regex.is_match(text))
        || FROM_STDIN.as_ref().is_none_or(|regex| {
            regex
                .find_iter(text)
                .any(|copy| found.comment_at(copy.start()).is_none())
        })
        || CLIENT_LINE.as_ref().is_none_or(|regex| {
            regex
                .find_iter(text)
                .any(|line| has_an_odd_quote(line.as_str()))
        })
        || DOUBLED_BRACKET.as_ref().is_none_or(|regex| {
            regex
                .find_iter(text)
                .any(|bracket| !is_in_quotes(text, found, bracket.start()))
        })
}

fn sql(text: &str) -> Lexed {
    let mut found = sql_of_any_dialect(text);
    found.is_doubtful |= misleads_a_sql_reader(text, &found);
    found
}

fn sql_of_any_dialect(text: &str) -> Lexed {
    let bodies = with_bodies(text);
    let is_open = bodies.is_none();
    let mut is_lost = false;
    let mut found = bodies.unwrap_or_else(|| {
        let mut plain = Scanner::new(text, &SQL);
        _ = plain.code(0, None);
        is_lost = plain.is_unclosed;
        plain.found
    });
    let holds = |marks: &[&str]| marks.iter().any(|mark| text.contains(mark));
    for (grammar, is_used, has_comments) in [
        (&POSTGRES, is_open && holds(&["$"]), false),
        (&MYSQL, has_escaped_quote(text), true),
        (&MYSQL_COMMENTS, is_open && holds(&["#"]), false),
        (&TSQL, is_open && holds(&["["]), false),
    ] {
        if is_used {
            let mut other = Scanner::new(text, grammar);
            _ = other.code(0, None);
            found.strings.append(&mut other.found.strings);
            is_lost &= other.is_unclosed;
            if has_comments && !other.is_unclosed && escapes_quotes(text) {
                found.comments = other.found.comments;
            }
        }
    }
    join(&mut found.strings);
    found.is_doubtful |= is_lost;
    let nests = |comment: &Comment| {
        comment
            .body
            .strip_prefix("/*")
            .is_some_and(|inside| inside.contains("/*"))
    };
    if found.comments.iter().any(nests) {
        let Lexed {
            comments, strings, ..
        } = &mut found;
        let is_in_a_body = |comment: &Comment| crate::comments::is_within(strings, comment.start);
        if comments
            .iter()
            .any(|found| nests(found) && !is_in_a_body(found))
        {
            return doubtful(found);
        }
        comments.retain(|comment| !is_in_a_body(comment));
    }
    found
}

fn with_bodies(text: &str) -> Option<Lexed> {
    let sets_a_delimiter = |line: &str| {
        line.trim_start()
            .get(..9)
            .is_some_and(|word| word.eq_ignore_ascii_case("delimiter"))
    };
    if !text.contains('$') || text.lines().any(sets_a_delimiter) {
        return None;
    }
    let mut outer = Scanner::new(text, &POSTGRES);
    _ = outer.code(0, None);
    if outer.is_unclosed || outer.bodies.is_empty() {
        return None;
    }
    let mut found = outer.found;
    for (start, end) in outer.bodies {
        let body = text.get(start..end).unwrap_or("");
        let mut inner = Scanner::new(body, &SQL);
        _ = inner.code(0, None);
        found.comments.extend(inner.found.shifted(start).comments);
    }
    found.comments.sort_by_key(|comment| comment.start);
    Some(found)
}

fn has_escaped_quote(text: &str) -> bool {
    let mut bytes = text.bytes();
    while let Some(byte) = bytes.next() {
        if byte == b'\\' && matches!(bytes.next(), Some(b'\'' | b'"')) {
            return true;
        }
    }
    false
}

fn escapes_quotes(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut balance = 0_i64;
    for at in memchr::memchr_iter(b'\\', bytes) {
        if !matches!(bytes.get(at + 1), Some(b'\'' | b'"')) {
            continue;
        }
        match bytes.get(at + 2) {
            Some(next) if next.is_ascii_alphanumeric() => balance += 1,
            None | Some(b' ' | b',' | b')' | b';' | b'|' | b'\r' | b'\n') => balance -= 1,
            _ => {}
        }
    }
    balance > 0
}

static HALT: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"(?i)__halt_compiler\b").ok());

fn php(text: &str) -> Lexed {
    let mut found = Lexed::default();
    let mut from = 0;
    while let Some(open) = find(text.as_bytes(), from, b"<?") {
        let mut scanner = Scanner::new(text, &PHP);
        from = scanner.code(open + 2, None).max(open + 2);
        found.is_doubtful |= scanner.is_unclosed;
        found.comments.append(&mut scanner.found.comments);
        found.strings.append(&mut scanner.found.strings);
    }
    let halts = HALT.iter().flat_map(|regex| regex.find_iter(text));
    let is_code = |at: usize| !found.in_string(at) && found.comment_at(at).is_none();
    let halt = halts.map(|halt| halt.end()).find(|&end| is_code(end - 1));
    if let Some(halt) = halt {
        cut_off(&mut found, halt, text.len());
    }
    join(&mut found.strings);
    found
}

pub(crate) fn is_joined(spans: &[(usize, usize)]) -> bool {
    spans.is_sorted_by(|last, next| {
        let (_, end) = *last;
        let (start, _) = *next;
        last <= next && end <= start
    })
}

pub(crate) fn join(spans: &mut Vec<(usize, usize)>) {
    spans.sort_unstable();
    spans.dedup_by(|next, last| {
        let joined = next.0 < last.1;
        if joined {
            last.1 = last.1.max(next.1);
        }
        joined
    });
}

pub(crate) fn scan(text: &str, from: usize, grammar: &Grammar) -> Lexed {
    let mut scanner = Scanner::new(text, grammar);
    _ = scanner.code(from, None);
    let mut found = scanner.finish();
    join(&mut found.strings);
    found
}

const DEEPEST: usize = 200;
const LONGEST_ARITHMETIC: usize = 1024;
const MOST_PARENTHESES: usize = 8;
const RUBY_KEYWORDS: &[&[u8]] = &[
    b"if", b"unless", b"when", b"and", b"or", b"not", b"while", b"until", b"return", b"then",
    b"else", b"elsif", b"do", b"in", b"puts", b"yield", b"begin", b"case", b"raise",
];

fn marks(grammar: &Grammar, is_inner: bool) -> Marks {
    let first = |mark: &str| mark.bytes().next();
    let special = match grammar.dialect {
        Some(Dialect::Shell) if is_inner => &b"\n<($ce"[..],
        Some(Dialect::Shell) => b"\n<($",
        Some(Dialect::Ruby) => b"\n<$=?/%",
        Some(Dialect::Php) => b"\n<?",
        Some(Dialect::Terraform) => b"\n<",
        Some(Dialect::Dollar) => b"\n<$",
        Some(Dialect::Yaml) => b"\"'",
        None => b"",
    };
    let comments = grammar.line_comments.iter().copied();
    let blocks = grammar.block_comments.iter().map(|(open, _)| *open);
    let quotes = grammar.quotes.iter().map(|quote| quote.open);
    let inner = grammar.interpolation.iter();
    Marks::new(
        comments
            .chain(blocks)
            .chain(quotes)
            .filter_map(first)
            .chain(grammar.escape)
            .chain(inner.flat_map(|inner| [inner.nests, inner.close]))
            .chain(special.iter().copied()),
    )
}

struct Scanner<'a> {
    marks: Marks,
    inner_marks: Marks,
    text: &'a str,
    bytes: &'a [u8],
    grammar: &'a Grammar,
    heredocs: Vec<Tag<'a>>,
    lines: Option<HashMap<&'a str, Vec<usize>>>,
    skips: Vec<(usize, usize)>,
    absent: HashSet<(&'a str, bool)>,
    found: Lexed,
    is_unclosed: bool,
    bodies: Vec<(usize, usize)>,
    depth: usize,
    last: Option<usize>,
    has_no_more_slashes: bool,
    name: (usize, usize),
}

struct Tag<'a> {
    name: &'a str,
    indented: bool,
    closer: Closer,
    returns: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Closer {
    Required,
    Likely,
    Optional,
}

static DOLLAR: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"^\$(?:[A-Za-z_\x{80}-\x{10FFFF}][A-Za-z0-9_\x{80}-\x{10FFFF}]*)?\$").ok()
});

static HEREDOC: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r#"^<<<?([-~]?)([ \t]*)(\\?["'`]?)([\p{L}_][\p{L}\p{N}_-]*)["'`]?"#).ok()
});

static RUBY_HEREDOC: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r#"^<<([-~]?)(?:'([^'\n]*)'|"([^"\n]*)"|`([^`\n]+)`|([\p{L}_][\p{L}\p{N}_]*))"#).ok()
});

static SHELL_HEREDOC: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r#"^<<(-?)([ \t]*)(?:'([^'\n]*)'|"([^"\n]*)"|\\?([^\s'"`\\$;&|<>()#=][^\s'"`;&|<>()]*))"#,
    )
    .ok()
});

impl<'a> Scanner<'a> {
    fn new(text: &'a str, grammar: &'a Grammar) -> Self {
        Self {
            marks: marks(grammar, false),
            inner_marks: marks(grammar, true),
            text,
            bytes: text.as_bytes(),
            grammar,
            heredocs: Vec::new(),
            lines: None,
            skips: Vec::new(),
            absent: HashSet::new(),
            found: Lexed::default(),
            is_unclosed: false,
            bodies: Vec::new(),
            depth: 0,
            last: None,
            has_no_more_slashes: false,
            name: (0, 0),
        }
    }

    fn finish(mut self) -> Lexed {
        self.found.is_doubtful |= self.is_unclosed;
        self.found
    }

    const fn lose(&mut self) -> usize {
        self.is_unclosed = true;
        self.bytes.len()
    }

    fn starts(&self, at: usize, with: &str) -> bool {
        self.bytes
            .get(at..)
            .is_some_and(|rest| rest.starts_with(with.as_bytes()))
    }

    fn code(&mut self, from: usize, until: Option<&Interpolation>) -> usize {
        let is_php = self.grammar.dialect == Some(Dialect::Php);
        let is_shell = self.grammar.dialect == Some(Dialect::Shell);
        let mut open = 0_usize;
        let mut cases = 0_usize;
        let mut i = from;
        loop {
            let marks = if until.is_some() {
                &self.inner_marks
            } else {
                &self.marks
            };
            i = marks.next(self.bytes, i, &mut self.last);
            let Some(&byte) = self.bytes.get(i) else {
                break;
            };
            if let Some(end) = self.skipped(i) {
                self.last = None;
                i = end;
                continue;
            }
            if self.grammar.escape == Some(byte) {
                let is_in_backticks = until.is_some_and(|until| until.close == b'`');
                self.found.is_doubtful |= is_in_backticks
                    && self.depth > 0
                    && [&b"\\\""[..], b"\\`", b"\\\\\""]
                        .iter()
                        .any(|escaped| self.bytes.get(i..).unwrap_or(&[]).starts_with(escaped));
                self.last = Some(i);
                i += 2;
                continue;
            }
            if is_php && self.starts(i, "?>") {
                return i + 2;
            }
            if let Some(end) = self.comment(i) {
                let start = i + usize::from(byte == b'\n');
                self.found.comments.push(Comment {
                    start,
                    end,
                    body: self.text.get(start..end).unwrap_or("").trim().to_owned(),
                });
                i = end;
                continue;
            }
            if let Some(end) = self.special(i) {
                i = end;
                self.last = end.checked_sub(1);
                continue;
            }
            if let Some(quote) = self.quote(i) {
                let before = i.checked_sub(1).and_then(|at| self.bytes.get(at));
                let is_in_a_name = quote.open == "''"
                    && before.is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_');
                if is_in_a_name {
                    self.found.is_doubtful = true;
                    i += quote.open.len();
                    continue;
                }
                i = self.string(i, quote);
                self.last = i.checked_sub(1);
                continue;
            }
            if byte == b'\n' && !self.heredocs.is_empty() {
                i = self.heredoc_bodies(i + 1);
                continue;
            }
            if byte == b'<'
                && let Some(end) = self.heredoc(i)
            {
                self.last = end.checked_sub(1);
                i = end;
                continue;
            }
            if is_shell && until.is_some() {
                if self.is_word(i, "case") && self.starts_a_command(i) {
                    cases += 1;
                } else if self.is_word(i, "esac") {
                    cases = cases.saturating_sub(1);
                }
            }
            if let Some(until) = until {
                if byte == until.nests {
                    open += 1;
                } else if byte == until.close {
                    if open == 0 && cases == 0 {
                        return i + 1;
                    }
                    open = open.saturating_sub(1);
                }
            }
            if !byte.is_ascii_whitespace() {
                self.last = Some(i);
            }
            i += 1;
        }
        if until.is_some() {
            return self.lose();
        }
        self.bytes.len()
    }

    fn skipped(&self, at: usize) -> Option<usize> {
        let after = self.skips.partition_point(|&(start, _)| start <= at);
        self.skips
            .get(after.checked_sub(1)?)
            .map(|&(_, end)| end)
            .filter(|&end| at < end)
    }

    fn starts_a_command(&self, at: usize) -> bool {
        let Some(last) = self.last else {
            return true;
        };
        let gap = self.bytes.get(last + 1..at).unwrap_or(&[]);
        let before = self.bytes.get(..=last).unwrap_or(&[]);
        let is_edge = |byte: &u8| byte.is_ascii_whitespace() || b";&|()`{".contains(byte);
        let word = before.rsplit(|byte| is_edge(byte)).next().unwrap_or(&[]);
        gap.contains(&b'\n')
            || before.last().is_some_and(|byte| b";&|()`{".contains(byte))
            || [
                &b"do"[..],
                b"then",
                b"else",
                b"if",
                b"while",
                b"until",
                b"elif",
                b"time",
                b"!",
            ]
            .contains(&word)
    }

    fn is_word(&self, at: usize, word: &str) -> bool {
        let is_edge = |at: Option<usize>| {
            at.and_then(|at| self.bytes.get(at))
                .is_none_or(|byte| byte.is_ascii_whitespace() || b";&|()`".contains(byte))
        };
        self.starts(at, word) && is_edge(at.checked_sub(1)) && is_edge(Some(at + word.len()))
    }

    fn special(&mut self, at: usize) -> Option<usize> {
        match self.grammar.dialect? {
            Dialect::Shell if self.starts(at, "$$") => Some(at + 2),
            Dialect::Shell => self
                .arithmetic(at)
                .or_else(|| self.starts(at, "${").then(|| self.expansion(at, true))),
            Dialect::Ruby => self.ruby_literal(at),
            Dialect::Dollar => self.dollar_string(at),
            Dialect::Yaml => self.yaml_string(at),
            Dialect::Php | Dialect::Terraform => None,
        }
    }

    fn arithmetic(&self, at: usize) -> Option<usize> {
        let is_deep = self
            .bytes
            .get(at.saturating_sub(MOST_PARENTHESES)..at)
            .is_some_and(|before| {
                before.len() == MOST_PARENTHESES && before.iter().all(|byte| *byte == b'(')
            });
        if is_deep || !self.starts(at, "((") {
            return None;
        }
        let body = self.bytes.get(at..)?.iter().take(LONGEST_ARITHMETIC);
        let mut open = 0_usize;
        for (index, byte) in body.enumerate() {
            match byte {
                b'(' => open += 1,
                b')' if open == 2 => {
                    return self.starts(at + index, "))").then_some(at + index + 2);
                }
                b')' => open -= 1,
                _ => {}
            }
        }
        None
    }

    fn expansion(&mut self, at: usize, is_bare: bool) -> usize {
        let mut i = at + 2;
        let is_bare = is_bare || self.takes_a_pattern(i);
        while let Some(&byte) = self.bytes.get(i) {
            i = match byte {
                b'\\' => i + 2,
                b'}' => return i + 1,
                b'"' if self.depth < DEEPEST => {
                    self.depth += 1;
                    let end = self.string(i, quote("\"", "\"").escaped_by(b'\\').interpolated());
                    self.depth -= 1;
                    end
                }
                b'\'' if is_bare => {
                    let end =
                        find(self.bytes, i + 1, b"'").map_or_else(|| self.lose(), |end| end + 1);
                    self.found.strings.push((i, end));
                    end
                }
                b'$' if self.starts(i, "${") && self.depth < DEEPEST => {
                    self.depth += 1;
                    let end = self.expansion(i, is_bare);
                    self.depth -= 1;
                    end
                }
                _ => i + 1,
            };
        }
        self.lose()
    }

    fn takes_a_pattern(&self, at: usize) -> bool {
        let rest = self.bytes.get(at..).unwrap_or(&[]);
        let is_name = |byte: &&u8| byte.is_ascii_alphanumeric() || b"_!@*?".contains(byte);
        let rest = rest.get(rest.iter().take_while(is_name).count()..);
        let rest = rest.unwrap_or(&[]);
        let index = if rest.first() == Some(&b'[') {
            memchr::memchr(
                b']',
                rest.get(..rest.len().min(LONGEST_ARITHMETIC))
                    .unwrap_or(&[]),
            )
            .map_or(0, |close| close + 1)
        } else {
            0
        };
        matches!(rest.get(index), Some(b'%' | b'#' | b'/' | b'^' | b','))
    }

    fn yaml_string(&mut self, at: usize) -> Option<usize> {
        let mark = *self.bytes.get(at)?;
        if !matches!(mark, b'"' | b'\'') || !self.starts_a_yaml_value(at) {
            return None;
        }
        if mark == b'"' {
            return Some(self.string(at, quote("\"", "\"").escaped_by(b'\\')));
        }
        let mut from = at + 1;
        let end = loop {
            let Some(close) = find(self.bytes, from, b"'") else {
                break self.lose();
            };
            if self.bytes.get(close + 1) != Some(&b'\'') {
                break close + 1;
            }
            from = close + 2;
        };
        self.found.strings.push((at, end));
        Some(end)
    }

    fn starts_a_yaml_value(&self, at: usize) -> bool {
        let Some(last) = self.last else {
            return true;
        };
        let gap = self.bytes.get(last + 1..at).unwrap_or(&[]);
        let before = self.bytes.get(..=last).unwrap_or(&[]);
        let token = || {
            let near = before.len().saturating_sub(LONGEST_ARITHMETIC);
            let near = before.get(near..).unwrap_or(&[]);
            near.rsplit(u8::is_ascii_whitespace).next().unwrap_or(&[])
        };
        match before.last() {
            _ if gap.contains(&b'\n') => true,
            Some(b'[' | b'{' | b',') => true,
            Some(b':') if gap.is_empty() => before.ends_with(b"\":") || before.ends_with(b"':"),
            Some(b':' | b'-' | b'?') => !gap.is_empty(),
            _ => matches!(token().first(), Some(b'!' | b'&')),
        }
    }

    fn is_inside_a_name(&mut self, at: usize) -> bool {
        let (known, read) = self.name;
        let (known, read) = if read <= at { (known, read) } else { (0, 0) };
        let new = self.bytes.get(read..at).unwrap_or_default();
        let ends =
            |byte: &u8| !(byte.is_ascii_alphanumeric() || b"_$".contains(byte) || !byte.is_ascii());
        let start = new
            .iter()
            .rposition(ends)
            .map_or(known, |end| read + end + 1);
        self.name = (start, at);
        let first = self.bytes.get(start..at).and_then(<[u8]>::first);
        first.is_some_and(|first| !first.is_ascii_digit() && *first != b'$')
    }

    fn dollar_string(&mut self, at: usize) -> Option<usize> {
        if self.bytes.get(at) != Some(&b'$') || self.is_inside_a_name(at) {
            return None;
        }
        let tag = DOLLAR.as_ref()?.find(self.text.get(at..)?)?.as_str();
        let start = at + tag.len();
        let close = find(self.bytes, start, tag.as_bytes());
        self.is_unclosed |= close.is_none();
        let end = close.map_or(self.bytes.len(), |close| close + tag.len());
        self.bodies.push((start, close.unwrap_or(end)));
        self.found.strings.push((at, end));
        Some(end)
    }

    fn ruby_literal(&mut self, at: usize) -> Option<usize> {
        let next = self.bytes.get(at + 1).copied();
        match self.bytes.get(at)? {
            b'$' if next.is_some_and(|byte| byte.is_ascii_punctuation()) => Some(at + 2),
            b'=' if at == 0 && self.starts(0, "=begin") => {
                let close = find(self.bytes, 0, b"\n=end");
                self.is_unclosed |= close.is_none();
                let end = close
                    .and_then(|end| find(self.bytes, end + 1, b"\n"))
                    .unwrap_or(self.bytes.len());
                self.found.comments.push(Comment {
                    start: 0,
                    end,
                    body: self.text.get(..end).unwrap_or("").trim().to_owned(),
                });
                Some(end)
            }
            b'`' if self.names_a_method(at) => Some(at + 1),
            b'?' if self.is_operand(at) => {
                let next = next.filter(|byte| !byte.is_ascii_whitespace())?;
                let is_modified =
                    next == b'\\' && matches!(self.bytes.get(at + 2), Some(b'M' | b'C' | b'c'));
                self.found.is_doubtful |= is_modified
                    && self
                        .bytes
                        .get(at + 3..(at + 9).min(self.bytes.len()))
                        .is_some_and(|rest| rest.iter().any(|byte| b"\"'`#".contains(byte)));
                self.found.is_doubtful |=
                    matches!(next, b'"' | b'\'' | b'`' | b'#') && self.follows_a_name(at);
                let width = if next == b'\\' { 3 } else { 2 };
                let is_word = self
                    .bytes
                    .get(at + width)
                    .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_');
                (!is_word && next.is_ascii()).then(|| {
                    self.found.strings.push((at, at + width));
                    at + width
                })
            }
            b'?' if matches!(next, Some(b'"' | b'\'' | b'`')) => {
                let before = at.checked_sub(1).and_then(|at| self.bytes.get(at));
                self.found.is_doubtful |= before.is_some_and(u8::is_ascii_whitespace);
                None
            }
            b'/' if !self.has_no_more_slashes && self.is_operand(at) => {
                if self.follows_a_name(at) && !self.may_be_a_regex(at) {
                    return None;
                }
                self.ruby_regex(at)
            }
            b'%' if self.is_operand(at) => self.percent_literal(at),
            _ => None,
        }
    }

    fn names_a_method(&self, at: usize) -> bool {
        let before = self.bytes.get(..at).unwrap_or(&[]);
        let is_defined = before
            .trim_ascii_end()
            .strip_suffix(b"def")
            .is_some_and(|rest| {
                before.ends_with(b" ") && rest.last().is_none_or(u8::is_ascii_whitespace)
            });
        let is_called = before.ends_with(b".") && !before.ends_with(b"..");
        let is_symbol = before.ends_with(b":") && !before.ends_with(b"::");
        is_defined || is_called || is_symbol
    }

    fn ruby_regex(&mut self, at: usize) -> Option<usize> {
        let (comments, strings) = (self.found.comments.len(), self.found.strings.len());
        let was_unclosed = self.is_unclosed;
        let end = self.string(at, quote("/", "/").escaped_by(b'\\').interpolated());
        if end < self.bytes.len() || (end > at + 1 && self.bytes.last() == Some(&b'/')) {
            return Some(end);
        }
        self.found.comments.truncate(comments);
        self.found.strings.truncate(strings);
        self.is_unclosed = was_unclosed;
        self.has_no_more_slashes = true;
        None
    }

    fn percent_literal(&mut self, at: usize) -> Option<usize> {
        let kind = *self.bytes.get(at + 1)?;
        let (open_at, delimiters) = if b"qQwWiIrsx".contains(&kind) {
            (at + 2, &b"([{<|!/^,:;-+~'\"@#$%&*."[..])
        } else {
            (at + 1, &b"([{<|!"[..])
        };
        if open_at == at + 1 && !delimiters.contains(&kind) {
            let line = self.text.get(open_at + 1..)?.lines().next()?;
            if b"#@".contains(&kind) && line.contains(char::from(kind)) {
                return self.delimited(at, open_at, b"#@", true);
            }
            self.found.is_doubtful |=
                !kind.is_ascii_alphanumeric() && kind != b'=' && line.contains(char::from(kind));
        }
        self.delimited(at, open_at, delimiters, !b"qwis".contains(&kind))
    }

    fn delimited(
        &mut self,
        at: usize,
        open_at: usize,
        delimiters: &[u8],
        interpolates: bool,
    ) -> Option<usize> {
        let open = *self
            .bytes
            .get(open_at)
            .filter(|byte| delimiters.contains(byte))?;
        let close = match open {
            b'(' => b')',
            b'[' => b']',
            b'{' => b'}',
            b'<' => b'>',
            _ => open,
        };
        let mut nested = 0_usize;
        let mut segment = at;
        let mut i = open_at + 1;
        while let Some(&byte) = self.bytes.get(i) {
            if interpolates && byte == b'#' && self.starts(i, "#{") && self.depth < DEEPEST {
                (segment, i) = self.hole(segment, i);
                continue;
            }
            if byte == b'\\' {
                i += 1;
            } else if byte == close {
                if nested == 0 {
                    break;
                }
                nested -= 1;
            } else if byte == open {
                nested += 1;
            }
            i += 1;
        }
        self.is_unclosed |= i >= self.bytes.len();
        let end = (i + 1).min(self.bytes.len());
        self.found.strings.push((segment, end));
        Some(end)
    }

    fn word_before(&self, end: usize) -> (usize, &[u8]) {
        let before = self.bytes.get(..end).unwrap_or(&[]);
        let start = before
            .iter()
            .rposition(|byte| !(byte.is_ascii_alphanumeric() || *byte == b'_' || !byte.is_ascii()))
            .map_or(0, |start| start + 1);
        (start, before.get(start..).unwrap_or(&[]))
    }

    fn follows_a_name(&self, at: usize) -> bool {
        self.last.is_some_and(|last| {
            let gap = self.bytes.get(last + 1..at).unwrap_or(&[]);
            let (_, word) = self.word_before(last + 1);
            !gap.contains(&b'\n') && !word.is_empty() && !RUBY_KEYWORDS.contains(&word)
        })
    }

    fn may_be_a_regex(&mut self, at: usize) -> bool {
        let mut quotes = [0_usize; 3];
        let mut rest = self.bytes.get(at + 1..).unwrap_or(&[]).iter();
        while let Some(&byte) = rest.next() {
            match byte {
                b'\n' => return false,
                b'\\' => _ = rest.next(),
                b'/' => {
                    self.found.is_doubtful |= quotes.iter().any(|count| count % 2 == 1);
                    return true;
                }
                b'"' => quotes[0] += 1,
                b'\'' => quotes[1] += 1,
                b'`' => quotes[2] += 1,
                _ => {}
            }
        }
        false
    }

    fn starts_a_body(&self, at: usize) -> bool {
        let (before, after) = self.bytes.split_at(at);
        let line = memchr::memrchr(b'\n', before).map_or(0, |newline| newline + 1);
        let line = before.get(line..).unwrap_or(&[]).trim_ascii();
        let parameters = line
            .strip_prefix(b"def ")
            .and_then(|rest| Some((memchr::memchr(b'(', rest)?, rest)))
            .filter(|(open, rest)| {
                let name = rest.get(..*open).unwrap_or(&[]);
                !name.iter().any(u8::is_ascii_whitespace)
            })
            .and_then(|(open, rest)| rest.get(open + 1..rest.len().checked_sub(1)?));
        let is_only_parameters = parameters
            .is_some_and(|parameters| !parameters.iter().any(|byte| b"()'\"/".contains(byte)));
        let mut rest = after.iter().skip(1).take_while(|byte| **byte != b'\n');
        let is_tight = rest
            .next()
            .is_some_and(|byte| !byte.is_ascii_whitespace() && *byte != b'=');
        is_only_parameters && is_tight && rest.any(|byte| *byte == b'/')
    }

    fn is_operand(&self, at: usize) -> bool {
        let Some(last) = self.last else {
            return true;
        };
        let gap = self.bytes.get(last + 1..at).unwrap_or(&[]);
        if gap.contains(&b'\n') {
            return true;
        }
        let Some(&previous) = self.bytes.get(last) else {
            return true;
        };
        if matches!(previous, b':' | b'.') {
            return !gap.is_empty();
        }
        if previous == b')' && !gap.is_empty() && self.bytes.get(at) == Some(&b'/') {
            return self.starts_a_body(at);
        }
        if b"(,=[!&|?{;+-*%>~^<".contains(&previous) {
            return true;
        }
        let (start, word) = self.word_before(last + 1);
        let sigil = start.checked_sub(1).and_then(|at| self.bytes.get(at));
        if word.is_empty() || matches!(sigil, Some(b'@' | b'$')) {
            return false;
        }
        if word == b"def" {
            return false;
        }
        if gap.is_empty() && self.bytes.get(at) == Some(&b'?') {
            return false;
        }
        if RUBY_KEYWORDS.contains(&word) {
            return true;
        }
        let next = self.bytes.get(at + 1).copied().unwrap_or(b' ');
        if gap.is_empty() || word.first().is_some_and(u8::is_ascii_digit) {
            return false;
        }
        let is_ternary = self.bytes.get(at) == Some(&b'?') && matches!(next, b'\'' | b'"');
        !is_ternary && !next.is_ascii_whitespace() && next != b'='
    }

    fn quote(&self, at: usize) -> Option<Quote> {
        self.grammar
            .quotes
            .iter()
            .find(|quote| self.starts(at, quote.open))
            .copied()
    }

    fn comment(&mut self, at: usize) -> Option<usize> {
        if let Some((open, close)) = self
            .grammar
            .block_comments
            .iter()
            .find(|(open, _)| self.starts(at, open))
            && (self.heredocs.is_empty() || !open.starts_with('\n'))
        {
            let body = at + open.len();
            let end = find(self.bytes, body, close.as_bytes()).map(|end| end + close.len());
            self.is_unclosed |= end.is_none();
            let end = if open.starts_with('\n') {
                end.and_then(|end| find(self.bytes, end, b"\n"))
            } else {
                end
            };
            return Some(end.unwrap_or(self.bytes.len()));
        }
        let marker = self
            .grammar
            .line_comments
            .iter()
            .find(|marker| self.starts(at, marker))?;
        let before = self.bytes.get(..at).unwrap_or(&[]);
        if self.grammar.own_line_comments
            && before
                .iter()
                .rev()
                .take_while(|byte| **byte != b'\n')
                .any(|byte| !byte.is_ascii_whitespace())
        {
            self.note_after_code(at);
            return None;
        }
        let is_in_code = |before: &&[u8]| {
            let line_end = before.len();
            let last = self.found.comments.last();
            last.is_none_or(|comment| comment.end < line_end)
        };
        let continued = before
            .strip_suffix(b"\\\n")
            .or_else(|| before.strip_suffix(b"\\\r\n"))
            .filter(|_| self.grammar.dialect == Some(Dialect::Shell))
            .filter(is_in_code);
        if continued
            .and_then(<[u8]>::last)
            .is_some_and(|byte| !byte.is_ascii_whitespace())
        {
            return None;
        }
        if *marker == "#"
            && self.grammar.dialect == Some(Dialect::Shell)
            && is_after_an_escape(before)
        {
            return None;
        }
        if *marker == "#"
            && let Some(after) = self.grammar.hash_after
            && let Some(before) = at.checked_sub(1).and_then(|at| self.bytes.get(at))
            && !before.is_ascii_whitespace()
            && !after.contains(before)
        {
            self.found.is_doubtful |=
                self.grammar.dialect == Some(Dialect::Shell) && b"()`|".contains(before);
            return None;
        }
        let line = find(self.bytes, at, b"\n").unwrap_or(self.bytes.len());
        if self.grammar.dialect != Some(Dialect::Php) {
            return Some(line);
        }
        if self.starts(at, "#[") {
            return None;
        }
        let comment = self.bytes.get(..line).unwrap_or(self.bytes);
        Some(find(comment, at, b"?>").unwrap_or(line))
    }

    fn note_after_code(&mut self, at: usize) {
        let before = at.checked_sub(1).and_then(|at| self.bytes.get(at));
        let last = self.found.after_code.last();
        if before.is_some_and(u8::is_ascii_whitespace) && last.is_none_or(|last| last.end <= at) {
            let end = find(self.bytes, at, b"\n").unwrap_or(self.bytes.len());
            self.found.after_code.push(Comment {
                start: at,
                end,
                body: self.text.get(at..end).unwrap_or("").trim().to_owned(),
            });
        }
    }

    fn hole(&mut self, segment: usize, at: usize) -> (usize, usize) {
        let grammar = self.grammar;
        let Some(inner) = grammar
            .interpolation
            .iter()
            .find(|inner| self.starts(at, inner.open))
        else {
            return (segment, at + 1);
        };
        let start = at + inner.open.len();
        self.found.strings.push((segment, start));
        self.depth += 1;
        self.last = Some(start - 1);
        let waiting = std::mem::take(&mut self.heredocs);
        let end = self.code(start, Some(inner));
        let pending = std::mem::replace(&mut self.heredocs, waiting);
        if matches!(grammar.dialect, Some(Dialect::Ruby | Dialect::Shell)) {
            self.heredocs.extend(pending);
        }
        self.depth -= 1;
        (end.saturating_sub(1), end)
    }

    fn doubles_a_dollar(&self, at: usize) -> bool {
        !matches!(self.grammar.dialect, Some(Dialect::Php | Dialect::Ruby)) && self.starts(at, "$$")
    }

    fn string(&mut self, start: usize, quote: Quote) -> usize {
        let mut segment = start;
        let mut i = start + quote.open.len();
        let close = quote.close.bytes().next().unwrap_or(b'\n');
        let mut stops = [close; 6];
        let inner = self.grammar.interpolation.iter().take(2);
        let others = [
            quote.interpolates.then_some(b'$'),
            quote.escape,
            quote.one_line.then_some(b'\n'),
            inner
                .clone()
                .next()
                .and_then(|inner| inner.open.bytes().next()),
            inner
                .clone()
                .nth(1)
                .and_then(|inner| inner.open.bytes().next()),
        ];
        for (stop, other) in stops.iter_mut().zip(others) {
            *stop = other.unwrap_or(close);
        }
        loop {
            let rest = self.bytes.get(i..).unwrap_or(&[]);
            i += rest
                .iter()
                .position(|byte| stops.contains(byte))
                .unwrap_or(rest.len());
            let Some(&byte) = self.bytes.get(i) else {
                break;
            };
            if quote.escape == Some(byte) {
                i += 2;
                continue;
            }
            if quote.open == "''"
                && ["'''", "''$", "''\\"]
                    .iter()
                    .any(|escaped| self.starts(i, escaped))
            {
                i += 3;
                continue;
            }
            if quote.interpolates && self.doubles_a_dollar(i) {
                i += 2;
                continue;
            }
            if self.starts(i, quote.close) {
                let end = i + quote.close.len();
                self.found.strings.push((segment, end));
                return end;
            }
            if quote.one_line && byte == b'\n' {
                self.found.strings.push((segment, i));
                return i;
            }
            if self.grammar.dialect == Some(Dialect::Shell)
                && quote.interpolates
                && self.starts(i, "$((")
                && let Some(end) = self.arithmetic(i + 1)
            {
                i = end;
                continue;
            }
            if self.grammar.dialect == Some(Dialect::Shell)
                && quote.interpolates
                && self.starts(i, "${")
            {
                i = self.expansion(i, false);
                continue;
            }
            if quote.interpolates && self.depth < DEEPEST {
                (segment, i) = self.hole(segment, i);
                continue;
            }
            i += 1;
        }
        self.found.strings.push((segment, self.bytes.len()));
        if !quote.one_line && quote.close != "\0" {
            self.is_unclosed = true;
        }
        self.bytes.len()
    }

    fn heredoc(&mut self, at: usize) -> Option<usize> {
        let kind = self.grammar.dialect?;
        if !self.starts(at, "<<") {
            return None;
        }
        let is_triple = self.starts(at, "<<<");
        if kind == Dialect::Dollar {
            return Some(at + 2);
        }
        if is_triple != (kind == Dialect::Php) {
            return Some(at + if is_triple { 3 } else { 2 });
        }
        if kind == Dialect::Shell {
            let end = self.shell_heredoc(at);
            let is_joined = |end: usize| {
                let next = self.bytes.get(end);
                next.is_some_and(|byte| b"'\"\\$`".contains(byte))
            };
            self.found.is_doubtful |= end.is_none_or(is_joined);
            return Some(end.unwrap_or(at + 2));
        }
        if kind == Dialect::Ruby {
            return Some(self.ruby_heredoc(at).unwrap_or(at + 2));
        }
        let found = HEREDOC
            .as_ref()
            .and_then(|regex| regex.captures(self.text.get(at..)?));
        let Some(found) = found else {
            return Some(at + 2);
        };
        let part = |group: usize| found.get(group).map_or("", |part| part.as_str());
        let is_spaced = !part(2).is_empty();
        if is_spaced && kind == Dialect::Terraform {
            return Some(at + 2);
        }
        self.heredocs.push(Tag {
            name: found.get(4).map_or("", |name| name.as_str()),
            indented: !part(1).is_empty() || matches!(kind, Dialect::Php | Dialect::Terraform),
            closer: if !part(3).is_empty() || !is_spaced {
                Closer::Required
            } else {
                Closer::Optional
            },
            returns: false,
        });
        Some(at + found.get(0).map_or(2, |all| all.len()))
    }

    fn ruby_heredoc(&mut self, at: usize) -> Option<usize> {
        let found = RUBY_HEREDOC.as_ref()?.captures(self.text.get(at..)?)?;
        self.heredocs.push(Tag {
            name: (2..=5).find_map(|group| found.get(group))?.as_str(),
            indented: found.get(1).is_some_and(|mark| !mark.is_empty()),
            closer: Closer::Optional,
            returns: false,
        });
        Some(at + found.get(0)?.len())
    }

    fn is_in_brackets(&self, at: usize) -> bool {
        let before = self.bytes.get(at.saturating_sub(LONGEST_ARITHMETIC)..at);
        before
            .unwrap_or(&[])
            .iter()
            .rev()
            .take_while(|byte| !byte.is_ascii_whitespace())
            .any(|byte| matches!(byte, b'[' | b'{'))
    }

    fn shell_heredoc(&mut self, at: usize) -> Option<usize> {
        let found = SHELL_HEREDOC.as_ref()?.captures(self.text.get(at..)?)?;
        let quoted = found.get(3).or_else(|| found.get(4));
        let name = quoted.or_else(|| found.get(5))?.as_str();
        let is_spaced = found.get(2).is_some_and(|spaces| !spaces.is_empty());
        let may_be_a_shift = name.starts_with(|c: char| c.is_ascii_digit())
            || name.contains([']', '}'])
            || self.is_in_brackets(at);
        let end = at + found.get(0)?.len();
        self.heredocs.push(Tag {
            name,
            returns: self.bytes.get(end) == Some(&b'\r'),
            indented: found.get(1).is_some_and(|dash| !dash.is_empty()),
            closer: match (quoted, may_be_a_shift, is_spaced) {
                (Some(_), ..) | (None, false, false) => Closer::Required,
                (None, false, true) => Closer::Likely,
                (None, true, _) => Closer::Optional,
            },
        });
        Some(end)
    }

    fn heredoc_bodies(&mut self, from: usize) -> usize {
        let kind = self.grammar.dialect;
        let (mut start, mut resume) = (from, from);
        for tag in std::mem::take(&mut self.heredocs) {
            match self.heredoc_end(&tag, start) {
                Some(end) => {
                    let before = self.text.get(..end).unwrap_or("");
                    self.found.is_doubtful |=
                        kind == Some(Dialect::Shell) && before.ends_with("\\\n");
                    let line = line_at(self.text, end);
                    let closing = if tag.name.is_empty() { line.len() } else { 0 };
                    self.found.strings.push((start, end + closing));
                    resume = end
                        + if kind == Some(Dialect::Php) {
                            line.find(tag.name).map_or(0, |name| name + tag.name.len())
                        } else {
                            line.trim_end_matches(['\n', '\r']).len()
                        };
                    start = end + line.len();
                }
                None if tag.closer == Closer::Required => {
                    self.found.strings.push((start, self.bytes.len()));
                    return self.lose();
                }
                None => {
                    let is_new = self.absent.insert((tag.name, tag.indented));
                    self.found.is_doubtful |= tag.closer == Closer::Likely
                        || (is_new && self.has_a_near_end(&tag, start));
                }
            }
        }
        resume
    }

    fn has_a_near_end(&self, tag: &Tag<'a>, start: usize) -> bool {
        self.lines
            .as_ref()
            .and_then(|lines| lines.get(tag.name.trim()))
            .is_some_and(|places| {
                places.iter().any(|&at| {
                    let line = line_at(self.text, at);
                    let line = if tag.indented {
                        line.trim_start()
                    } else {
                        line
                    };
                    at >= start && line.trim_end() == tag.name
                })
            })
    }

    fn heredoc_end(&mut self, tag: &Tag<'a>, start: usize) -> Option<usize> {
        let (kind, text) = (self.grammar.dialect, self.text);
        if tag.closer == Closer::Required {
            let mut at = start;
            for line in text.get(start..)?.split_inclusive('\n') {
                if closes(line, tag, kind) {
                    return Some(at);
                }
                at += line.len();
            }
            return None;
        }
        if self.absent.contains(&(tag.name, tag.indented)) {
            return None;
        }
        let lines = self.lines.get_or_insert_with(|| {
            let mut found: HashMap<&str, Vec<usize>> = HashMap::new();
            let mut at = 0;
            for line in text.split_inclusive('\n') {
                found.entry(line.trim()).or_default().push(at);
                at += line.len();
            }
            found
        });
        let places = lines.get(tag.name.trim())?;
        places
            .get(places.partition_point(|&at| at < start)..)?
            .iter()
            .copied()
            .find(|&at| closes(line_at(text, at), tag, kind))
    }
}

fn is_after_an_escape(before: &[u8]) -> bool {
    let Some((last, rest)) = before.split_last() else {
        return false;
    };
    let escapes = rest.iter().rev().take_while(|byte| **byte == b'\\').count();
    matches!(last, b' ' | b'\t') && escapes % 2 == 1
}

fn line_at(text: &str, at: usize) -> &str {
    text.get(at..)
        .and_then(|rest| rest.split_inclusive('\n').next())
        .unwrap_or("")
}

fn closes(line: &str, tag: &Tag<'_>, kind: Option<Dialect>) -> bool {
    let line = if kind == Some(Dialect::Shell) {
        let line = line.strip_suffix('\n').unwrap_or(line);
        match (tag.returns, line.strip_suffix('\r')) {
            (true, Some(line)) => line,
            (true, None) => return false,
            (false, _) => line,
        }
    } else {
        line.trim_end_matches(['\n', '\r'])
    };
    let line = match kind {
        _ if !tag.indented => line,
        Some(Dialect::Shell) => line.trim_start_matches('\t'),
        _ => line.trim_start(),
    };
    line.strip_prefix(tag.name).is_some_and(|rest| {
        if kind == Some(Dialect::Php) {
            !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_')
        } else {
            rest.is_empty()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::lex;
    use crate::lang::Lang;

    fn strings(text: &str, lang: Lang) -> Vec<&str> {
        lex(text, lang)
            .unwrap()
            .strings
            .into_iter()
            .map(|(start, end)| text.get(start..end).unwrap())
            .collect()
    }

    fn comments(text: &str, lang: Lang) -> Vec<String> {
        lex(text, lang)
            .unwrap()
            .comments
            .into_iter()
            .map(|comment| comment.body)
            .collect()
    }

    #[test]
    fn a_heredoc_ends_only_at_its_own_line() {
        let shell = "cat <<EOF\n  EOF\nEOF)\n# a\nEOF\n# b\n";
        assert_eq!(strings(shell, Lang::Shell), ["  EOF\nEOF)\n# a\n"]);
        assert_eq!(comments(shell, Lang::Shell), ["# b"]);
        let tabs = "cat <<-EOF\n  EOF\n\tEOF\n";
        assert_eq!(strings(tabs, Lang::Shell), ["  EOF\n"]);
        let ruby = "a(<<~A, <<-B)\n  A1\n  A\nB1\n  B\nc # d\n";
        assert_eq!(strings(ruby, Lang::Ruby), ["  A1\n", "B1\n"]);
        assert_eq!(comments(ruby, Lang::Ruby), ["# d"]);
        let php = "<?php\n$a = [<<<A\n  x\n  A, 1]; // b\n";
        assert_eq!(strings(php, Lang::Php), ["  x\n"]);
        assert_eq!(comments(php, Lang::Php), ["// b"]);
    }

    #[test]
    fn a_ruby_heredoc_may_be_followed_by_a_call_and_have_any_quoted_name() {
        for (open, close) in [
            ("<<~SQL.squish", "SQL"),
            ("<<-SQL.lines", "  SQL"),
            ("<<~'end;'", "end;"),
            ("<<\"a b\"", "a b"),
            ("<<~A-1", "A"),
            ("\"#{<<~A}\"", "A"),
        ] {
            let text = format!("x = {open}\nit's # y  \n{close}\n# z\n");
            assert!(
                strings(&text, Lang::Ruby).contains(&"it's # y  \n"),
                "{open}"
            );
            assert_eq!(comments(&text, Lang::Ruby), ["# z"], "{open}");
        }
        assert_eq!(comments("a <<\"b\"\n# c\n", Lang::Ruby), ["# c"]);
        assert_eq!(
            lex("a\n=begin\nb\n=end\n", Lang::Ruby)
                .unwrap()
                .comments
                .first()
                .unwrap()
                .start,
            2
        );
    }

    #[test]
    fn a_ruby_literal_may_follow_a_shift_and_no_method_call_is_a_character() {
        for text in [
            "a[0] << %(b # c)",
            "a[0] << %(it's #{b})",
            "a() << /[#']/",
            "a[0] << ?\"",
            "a = \"#{b.unless?} it is # c\"",
            "a = \"#{b.in?}\"",
        ] {
            let text = format!("{text} # d\n# e\n");
            assert_eq!(comments(&text, Lang::Ruby), ["# d", "# e"], "{text}");
        }
    }

    #[test]
    fn ruby_reads_an_empty_heredoc_name_a_backtick_method_and_a_hole_in_a_percent_literal() {
        for text in [
            "a = <<\"\"\nx\n\n# c\n",
            "a = <<~''\n x\n \n# c\n",
            "def `(c)\nend\na = `x\n` # c\n",
            "def self.`(c)\nend\na = `x\n` # c\n",
            "s = :`\na = `x\n` # c\n",
            "a = %(x #{\")\"} y\n) # c\n",
            "a = %w(x #{ y\n) # c\n",
        ] {
            assert_eq!(comments(text, Lang::Ruby), ["# c"], "{text}");
            assert!(
                strings(text, Lang::Ruby)
                    .iter()
                    .any(|found| found.contains(['x', 'y'])),
                "{text}"
            );
        }
    }

    #[test]
    fn a_dollar_body_in_sql_is_read_on_its_own() {
        let text = "a $f$\n-- b\nit's $f$; -- c\nselect 'd'; -- e\n";
        assert_eq!(comments(text, Lang::Sql), ["-- b", "-- c", "-- e"]);
        assert_eq!(strings(text, Lang::Sql), ["$f$\n-- b\nit's $f$", "'d'"]);
    }

    #[test]
    fn a_backslash_before_a_quote_in_sql_is_read_as_the_file_means_it() {
        for (text, expected) in [
            ("a ('it\\'s'); -- b\n-- c\n", vec!["-- b", "-- c"]),
            ("a ('it\\'s -- x'); -- b\n", vec!["-- b"]),
            (
                "a 'c:\\'; -- b\na 'd:\\' || 'it''s'; -- c\n-- can't\n",
                vec!["-- b", "-- c", "-- can't"],
            ),
            ("a ('c:\\'); -- b\n", vec!["-- b"]),
        ] {
            assert_eq!(comments(text, Lang::Sql), expected, "{text}");
        }
    }

    #[test]
    fn a_shift_inside_shell_brackets_is_no_heredoc() {
        for text in [
            "echo ${a%<<b}",
            "echo $[1<<n]",
            "a[1<<n]=2",
            "echo $[1<<n + 1]",
        ] {
            let text = format!("{text}\n# c\n");
            assert_eq!(comments(&text, Lang::Shell), ["# c"], "{text}");
        }
        assert_eq!(strings("cat ${a}<<E\nb # c\nE\n", Lang::Shell), ["b # c\n"]);
        drop(lex(&"(".repeat(500_000), Lang::Shell));
    }

    #[test]
    fn shifts_and_here_strings_are_no_heredocs() {
        for (text, lang) in [
            ("echo $((1 << x))\n# a\n", Lang::Shell),
            ("read a <<<word\n# a\n", Lang::Shell),
            ("class << self\n  self\n# a\n", Lang::Ruby),
            ("list <<item\n# a\n", Lang::Ruby),
        ] {
            assert!(strings(text, lang).is_empty(), "{text}");
            assert_eq!(comments(text, lang), ["# a"], "{text}");
        }
    }

    #[test]
    fn a_heredoc_that_never_ends_reaches_the_end_of_the_file() {
        assert_eq!(strings("cat <<EOF\na\n# b\n", Lang::Shell), ["a\n# b\n"]);
    }

    #[test]
    fn code_inside_a_string_has_its_own_strings() {
        let text = "a=\"$(cat <<E\nb \"c\nE\n)\"\n# d\n";
        assert_eq!(strings(text, Lang::Shell), ["\"$(", "b \"c\n", ")\""]);
        assert_eq!(comments(text, Lang::Shell), ["# d"]);
        let ruby = "a = \"x #{b[\"c\"]} d\" # e\n";
        assert_eq!(strings(ruby, Lang::Ruby), ["\"x #{", "\"c\"", "} d\""]);
        assert_eq!(comments(ruby, Lang::Ruby), ["# e"]);
    }

    #[test]
    fn a_shell_heredoc_may_end_with_any_word() {
        for (open, close) in [
            ("<<!", "!"),
            ("<<'---'", "---"),
            ("<<\"a b\"", "a b"),
            ("<<1", "1"),
            ("<<\\EOF", "EOF"),
            ("<<-%%", "\t%%"),
        ] {
            let text = format!("cat {open}\nx # y \n{close}\n# z\n");
            assert_eq!(strings(&text, Lang::Shell), ["x # y \n"], "{open}");
            assert_eq!(comments(&text, Lang::Shell), ["# z"], "{open}");
        }
    }

    #[test]
    fn shell_strings_hold_expansions_and_commands_with_their_own_quotes() {
        for text in [
            "a=\"${b:-\"x # y\"}\"",
            "a=\"${b:-it's}\"",
            "a=\"`echo \"x # y\"`\"",
            "a=\"$(case x in x) echo \"x # y\" ;; esac)\"",
            "a=\"$(echo case)\"",
            "a=${b# # } c=${d:-'x # y'}",
            "a=${#b} c=${d#\\}}",
        ] {
            let text = format!("{text}\n# z\n");
            assert_eq!(comments(&text, Lang::Shell), ["# z"], "{text}");
        }
    }

    #[test]
    fn yaml_quotes_open_only_where_a_value_starts() {
        for (text, expected) in [
            ("a: 'x\n  # y'\n", vec!["'x\n  # y'"]),
            ("a: it's # c\n", vec![]),
            ("- \"x\": 'y'\n", vec!["\"x\"", "'y'"]),
            (
                "a: {\"b\":\"c\", d: ['e']}\n",
                vec!["\"b\"", "\"c\"", "'e'"],
            ),
            ("a: !!str 'b'\nc: d 'e\n", vec!["'b'"]),
        ] {
            assert_eq!(strings(text, Lang::Yaml), expected, "{text}");
        }
    }

    #[test]
    fn sql_quotes_of_every_dialect_count() {
        for (text, held) in [
            ("# it's\nselect 'x -- y';\n", "x -- y"),
            ("select [it's], 'x -- y';\n", "x -- y"),
        ] {
            let at = text.find(held).unwrap();
            assert!(lex(text, Lang::Sql).unwrap().in_string(at), "{text}");
        }
        for text in [
            "select q'~it's -- x~' from t;\n",
            "/* a /* b */ it's */\nselect 'c';\n",
            "COPY t (a, b) FROM stdin;\n1\t\n\\.\n",
        ] {
            assert!(lex(text, Lang::Sql).unwrap().is_doubtful, "{text}");
        }
    }

    #[test]
    fn a_shift_without_spaces_is_no_heredoc() {
        for text in [
            "x=$((1<<n))\n# one\n",
            "((mask=1<<bit))\n# one\n",
            "echo \"$((1<<n))\"\n# one\n",
            "x=$(((a+1)<<n))\n# one\n",
        ] {
            assert_eq!(comments(text, Lang::Shell), ["# one"], "{text}");
        }
        assert_eq!(
            strings("((cat <<E); b)\na \nE\n", Lang::Shell),
            ["a \n"],
            "a nested subshell"
        );
    }

    #[test]
    fn ruby_patterns_and_percent_literals_hold_quotes_and_hashes() {
        for (text, expected) in [
            ("x = line =~ /^#[a-z]'/ # c\n", vec!["/^#[a-z]'/"]),
            ("y = %w[#a [b] c'] # c\n", vec!["%w[#a [b] c']"]),
            ("z = ?# # c\n", vec!["?#"]),
            ("z = [?\", ?\\'] # c\n", vec!["?\"", "?\\'"]),
            ("a = b / 2 + c / d # c\n", vec![]),
            ("a.gsub(/\"/, '') # c\n", vec!["/\"/", "''"]),
            ("a.split /'/ # c\n", vec!["/'/"]),
            ("a = b % c; d = %q(one (two)) # c\n", vec!["%q(one (two))"]),
            ("def /(other) = 1 # c\n", vec![]),
            ("d = a ? 'b' : \"c\" # c\n", vec!["'b'", "\"c\""]),
            ("d = $' + $/ # c\n", vec![]),
            ("[1, 2].inject(:/) # c\n", vec![]),
        ] {
            assert_eq!(strings(text, Lang::Ruby), expected, "{text}");
            assert_eq!(comments(text, Lang::Ruby), ["# c"], "{text}");
        }
        assert_eq!(
            comments("=begin\nit's\n=end\na = 1 # b\n", Lang::Ruby),
            ["=begin\nit's\n=end", "# b"]
        );
    }

    #[test]
    fn a_dollar_quoted_body_is_one_string() {
        let text = "select $$ it's $$, $a$ $$ ' $a$, 'b' where c = $1;\n";
        assert_eq!(strings(text, Lang::Sql).last(), Some(&"'b'"));
    }

    #[test]
    fn many_openers_that_never_close_take_linear_time() {
        let tags = |count: usize| {
            (0..count).fold(String::new(), |tags, n| {
                tags + "x <<A" + &n.to_string() + "\n"
            })
        };
        crate::growth::in_a_straight_line("tags", 30_000, tags, |tags| {
            drop(lex(tags, Lang::Ruby));
        });
        for (start, part, count, lang) in [
            ("", "x <<A\n", 100_000, Lang::Ruby),
            ("", "/ a /b\n", 50_000, Lang::Ruby),
            ("", "((", 30_000, Lang::Shell),
            ("<?php\n", "// a\n", 60_000, Lang::Php),
        ] {
            let text = |count| format!("{start}{}", part.repeat(count));
            crate::growth::in_a_straight_line(part, count, text, |text| drop(lex(text, lang)));
        }
    }

    #[test]
    fn deep_nesting_does_not_exhaust_the_stack() {
        for (open, lang) in [
            ("\"$(", Lang::Shell),
            ("\"#{", Lang::Ruby),
            ("''${", Lang::Nix),
        ] {
            assert!(strings(&open.repeat(100_000), lang).len() > 100);
        }
    }

    #[test]
    fn php_is_lexed_between_its_tags_only() {
        let text = "<p>it's</p>\n<?php // it's ?>\n<p>'</p><?= 'a' # b\n?>\n";
        assert_eq!(strings(text, Lang::Php), ["'a'"]);
        assert_eq!(comments(text, Lang::Php), ["// it's", "# b"]);
    }

    #[test]
    fn sql_strings_hold_for_both_ways_to_escape_a_quote() {
        let text = "select 'it\\'s a\nb', 'c\nd';\n";
        let spans = lex(text, Lang::Sql).unwrap().strings;
        for line_end in text.match_indices('\n').map(|(at, _)| at).take(2) {
            assert!(
                spans
                    .iter()
                    .any(|&(from, to)| from <= line_end && line_end < to)
            );
        }
    }
}

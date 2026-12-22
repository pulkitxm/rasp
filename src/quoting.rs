use std::sync::LazyLock;

use regex::Regex;

use crate::comments::{Comment, Lexed};
use crate::lang::Lang;

#[derive(Clone, Copy)]
struct Quote {
    open: &'static str,
    close: &'static str,
    escape: Option<u8>,
    one_line: bool,
    interpolates: bool,
}

const fn quote(open: &'static str, close: &'static str) -> Quote {
    Quote {
        open,
        close,
        escape: None,
        one_line: false,
        interpolates: false,
    }
}

impl Quote {
    const fn escaped_by(mut self, byte: u8) -> Self {
        self.escape = Some(byte);
        self
    }

    const fn on_one_line(mut self) -> Self {
        self.one_line = true;
        self
    }

    const fn interpolated(mut self) -> Self {
        self.interpolates = true;
        self
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Heredoc {
    Shell,
    Ruby,
    Php,
    Terraform,
}

struct Interpolation {
    open: &'static str,
    nests: u8,
    close: u8,
}

struct Grammar {
    line_comments: &'static [&'static str],
    hash_after: Option<&'static [u8]>,
    block_comment: Option<(&'static str, &'static str)>,
    quotes: &'static [Quote],
    escape: Option<u8>,
    interpolation: &'static [Interpolation],
    heredoc: Option<Heredoc>,
}

const PLAIN: Grammar = Grammar {
    line_comments: &["#"],
    hash_after: None,
    block_comment: None,
    quotes: &[],
    escape: None,
    interpolation: &[],
    heredoc: None,
};

const COMMAND: &[Interpolation] = &[Interpolation {
    open: "$(",
    nests: b'(',
    close: b')',
}];

const SHELL: Grammar = Grammar {
    hash_after: Some(b";()&|`"),
    quotes: &[
        quote("$'", "'").escaped_by(b'\\'),
        quote("'", "'"),
        quote("\"", "\"").escaped_by(b'\\').interpolated(),
    ],
    escape: Some(b'\\'),
    interpolation: COMMAND,
    heredoc: Some(Heredoc::Shell),
    ..PLAIN
};

const DOCKERFILE: Grammar = Grammar {
    hash_after: Some(b""),
    quotes: &[
        quote("'", "'").escaped_by(b'\\').on_one_line(),
        quote("\"", "\"").escaped_by(b'\\').on_one_line(),
    ],
    escape: Some(b'\\'),
    heredoc: Some(Heredoc::Shell),
    ..PLAIN
};

const MAKEFILE: Grammar = Grammar {
    heredoc: None,
    ..DOCKERFILE
};

const RUBY: Grammar = Grammar {
    block_comment: Some(("\n=begin", "\n=end")),
    quotes: &[
        quote("'", "'").escaped_by(b'\\'),
        quote("\"", "\"").escaped_by(b'\\').interpolated(),
        quote("`", "`").escaped_by(b'\\').interpolated(),
        quote("\n__END__\n", "\0"),
        quote("\n__END__\r\n", "\0"),
    ],
    escape: Some(b'\\'),
    interpolation: &[Interpolation {
        open: "#{",
        nests: b'{',
        close: b'}',
    }],
    heredoc: Some(Heredoc::Ruby),
    ..PLAIN
};

const PHP: Grammar = Grammar {
    line_comments: &["//", "#"],
    block_comment: Some(("/*", "*/")),
    quotes: &[
        quote("'", "'").escaped_by(b'\\'),
        quote("\"", "\"").escaped_by(b'\\').interpolated(),
        quote("`", "`").escaped_by(b'\\'),
    ],
    interpolation: &[
        Interpolation {
            open: "{$",
            nests: b'{',
            close: b'}',
        },
        Interpolation {
            open: "${",
            nests: b'{',
            close: b'}',
        },
    ],
    heredoc: Some(Heredoc::Php),
    ..PLAIN
};

const POWERSHELL: Grammar = Grammar {
    hash_after: Some(b";(){}|&,"),
    block_comment: Some(("<#", "#>")),
    quotes: &[
        quote("@\"", "\n\"@"),
        quote("@'", "\n'@"),
        quote("\"", "\"").escaped_by(b'`').interpolated(),
        quote("'", "'"),
    ],
    escape: Some(b'`'),
    interpolation: COMMAND,
    ..PLAIN
};

const TERRAFORM: Grammar = Grammar {
    line_comments: &["#", "//"],
    block_comment: Some(("/*", "*/")),
    quotes: &[quote("\"", "\"")
        .escaped_by(b'\\')
        .on_one_line()
        .interpolated()],
    interpolation: &[
        Interpolation {
            open: "${",
            nests: b'{',
            close: b'}',
        },
        Interpolation {
            open: "%{",
            nests: b'{',
            close: b'}',
        },
    ],
    heredoc: Some(Heredoc::Terraform),
    ..PLAIN
};

const NIX: Grammar = Grammar {
    block_comment: Some(("/*", "*/")),
    quotes: &[
        quote("''", "''").interpolated(),
        quote("\"", "\"").escaped_by(b'\\').interpolated(),
    ],
    interpolation: &[Interpolation {
        open: "${",
        nests: b'{',
        close: b'}',
    }],
    ..PLAIN
};

const SQL: Grammar = Grammar {
    line_comments: &["--"],
    block_comment: Some(("/*", "*/")),
    quotes: &[quote("'", "'"), quote("\"", "\""), quote("`", "`")],
    ..PLAIN
};

const MYSQL: Grammar = Grammar {
    quotes: &[
        quote("'", "'").escaped_by(b'\\'),
        quote("\"", "\"").escaped_by(b'\\'),
        quote("`", "`"),
    ],
    ..SQL
};

const TOML: Grammar = Grammar {
    quotes: &[
        quote("\"\"\"", "\"\"\"").escaped_by(b'\\'),
        quote("'''", "'''"),
        quote("\"", "\"").escaped_by(b'\\').on_one_line(),
        quote("'", "'").on_one_line(),
    ],
    ..PLAIN
};

const TEXT: Grammar = Grammar {
    line_comments: &[],
    quotes: &[
        quote("\"\"\"", "\"\"\"").escaped_by(b'\\'),
        quote("'''", "'''"),
    ],
    ..PLAIN
};

pub(crate) fn lex(text: &str, lang: Lang) -> Option<Lexed> {
    let grammar = match lang {
        Lang::Shell => &SHELL,
        Lang::Dockerfile => &DOCKERFILE,
        Lang::Makefile => &MAKEFILE,
        Lang::Ruby => &RUBY,
        Lang::Php => return Some(php(text)),
        Lang::PowerShell => &POWERSHELL,
        Lang::Terraform => &TERRAFORM,
        Lang::Nix => &NIX,
        Lang::Sql => return Some(sql(text)),
        Lang::Toml => &TOML,
        Lang::Text => &TEXT,
        _ => return None,
    };
    Some(scan(text, 0, grammar))
}

fn sql(text: &str) -> Lexed {
    let mut found = scan(text, 0, &SQL);
    if memchr::memmem::find(text.as_bytes(), b"\\'").is_some()
        || memchr::memmem::find(text.as_bytes(), b"\\\"").is_some()
    {
        found.strings.extend(scan(text, 0, &MYSQL).strings);
        join(&mut found.strings);
    }
    found
}

fn php(text: &str) -> Lexed {
    let mut found = Lexed::default();
    let mut from = 0;
    while let Some(open) = find(text.as_bytes(), from, b"<?") {
        let mut scanner = Scanner::new(text, &PHP);
        from = scanner.code(open + 2, None).max(open + 2);
        found.comments.append(&mut scanner.found.comments);
        found.strings.append(&mut scanner.found.strings);
    }
    join(&mut found.strings);
    found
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

fn scan(text: &str, from: usize, grammar: &Grammar) -> Lexed {
    let mut scanner = Scanner::new(text, grammar);
    _ = scanner.code(from, None);
    let mut found = scanner.found;
    join(&mut found.strings);
    found
}

const DEEPEST: usize = 200;

struct Scanner<'a> {
    text: &'a str,
    bytes: &'a [u8],
    grammar: &'a Grammar,
    heredocs: Vec<Tag<'a>>,
    found: Lexed,
    depth: usize,
}

struct Tag<'a> {
    name: &'a str,
    indented: bool,
    certain: bool,
}

static HEREDOC: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r#"^<<<?([-~]?)([ \t]*)(\\?["'`]?)([\p{L}_][\p{L}\p{N}_.-]*)["'`]?"#).ok()
});

impl<'a> Scanner<'a> {
    fn new(text: &'a str, grammar: &'a Grammar) -> Self {
        Self {
            text,
            bytes: text.as_bytes(),
            grammar,
            heredocs: Vec::new(),
            found: Lexed::default(),
            depth: 0,
        }
    }

    fn starts(&self, at: usize, with: &str) -> bool {
        self.bytes
            .get(at..)
            .is_some_and(|rest| rest.starts_with(with.as_bytes()))
    }

    fn code(&mut self, from: usize, until: Option<&Interpolation>) -> usize {
        let is_php = self.grammar.heredoc == Some(Heredoc::Php);
        let mut open = 0_usize;
        let mut i = from;
        while let Some(&byte) = self.bytes.get(i) {
            if self.grammar.escape == Some(byte) {
                i += 2;
                continue;
            }
            if is_php && self.starts(i, "?>") {
                return i + 2;
            }
            if let Some(end) = self.comment(i) {
                self.found.comments.push(Comment {
                    start: i,
                    end,
                    body: self.text.get(i..end).unwrap_or("").trim().to_owned(),
                });
                i = end;
                continue;
            }
            if let Some(quote) = self.quote(i) {
                i = self.string(i, quote);
                continue;
            }
            if byte == b'\n' && !self.heredocs.is_empty() {
                i = self.heredoc_bodies(i + 1);
                continue;
            }
            if byte == b'<'
                && let Some(end) = self.heredoc(i)
            {
                i = end;
                continue;
            }
            if let Some(until) = until {
                if byte == until.nests {
                    open += 1;
                } else if byte == until.close {
                    if open == 0 {
                        return i + 1;
                    }
                    open -= 1;
                }
            }
            i += 1;
        }
        self.bytes.len()
    }

    fn quote(&self, at: usize) -> Option<Quote> {
        self.grammar
            .quotes
            .iter()
            .find(|quote| self.starts(at, quote.open))
            .copied()
    }

    fn comment(&self, at: usize) -> Option<usize> {
        if let Some((open, close)) = self.grammar.block_comment
            && self.starts(at, open)
        {
            let body = at + open.len();
            return Some(
                find(self.bytes, body, close.as_bytes())
                    .map_or(self.bytes.len(), |end| end + close.len()),
            );
        }
        let marker = self
            .grammar
            .line_comments
            .iter()
            .find(|marker| self.starts(at, marker))?;
        if *marker == "#"
            && let Some(after) = self.grammar.hash_after
            && let Some(before) = at.checked_sub(1).and_then(|at| self.bytes.get(at))
            && !before.is_ascii_whitespace()
            && !after.contains(before)
        {
            return None;
        }
        let line = find(self.bytes, at, b"\n").unwrap_or(self.bytes.len());
        if self.grammar.heredoc != Some(Heredoc::Php) {
            return Some(line);
        }
        if self.starts(at, "#[") {
            return None;
        }
        Some(find(self.bytes, at, b"?>").map_or(line, |close| close.min(line)))
    }

    fn string(&mut self, start: usize, quote: Quote) -> usize {
        let mut segment = start;
        let mut i = start + quote.open.len();
        while let Some(&byte) = self.bytes.get(i) {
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
            if self.starts(i, quote.close) {
                let end = i + quote.close.len();
                self.found.strings.push((segment, end));
                return end;
            }
            if quote.one_line && byte == b'\n' {
                self.found.strings.push((segment, i));
                return i;
            }
            if quote.interpolates
                && self.depth < DEEPEST
                && let Some(inner) = self
                    .grammar
                    .interpolation
                    .iter()
                    .find(|inner| self.starts(i, inner.open))
            {
                self.found.strings.push((segment, i + inner.open.len()));
                self.depth += 1;
                let waiting = std::mem::take(&mut self.heredocs);
                i = self.code(i + inner.open.len(), Some(inner));
                self.heredocs = waiting;
                self.depth -= 1;
                segment = i.saturating_sub(1);
                continue;
            }
            i += 1;
        }
        self.found.strings.push((segment, self.bytes.len()));
        self.bytes.len()
    }

    fn heredoc(&mut self, at: usize) -> Option<usize> {
        let kind = self.grammar.heredoc?;
        if !self.starts(at, "<<") {
            return None;
        }
        let is_triple = self.starts(at, "<<<");
        if is_triple != (kind == Heredoc::Php) {
            return Some(at + if is_triple { 3 } else { 2 });
        }
        let found = HEREDOC
            .as_ref()
            .and_then(|regex| regex.captures(self.text.get(at..)?));
        let Some(found) = found else {
            return Some(at + 2);
        };
        let part = |group: usize| found.get(group).map_or("", |part| part.as_str());
        let is_spaced = !part(2).is_empty();
        if is_spaced && matches!(kind, Heredoc::Ruby | Heredoc::Terraform) {
            return Some(at + 2);
        }
        self.heredocs.push(Tag {
            name: found.get(4).map_or("", |name| name.as_str()),
            indented: !part(1).is_empty() || matches!(kind, Heredoc::Php | Heredoc::Terraform),
            certain: !part(3).is_empty() || (!is_spaced && kind != Heredoc::Ruby),
        });
        Some(at + found.get(0).map_or(2, |all| all.len()))
    }

    fn heredoc_bodies(&mut self, from: usize) -> usize {
        let kind = self.grammar.heredoc;
        let mut start = from;
        for tag in std::mem::take(&mut self.heredocs) {
            let mut at = start;
            let mut close = None;
            for line in self.text.get(start..).unwrap_or("").split_inclusive('\n') {
                if closes(line, &tag, kind) {
                    close = Some(at);
                    break;
                }
                at += line.len();
            }
            match close {
                Some(end) => {
                    self.found.strings.push((start, end));
                    start = end
                        + self
                            .text
                            .get(end..)
                            .and_then(|rest| rest.find(tag.name))
                            .map_or(0, |name| name + tag.name.len());
                }
                None if tag.certain => {
                    self.found.strings.push((start, self.bytes.len()));
                    return self.bytes.len();
                }
                None => {}
            }
        }
        start
    }
}

fn closes(line: &str, tag: &Tag<'_>, kind: Option<Heredoc>) -> bool {
    let line = line.trim_end_matches(['\n', '\r']);
    let line = match kind {
        _ if !tag.indented => line,
        Some(Heredoc::Shell) => line.trim_start_matches('\t'),
        _ => line.trim_start(),
    };
    line.strip_prefix(tag.name).is_some_and(|rest| {
        if kind == Some(Heredoc::Php) {
            !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_')
        } else {
            rest.is_empty()
        }
    })
}

fn find(bytes: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    memchr::memmem::find(bytes.get(from..)?, needle).map(|at| from + at)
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
        assert_eq!(strings(ruby, Lang::Ruby), ["  A1\n", "\nB1\n"]);
        assert_eq!(comments(ruby, Lang::Ruby), ["# d"]);
        let php = "<?php\n$a = [<<<A\n  x\n  A, 1]; // b\n";
        assert_eq!(strings(php, Lang::Php), ["  x\n"]);
        assert_eq!(comments(php, Lang::Php), ["// b"]);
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

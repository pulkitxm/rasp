use std::cell::OnceCell;
use std::collections::HashSet;
use std::ops::Range;

use super::literals::{Dialect, Grammar, Inside, Quote};
use super::search;

const DEEPEST: usize = 100;
const LONGEST_LOOK_BACK: usize = 200;

#[derive(Debug)]
struct Heredoc {
    word: String,
    trims: &'static [char],
}

struct Scanner<'a> {
    text: &'a str,
    bytes: &'a [u8],
    grammar: Grammar,
    found: Vec<Range<usize>>,
    waiting: Vec<Heredoc>,
    lines: OnceCell<HashSet<&'a str>>,
    depth: usize,
    lost: bool,
}

pub(super) fn scan(text: &str, grammar: Grammar) -> (Vec<Range<usize>>, bool) {
    let is_plain = matches!(
        grammar.dialect,
        Dialect::Plain | Dialect::Terraform | Dialect::Just
    );
    let may_hold = |mark: &str| memchr::memmem::find(text.as_bytes(), mark.as_bytes()).is_some();
    let has_long = || grammar.long.iter().any(|quote| may_hold(quote.open));
    if is_plain && !has_long() && !(grammar.heredocs && may_hold("<<")) {
        return (Vec::new(), false);
    }
    let mut scanner = Scanner {
        text,
        bytes: text.as_bytes(),
        grammar,
        found: Vec::new(),
        waiting: Vec::new(),
        lines: OnceCell::new(),
        depth: 0,
        lost: false,
    };
    scanner.run();
    (scanner.found, scanner.lost)
}

const fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || !byte.is_ascii()
}

const fn closing(open: u8) -> u8 {
    match open {
        b'(' => b')',
        b'[' => b']',
        b'{' => b'}',
        b'<' => b'>',
        other => other,
    }
}

fn first_bytes(grammar: &Grammar) -> [bool; 256] {
    let special: &[u8] = match grammar.dialect {
        Dialect::Plain
        | Dialect::Shell
        | Dialect::Terraform
        | Dialect::Nix
        | Dialect::Just
        | Dialect::PowerShell => b"",
        Dialect::Ruby => b"%?/$_",
        Dialect::Perl => b"/$_abcdefghijklmnopqrstuvwxyz",
        Dialect::Php => b"?",
        Dialect::Awk | Dialect::Groovy => b"/",
        Dialect::Sql | Dialect::Erlang => b"$",
        Dialect::Cpp => b"R",
        Dialect::Haskell | Dialect::Brackets => b"[",
        Dialect::Ocaml => b"{",
        Dialect::Elixir => b"?~",
        Dialect::Racket => b"#",
    };
    let comments = grammar.line_comments.iter();
    let blocks = grammar.block_comments.iter().map(|(open, _)| open);
    let marks = comments.chain(blocks);
    let marks = marks.chain(grammar.long.iter().map(|quote| &quote.open));
    let mut found = [false; 256];
    for byte in marks
        .filter_map(|mark| mark.as_bytes().first())
        .chain(special)
        .chain(grammar.short)
        .chain(grammar.chars.then_some(&b'\''))
        .chain(grammar.heredocs.then_some(&b'<'))
        .chain((grammar.heredocs || grammar.dialect == Dialect::Racket).then_some(&b'\n'))
        .chain(&[grammar.escape])
    {
        if let Some(found) = found.get_mut(usize::from(*byte)) {
            *found = true;
        }
    }
    found
}

impl Scanner<'_> {
    fn is(&self, dialect: Dialect) -> bool {
        self.grammar.dialect == dialect
    }

    fn starts(&self, at: usize, mark: &str) -> bool {
        self.bytes
            .get(at..)
            .is_some_and(|rest| rest.starts_with(mark.as_bytes()))
    }

    fn find(&self, from: usize, mark: &str) -> Option<usize> {
        search(self.bytes, from, mark)
    }

    fn before(&self, at: usize) -> Option<u8> {
        at.checked_sub(1).and_then(|at| self.bytes.get(at)).copied()
    }

    fn line_end(&self, at: usize) -> usize {
        self.find(at, "\n").unwrap_or(self.bytes.len())
    }

    fn run(&mut self) {
        let mut at = if self.is(Dialect::Php) {
            self.inline_html(0)
        } else {
            0
        };
        let starts = first_bytes(&self.grammar);
        while at < self.bytes.len() {
            at = self.next(at);
            let rest = self.bytes.get(at..).unwrap_or(&[]);
            let plain = |byte: &u8| !starts.get(usize::from(*byte)).is_some_and(|starts| *starts);
            at += rest.iter().take_while(|byte| plain(byte)).count();
        }
    }

    fn next(&mut self, at: usize) -> usize {
        #[cfg(test)]
        super::work::add(1);
        match self.bytes.get(at) {
            Some(b'\n') if !self.waiting.is_empty() => self.heredoc_bodies(at + 1),
            Some(b'_') if self.ends_code(at) => self.bytes.len(),
            Some(&byte) => self.step(at, byte),
            None => at,
        }
    }

    fn ends_code(&self, at: usize) -> bool {
        matches!(self.grammar.dialect, Dialect::Ruby | Dialect::Perl)
            && self.before(at).is_none_or(|byte| byte == b'\n')
            && ["__END__", "__DATA__"].iter().any(|mark| {
                let after = self.bytes.get(at + mark.len());
                self.starts(at, mark) && after.is_none_or(|byte| matches!(byte, b'\r' | b'\n'))
            })
    }

    fn step(&mut self, at: usize, byte: u8) -> usize {
        let grammar = self.grammar;
        if self.is(Dialect::Php) && self.starts(at, "?>") {
            return self.inline_html(at + 2);
        }
        if let Some(end) = self.comment(at, byte) {
            return end;
        }
        if byte == grammar.escape && !self.is(Dialect::Perl) {
            return at + 2;
        }
        if grammar.heredocs && self.starts(at, "<<") {
            return self.heredoc(at);
        }
        if let Some(end) = self.special(at, byte) {
            return end;
        }
        for quote in grammar.long {
            let inside_pattern = quote.open == "$/" && self.before(at).is_some_and(is_word);
            if self.starts(at, quote.open) && !inside_pattern {
                return self.long(at, *quote);
            }
        }
        if grammar.short.contains(&byte) {
            return self.short(at, byte);
        }
        if grammar.chars && byte == b'\'' {
            return self.character(at);
        }
        at + 1
    }

    fn special(&mut self, at: usize, byte: u8) -> Option<usize> {
        match self.grammar.dialect {
            Dialect::Ruby if byte == b'%' => self.percent(at),
            Dialect::Ruby | Dialect::Elixir if byte == b'?' => self.character_mark(at),
            Dialect::Ruby | Dialect::Perl | Dialect::Awk | Dialect::Groovy if byte == b'/' => {
                self.pattern(at)
            }
            Dialect::Ruby if self.starts(at, "$'") || self.starts(at, "$\"") => Some(at + 2),
            Dialect::Perl if byte.is_ascii_lowercase() => self.perl_quote(at),
            Dialect::Perl if byte == b'$' => Some(at + 2),
            Dialect::Sql if byte == b'$' => self.dollar_quote(at),
            Dialect::Cpp if byte == b'R' => self.raw_string(at),
            Dialect::Erlang if byte == b'$' => {
                let escaped = self.bytes.get(at + 1) == Some(&b'\\');
                Some(at + 2 + usize::from(escaped))
            }
            Dialect::Haskell if byte == b'[' => self.named(at, "|]"),
            Dialect::Ocaml if byte == b'{' => {
                let name = self.name(at + 1);
                self.named(at, &format!("|{name}}}"))
            }
            Dialect::Elixir if byte == b'~' => self.sigil(at),
            Dialect::Brackets if byte == b'[' => self.brackets(at),
            Dialect::Racket if self.starts(at, "#<<") => {
                let end = self.line_end(at);
                let word = self.text.get(at + 3..end)?.trim_end_matches('\r');
                let word = word.to_owned();
                self.waiting.push(Heredoc { word, trims: &[] });
                Some(end)
            }
            _ => None,
        }
    }

    fn character_mark(&self, at: usize) -> Option<usize> {
        let quoted = self
            .bytes
            .get(at + 1)
            .is_some_and(|byte| matches!(byte, b'"' | b'\'' | b'`' | b'/' | b'#'));
        let operand = self
            .before(at)
            .is_some_and(|byte| is_word(byte) || matches!(byte, b')' | b']' | b'}'));
        let ends = self
            .bytes
            .get(at + 2)
            .is_none_or(|byte| !is_word(*byte) && *byte != b'"');
        (quoted && !operand && ends).then_some(at + 2)
    }

    fn name(&self, at: usize) -> &str {
        let rest = self.bytes.get(at..).unwrap_or(&[]);
        let length = rest
            .iter()
            .position(|byte| !is_word(*byte))
            .unwrap_or(rest.len());
        self.text.get(at..at + length).unwrap_or("")
    }

    fn named(&mut self, at: usize, close: &str) -> Option<usize> {
        let open = at + 1 + self.name(at + 1).len();
        if self.bytes.get(open) != Some(&b'|') || close == "|]" && open == at + 1 {
            return None;
        }
        Some(self.until(at, open + 1, close))
    }

    fn until(&mut self, at: usize, from: usize, close: &str) -> usize {
        let Some(end) = self.find(from, close) else {
            self.lost = true;
            return self.bytes.len();
        };
        let end = end + close.len();
        self.found.push(at..end);
        end
    }

    fn sigil(&mut self, at: usize) -> Option<usize> {
        let open = at + 1 + self.name(at + 1).len();
        let mark = *self.bytes.get(open)?;
        if open == at + 1 || !b"([{<|/\"'".contains(&mark) {
            return None;
        }
        let triple = self.starts(open, "\"\"\"") || self.starts(open, "'''");
        Some(if triple {
            open
        } else {
            self.delimited(at, open)
        })
    }

    fn bracket(&self, at: usize) -> Option<(usize, String)> {
        let rest = self.bytes.get(at + 1..)?;
        let level = rest.iter().position(|byte| *byte != b'=')?;
        let opens = self.bytes.get(at) == Some(&b'[') && rest.get(level) == Some(&b'[');
        opens.then(|| (at + level + 2, format!("]{}]", "=".repeat(level))))
    }

    fn brackets(&mut self, at: usize) -> Option<usize> {
        let (from, close) = self.bracket(at)?;
        Some(self.until(at, from, &close))
    }

    fn percent(&mut self, at: usize) -> Option<usize> {
        let mut open = at + 1;
        let named = self
            .bytes
            .get(open)
            .is_some_and(|byte| b"qQwWiIrsx".contains(byte));
        open += usize::from(named);
        let mark = *self.bytes.get(open)?;
        let operand = self
            .before(at)
            .is_some_and(|byte| is_word(byte) || matches!(byte, b')' | b']' | b'}'));
        let fits = if named {
            mark.is_ascii_punctuation() && mark != b'=' && mark != b','
        } else {
            matches!(mark, b'(' | b'[' | b'{' | b'<' | b'|' | b'!')
        };
        (fits && !operand).then(|| self.delimited(at, open))
    }

    fn perl_quote(&mut self, at: usize) -> Option<usize> {
        if self
            .before(at)
            .is_some_and(|byte| is_word(byte) || b"$@%&>-".contains(&byte))
        {
            return None;
        }
        let rest = self.bytes.get(at..)?;
        let length = rest.iter().position(|byte| !is_word(*byte))?;
        let name = rest.get(..length)?;
        let parts = match name {
            b"q" | b"qq" | b"qw" | b"qr" | b"qx" | b"m" => 1,
            b"s" | b"tr" | b"y" => 2,
            _ => return Some(at + length),
        };
        let gap = rest
            .get(length..)?
            .iter()
            .position(|byte| *byte != b' ')
            .unwrap_or(0);
        let open = at + length + gap;
        let mark = *self.bytes.get(open)?;
        if !mark.is_ascii_punctuation()
            || matches!(mark, b'=' | b';' | b')' | b'}')
            || mark == b',' && !self.has_commas(open, parts)
            || gap > 0 && mark == b'#'
        {
            return Some(at + length);
        }
        let end = self.delimited(at, open);
        if parts == 1 {
            return Some(end);
        }
        if closing(mark) == mark {
            return Some(self.delimited(at, end - 1));
        }
        let blanks = self.bytes.get(end..)?;
        let next = blanks.iter().position(|byte| !byte.is_ascii_whitespace())?;
        Some(self.delimited(at, end + next))
    }

    fn has_commas(&self, open: usize, count: usize) -> bool {
        let end = self.bytes.len().min(open + LONGEST_LOOK_BACK);
        let line = self.bytes.get(open + 1..end).unwrap_or(&[]);
        let line = line.split(|byte| *byte == b'\n').next().unwrap_or(&[]);
        line.first().is_some_and(|byte| *byte != b' ')
            && memchr::memchr_iter(b',', line).count() >= count
    }

    fn delimited(&mut self, from: usize, open: usize) -> usize {
        let mark = self.bytes.get(open).copied().unwrap_or(0);
        let close = closing(mark);
        let mut depth = 0_usize;
        let mut i = open + 1;
        while let Some(&byte) = self.bytes.get(i) {
            #[cfg(test)]
            super::work::add(1);
            if byte == b'\\' {
                i += 1;
            } else if byte == close && depth == 0 {
                self.found.push(from..i + 1);
                return i + 1;
            } else if byte == close {
                depth -= 1;
            } else if byte == mark {
                depth += 1;
            }
            i += 1;
        }
        self.lost = true;
        self.bytes.len()
    }

    fn pattern(&mut self, at: usize) -> Option<usize> {
        let start = (at.saturating_sub(LONGEST_LOOK_BACK)..=at)
            .find(|start| self.text.is_char_boundary(*start))?;
        let above = self.text.get(start..at)?;
        let line = above.rsplit('\n').next().unwrap_or("");
        let before = line.trim_end();
        let word = before
            .rsplit(|c: char| !c.is_alphanumeric())
            .next()
            .unwrap_or("");
        let expects_value = before.is_empty()
            || before.ends_with([
                '(', ',', '=', '~', '!', '|', '&', '{', ';', '[', '?', ':', '>',
            ])
            || matches!(
                word,
                "if" | "unless" | "and" | "or" | "not" | "when" | "split" | "return" | "while"
            );
        let starts_line = !self.is(Dialect::Ruby)
            && before.is_empty()
            && !above
                .trim_end()
                .ends_with(['=', '(', ',', '|', '[', '{', '~']);
        let next = self.bytes.get(at + 1).copied().unwrap_or(b' ');
        let argument = before.len() < line.len()
            && word.starts_with(|c: char| c.is_ascii_lowercase() || c == '_')
            && !next.is_ascii_whitespace()
            && next != b'=';
        if !expects_value && !argument {
            return None;
        }
        let end = self.short(at, b'/');
        if end > at + 1 && self.before(end) == Some(b'/') {
            return Some(end);
        }
        if !expects_value
            || !matches!(self.grammar.dialect, Dialect::Ruby | Dialect::Groovy)
            || starts_line
        {
            return None;
        }
        let (lost, count) = (self.lost, self.found.len());
        let end = self.delimited(at, at);
        if self.found.len() == count {
            self.lost = lost;
            return None;
        }
        Some(end)
    }

    fn dollar_quote(&mut self, at: usize) -> Option<usize> {
        let rest = self.bytes.get(at + 1..)?;
        let length = rest.iter().position(|byte| !is_word(*byte))?;
        if rest.get(length) != Some(&b'$') || rest.first().is_some_and(u8::is_ascii_digit) {
            return None;
        }
        let body = at + length + 2;
        let tag = self.text.get(at..body)?.to_owned();
        let Some(end) = self.find(body, &tag) else {
            self.lost = true;
            return Some(self.bytes.len());
        };
        self.found.push(at..end + tag.len());
        Some(end + tag.len())
    }

    fn raw_string(&mut self, at: usize) -> Option<usize> {
        let begins = self.before(at).is_none_or(|byte| !is_word(byte))
            || ["u8", "u", "U", "L"].iter().any(|prefix| {
                at.checked_sub(prefix.len()).is_some_and(|start| {
                    self.starts(start, prefix)
                        && self.before(start).is_none_or(|byte| !is_word(byte))
                })
            });
        if !begins || self.bytes.get(at + 1) != Some(&b'"') {
            return None;
        }
        let rest = self.bytes.get(at + 2..)?;
        let length = rest.iter().take(17).position(|byte| *byte == b'(')?;
        let name = self.text.get(at + 2..at + 2 + length)?;
        let mark = format!("){name}\"");
        let Some(close) = self.find(at + 3 + length, &mark) else {
            self.lost = true;
            return Some(self.bytes.len());
        };
        let end = close + mark.len();
        self.found.push(at..end);
        Some(end)
    }

    fn comment(&self, at: usize, byte: u8) -> Option<usize> {
        for (open, close) in self.grammar.block_comments {
            let line = at == 0
                && open
                    .strip_prefix('\n')
                    .is_some_and(|open| self.starts(at, open));
            if line || self.starts(at, open) {
                return Some(
                    self.find(at + open.len(), close)
                        .map_or(self.bytes.len(), |end| end + close.len()),
                );
            }
        }
        let marker = self
            .grammar
            .line_comments
            .iter()
            .any(|mark| self.starts(at, mark));
        if marker && self.is(Dialect::Brackets) {
            let inner = at + if byte == b'-' { 2 } else { 1 };
            if let Some((from, close)) = self.bracket(inner) {
                let end = self.find(from, &close);
                return Some(end.map_or(self.bytes.len(), |end| end + close.len()));
            }
        }
        let alone = self
            .before(at)
            .is_none_or(|before| before.is_ascii_whitespace() || matches!(before, b';' | b'('));
        (marker && !(self.grammar.spaced_hash && byte == b'#' && !alone)).then(|| {
            let end = self.line_end(at);
            let comment = self.bytes.get(at..end).unwrap_or(&[]);
            memchr::memmem::find(comment, b"?>")
                .filter(|_| self.is(Dialect::Php))
                .map_or(end, |close| at + close)
        })
    }

    fn inline_html(&mut self, at: usize) -> usize {
        let eaten = if self.starts(at, "\r\n") {
            2
        } else {
            usize::from(self.starts(at, "\n"))
        };
        let from = if at == 0 { 0 } else { at + eaten };
        let Some(end) = self.find(at, "<?") else {
            if from < self.bytes.len() {
                self.found.push(from..self.bytes.len() + 1);
            }
            return self.bytes.len();
        };
        if from < end {
            self.found.push(from..end);
        }
        end + 2
    }

    fn long(&mut self, at: usize, quote: Quote) -> usize {
        let mut i = at + quote.open.len();
        if quote.inside == Inside::Nothing && (self.is(Dialect::Plain) || self.is(Dialect::Just)) {
            let end = self
                .find(i, quote.close)
                .map(|found| found + quote.close.len());
            self.lost |= end.is_none();
            self.found.extend(end.map(|end| at..end));
            return end.unwrap_or(self.bytes.len());
        }
        while let Some(&byte) = self.bytes.get(i) {
            #[cfg(test)]
            super::work::add(1);
            let nix = quote.close == "''"
                && self.starts(i, "''")
                && matches!(self.bytes.get(i + 2), Some(b'$' | b'\'' | b'\\'));
            if nix {
                i += 3;
            } else if self.escapes(i, byte, quote) {
                i += 2;
            } else if let Some(end) = self.inner_code(i, byte, quote) {
                i = end;
            } else if self.starts(i, quote.close) {
                let end = i + quote.close.len();
                if quote.inside == Inside::Doubled && self.starts(end, quote.close) {
                    i = end + quote.close.len();
                    continue;
                }
                self.found.push(at..end);
                return end;
            } else {
                i += 1;
            }
        }
        self.lost = true;
        self.bytes.len()
    }

    fn escapes(&self, at: usize, byte: u8, quote: Quote) -> bool {
        if self.is(Dialect::Sql) {
            let after = self.bytes.get(at + 2);
            return byte == b'\\'
                && self.starts(at + 1, quote.close)
                && after.is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'\'');
        }
        quote.inside == Inside::Escapes && byte == self.grammar.escape
    }

    fn inner_code(&mut self, at: usize, byte: u8, quote: Quote) -> Option<usize> {
        let double = quote.open == "\"";
        match self.grammar.dialect {
            Dialect::Shell | Dialect::PowerShell if double && self.starts(at, "$(") => {
                Some(self.substitution(at + 2, b'(', b')'))
            }
            Dialect::Shell if double && byte == b'`' => Some(self.backticks(at + 1)),
            Dialect::Nix if self.starts(at, "${") => Some(self.substitution(at + 2, b'{', b'}')),
            Dialect::Ruby if quote.open != "'" && self.starts(at, "#{") => {
                Some(self.substitution(at + 2, b'{', b'}'))
            }
            _ => None,
        }
    }

    fn backticks(&self, from: usize) -> usize {
        let mut at = from;
        while let Some(&byte) = self.bytes.get(at) {
            #[cfg(test)]
            super::work::add(1);
            match byte {
                b'\\' => at += 2,
                b'`' => return at + 1,
                _ => at += 1,
            }
        }
        from
    }

    fn substitution(&mut self, from: usize, opens: u8, closes: u8) -> usize {
        if self.depth >= DEEPEST {
            self.lost = true;
            return self.bytes.len();
        }
        self.depth += 1;
        let mut open = 1_usize;
        let mut cases: Vec<usize> = Vec::new();
        let mut at = from;
        while let Some(&byte) = self.bytes.get(at) {
            let shell = self.is(Dialect::Shell);
            if shell && byte == b'c' && self.is_command(from, at, "case") {
                cases.push(open);
            } else if shell && byte == b'e' && self.is_command(from, at, "esac") {
                _ = cases.pop();
            }
            if byte == opens {
                open += 1;
            } else if byte == closes && cases.last() != Some(&open) {
                open -= 1;
            }
            at = if byte == opens || byte == closes {
                at + 1
            } else {
                self.next(at)
            };
            if open == 0 {
                break;
            }
        }
        self.depth -= 1;
        at
    }

    fn is_command(&self, from: usize, at: usize, word: &str) -> bool {
        let after = self.bytes.get(at + word.len());
        if !self.starts(at, word) || after.is_some_and(|byte| is_word(*byte) || *byte == b'=') {
            return false;
        }
        let start = from.max(at.saturating_sub(LONGEST_LOOK_BACK));
        let before = self.bytes.get(start..at).unwrap_or(&[]);
        let blanks = before
            .iter()
            .rev()
            .take_while(|byte| matches!(byte, b' ' | b'\t'))
            .count();
        let before = before.get(..before.len() - blanks).unwrap_or(&[]);
        let follows = |word: &&[u8]| {
            before
                .strip_suffix(*word)
                .is_some_and(|rest| blanks > 0 && rest.last().is_none_or(|byte| !is_word(*byte)))
        };
        before
            .last()
            .is_none_or(|byte| b"(;|&\n\r{!)`".contains(byte))
            || [
                &b"do"[..],
                b"then",
                b"else",
                b"if",
                b"while",
                b"until",
                b"time",
            ]
            .iter()
            .any(follows)
    }

    fn short(&self, at: usize, mark: u8) -> usize {
        let mut i = at + 1;
        while let Some(&byte) = self.bytes.get(i) {
            #[cfg(test)]
            super::work::add(1);
            match byte {
                _ if byte == self.grammar.escape => i += 2,
                b'\n' => return i,
                _ if byte == mark => return i + 1,
                _ => i += 1,
            }
        }
        self.bytes.len()
    }

    fn character(&self, at: usize) -> usize {
        const LONGEST_ESCAPE: usize = 10;
        let escaped = self.bytes.get(at + 1) == Some(&b'\\');
        let from = if escaped {
            at + 3
        } else {
            let first = self.text.get(at + 1..).and_then(|rest| rest.chars().next());
            at + 1 + first.map_or(0, char::len_utf8)
        };
        let most = if escaped { LONGEST_ESCAPE } else { 1 };
        let rest = self.bytes.get(from..).unwrap_or(&[]);
        let is_inside = |byte: &&u8| byte.is_ascii_alphanumeric() || matches!(byte, b'{' | b'}');
        let length = rest.iter().take(most - 1).take_while(is_inside).count();
        if rest.get(length) == Some(&b'\'') {
            from + length + 1
        } else {
            at + 1
        }
    }

    fn heredoc(&mut self, at: usize) -> usize {
        let mut i = at + 2;
        let php = self.is(Dialect::Php);
        if self.bytes.get(i) == Some(&b'<') {
            if !php {
                return at + 3;
            }
            i += 1;
        } else if php {
            return i;
        }
        let trims: &'static [char] = match self.bytes.get(i) {
            Some(b'-') if self.is(Dialect::Shell) => &['\t'],
            _ if self.is(Dialect::Terraform) || self.is(Dialect::Just) => &[' ', '\t'],
            Some(b'-' | b'~') => &[' ', '\t'],
            _ if php => &[' ', '\t'],
            _ => &[],
        };
        i += usize::from(matches!(self.bytes.get(i), Some(b'-' | b'~')));
        let spaced = self.bytes.get(i) == Some(&b' ');
        while self.bytes.get(i) == Some(&b' ') {
            i += 1;
        }
        let is_expanded = self.is(Dialect::Shell)
            && self.bytes.get(i) == Some(&b'$')
            && matches!(self.bytes.get(i + 1), Some(b'\'' | b'"'));
        i += usize::from(is_expanded);
        let mark = self.bytes.get(i).copied();
        let quoted = mark.filter(|byte| matches!(byte, b'\'' | b'"' | b'`'));
        i += usize::from(quoted.is_some() || mark == Some(b'\\'));
        let rest = self.text.get(i..).unwrap_or("");
        let word = quoted.map_or_else(
            || {
                let shell = self.is(Dialect::Shell);
                let stops = |c: char| {
                    let symbol = c == '-' && self.is(Dialect::Terraform)
                        || shell && "-.!%+$@{}[]:,/=".contains(c);
                    !(c.is_alphanumeric() || c == '_' || symbol)
                };
                rest.split(stops).next().unwrap_or("")
            },
            |mark| {
                let end = rest.find([char::from(mark), '\n']).unwrap_or(rest.len());
                let (word, after) = rest.split_at_checked(end).unwrap_or(("", ""));
                if after.starts_with(char::from(mark)) {
                    word
                } else {
                    ""
                }
            },
        );
        let names = |c: char| c.is_alphabetic() || matches!(c, '_' | '!' | '%' | '+');
        let blank_ends = quoted.is_some_and(|mark| {
            self.is(Dialect::Perl)
                || self.is(Dialect::Shell) && rest.as_bytes().first() == Some(&mark)
        });
        let odd_name = || {
            self.is(Dialect::Shell)
                && !word.starts_with(char::is_alphanumeric)
                && !self.in_arithmetic(at)
                && self.has_line(word)
        };
        let is_name = quoted.is_some() || word.starts_with(names);
        if word.is_empty() && !blank_ends || !is_name && !odd_name() {
            return at + 2;
        }
        let shifts = matches!(self.grammar.dialect, Dialect::Ruby | Dialect::Perl);
        let closes = || self.has_line(word);
        if shifts && spaced && quoted.is_none()
            || (shifts || self.is(Dialect::Just) || self.in_arithmetic(at)) && !closes()
        {
            return at + 2;
        }
        i += word.len() + usize::from(quoted.is_some());
        let word = word.to_owned();
        self.waiting.push(Heredoc { word, trims });
        i
    }

    fn in_arithmetic(&self, at: usize) -> bool {
        let start = at.saturating_sub(LONGEST_LOOK_BACK);
        let before = self.bytes.get(start..at).unwrap_or(&[]);
        let line = memchr::memrchr(b'\n', before).map_or(0, |newline| newline + 1);
        before
            .get(line..)
            .is_some_and(|line| memchr::memmem::find(line, b"((").is_some())
    }

    fn has_line(&self, word: &str) -> bool {
        self.lines
            .get_or_init(|| self.text.lines().map(str::trim_start).collect())
            .contains(word)
    }

    fn heredoc_bodies(&mut self, from: usize) -> usize {
        let mut at = from;
        let php = self.is(Dialect::Php);
        let terraform = self.is(Dialect::Terraform);
        for heredoc in std::mem::take(&mut self.waiting) {
            let start = at;
            let mut closed = false;
            while at < self.bytes.len() {
                let end = self.line_end(at);
                let line = self.text.get(at..end).unwrap_or("");
                let line = line.trim_start_matches(heredoc.trims);
                let ends = line
                    .strip_prefix(heredoc.word.as_str())
                    .is_some_and(|rest| {
                        matches!(rest, "" | "\r")
                            || terraform && rest.trim_ascii().is_empty()
                            || php && !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_')
                            || self.depth > 0 && rest.starts_with(')')
                    });
                if ends {
                    closed = true;
                    at = end - line.len() + heredoc.word.len();
                    break;
                }
                at = end + 1;
            }
            let end = at.min(self.bytes.len());
            self.found.push(start..end);
            self.lost |= !closed;
            at = end;
        }
        at
    }
}

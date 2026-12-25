use std::ops::Range;

use crate::arena::Arena;
use crate::lexer::Lexemes;
use crate::syntax::TokenKind;

type Version = [usize; 5];

const COMPILER_VERSION: Version = [6, 4, 4, 0, 0];
const OLDEST_LANGUAGE_VERSION: Version = [5, 10, 0, 0, 0];
const MAXIMUM_DEPTH: usize = 100;
const LINE_BREAKS: [char; 2] = ['\n', '\r'];

#[derive(Default)]
struct Block {
    is_versioned: bool,
    has_active_branch: bool,
    skipped_from: Option<usize>,
}

#[derive(Clone, Copy, Default)]
struct Verdict {
    is_versioned: bool,
    is_active: Option<bool>,
}

struct Condition<'a> {
    rest: &'a str,
    depth: usize,
}

pub struct Readable {
    pub text: String,
    skipped: Vec<Range<usize>>,
}

impl Readable {
    pub fn skips(&self, line: usize) -> bool {
        let next = self.skipped.partition_point(|lines| lines.end <= line);
        self.skipped
            .get(next)
            .is_some_and(|lines| lines.contains(&line))
    }
}

pub fn without_skipped_branches(source: &str) -> Option<Readable> {
    let tokens = tokens(source);
    let branches = skipped_branches(source, &tokens)?;
    let mut text = source.as_bytes().to_vec();
    let mut skipped = Vec::with_capacity(branches.len());
    let mut tokens = tokens.iter().peekable();
    let mut line = 1;
    let mut counted = 0;
    let mut line_of = |position: usize| {
        line += line_breaks(source.get(counted..position)?);
        counted = position;
        Some(line)
    };
    for branch in &branches {
        while tokens
            .next_if(|(_, token)| token.start < branch.start)
            .is_some()
        {}
        while let Some((_, token)) = tokens.next_if(|(_, token)| token.start < branch.end) {
            for byte in text.get_mut(token.clone())? {
                if !matches!(*byte, b'\n' | b'\r') {
                    *byte = b' ';
                }
            }
        }
        skipped.push(line_of(branch.start)?..line_of(branch.end)?);
    }
    let text = String::from_utf8(text).ok()?;
    (!skipped.is_empty()).then_some(Readable { text, skipped })
}

fn line_breaks(text: &str) -> usize {
    text.matches(LINE_BREAKS).count() - text.matches("\r\n").count()
}

fn tokens(source: &str) -> Vec<(TokenKind, Range<usize>)> {
    let arena = Arena::new();
    let mut lexemes = Lexemes::new(&arena, source);
    std::iter::from_fn(|| {
        let lexeme = lexemes.advance();
        let start = lexeme.start + lexeme.leading_len;
        (lexeme.kind != TokenKind::EndOfFile)
            .then_some((lexeme.kind, start..start + lexeme.text_len))
    })
    .collect()
}

fn skipped_branches(
    source: &str,
    tokens: &[(TokenKind, Range<usize>)],
) -> Option<Vec<Range<usize>>> {
    let mut skipped: Vec<Range<usize>> = Vec::new();
    let mut open: Vec<Block> = Vec::new();
    for (index, (kind, token)) in tokens.iter().enumerate() {
        let mut block = match kind {
            TokenKind::PoundIf => Block::default(),
            TokenKind::PoundElseif | TokenKind::PoundElse | TokenKind::PoundEndif => open.pop()?,
            _ => continue,
        };
        if let Some(start) = block.skipped_from.take() {
            while skipped.pop_if(|inner| inner.start >= start).is_some() {}
            if token.start < start {
                return None;
            }
            skipped.push(start..token.start);
        }
        if *kind == TokenKind::PoundEndif {
            continue;
        }
        let condition = condition(source, tokens.get(index..)?)?;
        let mut is_active = None;
        if *kind != TokenKind::PoundElse && !block.has_active_branch {
            let text = condition
                .iter()
                .skip(1)
                .map(|(_, token)| source.get(token.clone()))
                .collect::<Option<String>>()?;
            let verdict = Condition::of(&text);
            block.is_versioned = verdict.is_versioned;
            is_active = verdict.is_active;
        }
        if block.is_versioned && (block.has_active_branch || is_active == Some(false)) {
            let end = condition.last().map_or(token.end, |(_, last)| last.end);
            let line = source.get(end..)?.split_inclusive(LINE_BREAKS).next();
            block.skipped_from = Some(end + line.map_or(0, str::len));
        }
        block.has_active_branch |= is_active == Some(true);
        open.push(block);
    }
    open.is_empty().then_some(skipped)
}

fn condition<'t>(
    source: &str,
    tokens: &'t [(TokenKind, Range<usize>)],
) -> Option<&'t [(TokenKind, Range<usize>)]> {
    let (_, directive) = tokens.first()?;
    let mut depth = 0_usize;
    let mut length = 1;
    let mut end = directive.end;
    for (kind, token) in tokens.iter().skip(1) {
        let between = source.get(end..token.start)?;
        let is_directive = matches!(
            kind,
            TokenKind::PoundIf
                | TokenKind::PoundElseif
                | TokenKind::PoundElse
                | TokenKind::PoundEndif
        );
        if is_directive || depth == 0 && between.contains(LINE_BREAKS) {
            break;
        }
        match kind {
            TokenKind::LeftParen => depth += 1,
            TokenKind::RightParen => depth = depth.saturating_sub(1),
            _ => {}
        }
        length += 1;
        end = token.end;
    }
    tokens.get(..length)
}

impl<'a> Condition<'a> {
    fn of(text: &'a str) -> Verdict {
        let mut condition = Self {
            rest: text,
            depth: 0,
        };
        let verdict = condition.any();
        if condition.depth > MAXIMUM_DEPTH {
            Verdict::default()
        } else {
            verdict
        }
    }

    fn eat(&mut self, text: &str) -> bool {
        let rest = self.rest.trim_start().strip_prefix(text);
        self.rest = rest.unwrap_or(self.rest);
        rest.is_some()
    }

    fn any(&mut self) -> Verdict {
        let mut left = self.all();
        while self.eat("||") {
            let right = self.all();
            left = Verdict {
                is_versioned: left.is_versioned && right.is_versioned,
                is_active: match (left.is_active, right.is_active) {
                    (Some(true), _) | (_, Some(true)) => Some(true),
                    (Some(false), Some(false)) => Some(false),
                    _ => None,
                },
            };
        }
        left
    }

    fn all(&mut self) -> Verdict {
        let mut left = self.single();
        while self.eat("&&") {
            let right = self.single();
            left = Verdict {
                is_versioned: left.is_versioned || right.is_versioned,
                is_active: match (left.is_active, right.is_active) {
                    (Some(false), _) | (_, Some(false)) => Some(false),
                    (Some(true), Some(true)) => Some(true),
                    _ => None,
                },
            };
        }
        left
    }

    fn single(&mut self) -> Verdict {
        if self.depth > MAXIMUM_DEPTH {
            return Verdict::default();
        }
        if self.eat("!") {
            self.depth += 1;
            let inner = self.single();
            return Verdict {
                is_active: inner.is_active.map(|is_active| !is_active),
                ..inner
            };
        }
        if self.eat("(") {
            self.depth += 1;
            let inner = self.any();
            _ = self.eat(")");
            return inner;
        }
        let name = self.name();
        if !self.eat("(") {
            return Verdict::default();
        }
        let (arguments, rest) = self.rest.split_once(')').unwrap_or((self.rest, ""));
        self.rest = rest;
        let is_newer = match name {
            "compiler" => |version: Version| Some(version <= COMPILER_VERSION),
            "swift" => |version: Version| match version {
                version if version <= OLDEST_LANGUAGE_VERSION => Some(true),
                version if version > COMPILER_VERSION => Some(false),
                _ => None,
            },
            _ => return Verdict::default(),
        };
        let arguments = arguments.trim();
        Verdict {
            is_versioned: true,
            is_active: match arguments.strip_prefix(">=") {
                Some(text) => version(text).and_then(is_newer),
                None => arguments
                    .strip_prefix('<')
                    .and_then(version)
                    .and_then(is_newer)
                    .map(|is_newer| !is_newer),
            },
        }
    }

    fn name(&mut self) -> &'a str {
        let text = self.rest.trim_start();
        let length = text
            .find(|next: char| next != '_' && !next.is_alphanumeric())
            .unwrap_or(text.len());
        let (name, rest) = text.split_at(length);
        self.rest = rest;
        name
    }
}

fn version(text: &str) -> Option<Version> {
    let mut version = Version::default();
    for (index, part) in text.trim().split('.').enumerate() {
        *version.get_mut(index)? = part.parse().ok()?;
    }
    Some(version)
}

#[cfg(test)]
mod tests {
    use super::without_skipped_branches;

    const BROKEN: &str = "let a = new syntax (\n";

    fn is_skipped(source: &str) -> bool {
        without_skipped_branches(source).is_some_and(|readable| !readable.text.contains("syntax"))
    }

    #[test]
    fn branches_for_other_compilers_are_blank() {
        for start in [
            "#if compiler(>=99)",
            "#if compiler(<5.1)",
            "#if compiler(>=6.4.5)",
            "#if compiler(>=6.4.4.1)",
            "#if compiler(>=6.4.5.1)",
            "#if swift(<5.10)",
            "#if swift(<5.0.1)",
            "#if (compiler(>=99)\n  && os(macOS))",
            "#if compiler(>=6)\nlet b = 1\n#elseif FOO",
            "#if swift(>=99)",
            "#if !compiler(>=5)",
            "#if os(macOS) && compiler(>=99)",
            "#if compiler(<5) || (swift(<5))",
            "#if compiler(>=5)\n#else",
            "#if FOO\n#elseif compiler(>=5)\n#else",
            "#if compiler(>=5)\n#elseif compiler(>=4)",
        ] {
            let source = format!("{start}\n{BROKEN}#endif\n");
            assert!(is_skipped(&source), "{start}");
            assert!(is_skipped(&source.replace('\n', "\r")), "{start}");
        }
    }

    #[test]
    fn branches_that_the_compiler_reads_stay() {
        for start in [
            "#if os(macOS)",
            "#if compiler(>=6.4)",
            "#if compiler(<6.4.9)",
            "#if compiler(>=7) /* c */ || DEBUG",
            "#if swift(<5.10.1)",
            "#if swift(>=6)",
            "#if os(macOS) && compiler(>=5)",
            "#if canImport(A) || compiler(>=99)",
            "#if swift(<5)\n#elseif FOO",
            "#if os(Linux) || compiler(<5)\n#else",
        ] {
            assert!(
                !is_skipped(&format!("{start}\n{BROKEN}#endif\n")),
                "{start}"
            );
        }
    }

    #[test]
    fn every_other_byte_stays_in_its_place() {
        let source = "a\n#if compiler(>=99)\n\u{e9}b // c\n#endif\nc\n";
        let readable = without_skipped_branches(source).unwrap();
        assert_eq!(
            readable.text,
            "a\n#if compiler(>=99)\n    // c\n#endif\nc\n"
        );
        let skipped: Vec<_> = (0..8).filter(|line| readable.skips(*line)).collect();
        assert_eq!(skipped, [3]);
    }

    #[test]
    fn a_branch_covers_the_blocks_inside_it() {
        let inner = "#if compiler(>=99)\nb\n#endif\n";
        let source = format!("#if compiler(>=99)\n{inner}c\n#endif\n{inner}d\n");
        let readable = without_skipped_branches(&source).unwrap();
        let skipped: Vec<_> = (0..12).filter(|line| readable.skips(*line)).collect();
        assert_eq!(skipped, [2, 3, 4, 5, 8]);
        assert_eq!(readable.text.trim_end().lines().last(), Some("d"));
        assert_eq!(readable.text.matches("#if").count(), 2);
    }

    #[test]
    fn directives_in_strings_and_comments_are_text() {
        for (start, end) in [("let a = \"\"\"\n", "\n\"\"\"\n"), ("/*\n", "\n*/\n")] {
            let source =
                format!("{start}#if compiler(>=99){end}let b = new syntax (\n{start}#endif{end}");
            assert!(without_skipped_branches(&source).is_none(), "{source}");
        }
    }

    #[test]
    fn a_condition_without_end_is_not_read() {
        for text in ["(", "!"] {
            let source = format!(
                "#if {}compiler(>=99)\n{BROKEN}#endif\n",
                text.repeat(1_000_000)
            );
            assert!(!is_skipped(&source));
        }
    }

    #[test]
    fn directives_that_share_a_line_stay_an_error() {
        for source in [
            "#if compiler(>=99) #endif\n",
            "#if swift(<5) #else\nlet abc = 1\n#endif\n",
        ] {
            assert!(without_skipped_branches(source).is_none());
        }
    }
}

use super::{Rules, has_line_break, is_import, path_in_angles, starts_a_trigraph};
use crate::budget::is_spent;
use crate::kinds::{Kind, LangOpts};
use crate::raw_lexer::RawLexer;

struct Reader<'a> {
    text: &'a str,
    lexer: RawLexer<'a>,
    end: usize,
    line_start: bool,
    follows_comment: bool,
}

#[derive(Clone, Copy)]
struct Word<'a> {
    kind: Kind,
    raw: &'a str,
    start: usize,
    breaks: bool,
    touches: bool,
}

impl<'a> Reader<'a> {
    fn new(text: &'a str, lang: LangOpts) -> Self {
        let mut lexer = RawLexer::new(text, lang);
        lexer.set_comment_retention(true);
        Self {
            text,
            lexer,
            end: 0,
            line_start: true,
            follows_comment: false,
        }
    }

    fn next(&mut self) -> Word<'a> {
        let token = self.lexer.lex();
        let start = token.start as usize;
        let gap = self.text.get(self.end..start).unwrap_or_default();
        let breaks = has_line_break(gap);
        self.line_start |= breaks;
        let touches = start == self.end && !self.follows_comment;
        self.end = start + token.len as usize;
        self.follows_comment = token.kind == Kind::Comment;
        Word {
            kind: token.kind,
            raw: self.text.get(start..self.end).unwrap_or_default(),
            start,
            breaks,
            touches,
        }
    }

    fn path(&self, word: Word<'_>) -> Option<&'a str> {
        let rest = self.text.get(word.start..)?;
        rest.get(..path_in_angles(rest)?)
    }

    fn import(&mut self, rules: &Rules<'_>) -> Option<(String, &'a str)> {
        let (line, stop) = rules.import_line(self.text, self.end)?;
        self.end = stop;
        self.lexer.seek(stop);
        let rest = self.text.get(stop..).unwrap_or_default();
        Some((line, rest.split('\n').next().unwrap_or_default().trim()))
    }

    fn is_at_a_trigraph(&self, word: Word<'_>) -> bool {
        word.raw.starts_with('?') && self.text.get(word.start..).is_some_and(starts_a_trigraph)
    }
}

fn next_line_of_plain_code(text: &str, at: usize) -> Option<&str> {
    let line = text.get(at..)?.strip_prefix('\n')?;
    let mut last = 0;
    for (end, byte) in line.bytes().enumerate() {
        match (last, byte) {
            (_, b'\n') => {
                let line = line.get(..end)?;
                return (!line.contains("asm")).then_some(line);
            }
            (_, b'\\') | (b'/', b'*') | (b'R', b'"') | (b'?', b'?') => return None,
            _ => last = byte,
        }
    }
    None
}

fn skip_equal_lines(left: &mut Reader<'_>, right: &mut Reader<'_>) -> bool {
    let from = left.end;
    while let Some(line) = next_line_of_plain_code(left.text, left.end)
        && right
            .text
            .get(right.end..)
            .and_then(|rest| rest.strip_prefix('\n')?.strip_prefix(line))
            .is_some_and(|rest| rest.starts_with('\n'))
    {
        left.end += line.len() + 1;
        right.end += line.len() + 1;
    }
    if left.end == from {
        return false;
    }
    left.lexer.seek(left.end);
    right.lexer.seek(right.end);
    true
}

fn is_the_same_comment(left: &str, right: &str) -> bool {
    left == right
        || !left.contains('\\')
            && !right.contains('\\')
            && left.ends_with('\n') == right.ends_with('\n')
            && left
                .split('\n')
                .map(str::trim)
                .eq(right.split('\n').map(str::trim))
}

#[derive(Default)]
struct Directive {
    is_open: bool,
    words: usize,
    minds_gaps: bool,
}

impl Directive {
    fn start(&mut self) {
        *self = Self {
            is_open: true,
            ..Self::default()
        };
    }

    fn read(&mut self, word: Word<'_>) {
        self.words += 1;
        self.minds_gaps |= self.words < 3
            && (is_import(word.raw)
                || matches!(word.raw, "embed" | "include_alias")
                || word.raw.contains('\\'));
    }
}

fn may_start_assembly(raw: &str) -> bool {
    raw.starts_with(['a', '_', '\\'])
        && (raw.contains('\\') || matches!(raw, "asm" | "_asm" | "__asm" | "__asm__"))
}

pub fn reads_the_same(rules: &Rules<'_>, before: &str, after: &str) -> bool {
    let mut left = Reader::new(before, rules.lang);
    let mut right = Reader::new(after, rules.lang);
    let mut directive = Directive::default();
    let labels = rules.style.fix_namespace_comments;
    loop {
        if skip_equal_lines(&mut left, &mut right) {
            directive.is_open = false;
        }
        let (a, b) = (left.next(), right.next());
        if a.kind != b.kind || is_spent() {
            return false;
        }
        if a.kind == Kind::Eof {
            return true;
        }
        if directive.is_open {
            if a.breaks != b.breaks {
                return false;
            }
            directive.is_open = !a.breaks;
        }
        if a.kind == Kind::Comment {
            let is_same = if labels {
                a.raw == b.raw && a.breaks == b.breaks
            } else {
                is_the_same_comment(a.raw, b.raw)
            };
            if !is_same {
                return false;
            }
            left.line_start |= a.raw.ends_with('\n');
            right.line_start |= b.raw.ends_with('\n');
            continue;
        }
        let starts_a_line = std::mem::take(&mut left.line_start);
        let also_starts_one = std::mem::take(&mut right.line_start);
        if a.raw != b.raw {
            return false;
        }
        if a.kind == Kind::Hash {
            if starts_a_line != also_starts_one {
                return false;
            }
            if starts_a_line {
                if left.import(rules) != right.import(rules) {
                    return false;
                }
                directive.start();
                continue;
            }
        }
        if left.is_at_a_trigraph(a) || right.is_at_a_trigraph(b) {
            return false;
        }
        if !directive.is_open {
            if may_start_assembly(a.raw) {
                return false;
            }
            continue;
        }
        directive.read(a);
        if a.kind == Kind::Less {
            let path = left.path(a);
            if path != right.path(b) || path.is_some_and(|path| path.contains("//")) {
                return false;
            }
            directive.minds_gaps |= path.is_some();
        }
        let opens_parameters = a.kind == Kind::LParen && directive.words <= 3;
        if (directive.minds_gaps || opens_parameters) && a.touches != b.touches {
            return false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Rules;
    use super::reads_the_same;
    use crate::kinds::LangOpts;
    use crate::presets::{google_style, llvm_style};
    use crate::style::LanguageKind;

    const CODE: [&str; 15] = [
        "#include <a/b.h> // x\n#include \"c.h\"\nint a;\n",
        "#define F(a) a + (b)\n#define G (a) <x/y.h>\n# if A\nint b;\n#endif\n",
        "#define H <a//b>\n#include_alias(<a.h>, <b/c.h>)\n#embed <a/b> c - d\n",
        "/* a\n * b\n   c */ int a; // d \\\n e\n// f\nint g; /** h */ /// i\n",
        "namespace a {\nnamespace {\nint b;\n} // namespace\n} // namespace a\n// a\n",
        "void f() {\n  asm volatile(\"a\" \"b\");\n  __asm {\n mov a, b\n mov c }\n}\n",
        "auto a = R\"(b c)\" \"d\" L\"e\" \"\\x1\" \"2\";\nA<B<C>> d = a >> b;\n",
        "char a[] = \"??=\"; int b = a ? ?: c; ??= define A\n",
        "#define A \\\n  b \\\n  c\nint d;\\\n#x\n#pragma once // a\n",
        "using a::b;\nusing a::c; // d\nint e = 1'000 + 0xFF'i8;\n",
        "/* a */ # /* b */ include /* c */ <d.h> /* e */\n#import <a>\n#import <b>\n",
        "#if A(<a/b.h>) && B (<c>)\nint a;/* b */int c;\n#else\n}\n#endif\n",
        "#def\\\nine A(x) x\nas\\\nm(\"a\" \n \"b\");\nint a = _T(\"b\") _T(\"c\");\n",
        "int a;\nint b; // c\n  char d = '\"';\n}\n// e\nint /* f\n g */ h;\nR\"(\ni\n)\"\nj;\n",
        "};\n// a\n} /* a */ /* b */\n\u{e4}\u{f6} = '\\'' + $a @\"b\" % : %:\n",
    ];

    fn changed(code: &str) -> Vec<String> {
        let mut out = Vec::new();
        for (at, c) in code.char_indices() {
            let (before, after) = code.split_at(at);
            for put in [" ", "\n", "\\\n", "/", "*", "a", "\"", "\n#", "//\n", ">"] {
                out.push(format!("{before}{put}{after}"));
            }
            let rest = after.strip_prefix(c).unwrap_or_default();
            out.push(format!("{before}{rest}"));
            if c.is_whitespace() {
                out.push(format!("{before}\n{rest}"));
                out.push(format!("{before}  {rest}"));
            }
        }
        out
    }

    #[test]
    fn what_reads_the_same_has_the_same_items() {
        let mut sorted = llvm_style(LanguageKind::Cpp);
        sorted.fix_namespace_comments = false;
        sorted.sort_includes.enabled = true;
        let mut plain = sorted.clone();
        plain.sort_includes.enabled = false;
        for style in [&google_style(LanguageKind::Cpp), &sorted, &plain] {
            let rules = Rules {
                style,
                lang: LangOpts::new(style),
                numbers: true,
            };
            let mut same = 0;
            for code in CODE {
                let items = rules.scan(code);
                assert!(
                    reads_the_same(&rules, code, code)
                        || code.contains(['?', '\\'])
                        || code.contains("asm")
                        || code.contains("//b")
                );
                for other in changed(code) {
                    if reads_the_same(&rules, code, &other) {
                        same += 1;
                        assert_eq!(items, rules.scan(&other), "{code:?} and {other:?}");
                    }
                }
            }
            assert!(same > 300, "{same}");
        }
    }
}

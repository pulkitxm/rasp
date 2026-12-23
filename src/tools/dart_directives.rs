const DEEPEST: usize = 64;

const UNREAD: &str = "?";

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Directive {
    Part(String),
    PartOfUri(String),
    PartOf,
    Other,
}

enum Token<'t> {
    Word(&'t [u8]),
    Text(&'t [u8]),
    Comment(&'t [u8]),
    Mark(u8),
    End,
    Broken,
}

#[derive(Clone, Copy)]
struct Tokens<'t> {
    bytes: &'t [u8],
    at: usize,
    depth: usize,
}

const fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$')
}

fn owned(text: &[u8]) -> String {
    String::from_utf8_lossy(text).into_owned()
}

impl<'t> Tokens<'t> {
    const fn new(bytes: &'t [u8]) -> Self {
        Self {
            bytes,
            at: 0,
            depth: 0,
        }
    }

    fn rest(&self) -> &'t [u8] {
        self.bytes.get(self.at..).unwrap_or_default()
    }

    fn take(&mut self, len: usize) -> &'t [u8] {
        let taken = self.rest().get(..len).unwrap_or_else(|| self.rest());
        self.at += taken.len();
        taken
    }

    fn take_while(&mut self, wanted: impl Fn(u8) -> bool) -> &'t [u8] {
        let rest = self.rest();
        let end = rest.iter().position(|byte| !wanted(*byte));
        self.take(end.unwrap_or(rest.len()))
    }

    fn next(&mut self) -> Token<'t> {
        _ = self.take_while(|byte| byte.is_ascii_whitespace());
        match self.rest() {
            [] => Token::End,
            [b'/', b'/', ..] => {
                Token::Comment(self.take_while(|byte| !matches!(byte, b'\n' | b'\r')))
            }
            [b'#', b'!', ..] if self.at == 0 => {
                Token::Comment(self.take_while(|byte| !matches!(byte, b'\n' | b'\r')))
            }
            [b'/', b'*', ..] => self.block_comment(),
            [b'r', b'\'' | b'"', ..] => {
                _ = self.take(1);
                self.text(true)
            }
            [b'\'' | b'"', ..] => self.text(false),
            [first, ..] if is_word(*first) => Token::Word(self.take_while(is_word)),
            [first, ..] => {
                self.at += 1;
                Token::Mark(*first)
            }
        }
    }

    fn code(&mut self) -> Token<'t> {
        loop {
            let token = self.next();
            if !matches!(token, Token::Comment(_)) {
                return token;
            }
        }
    }

    fn block_comment(&mut self) -> Token<'t> {
        let start = self.at;
        let mut depth = 0_usize;
        loop {
            match self.rest() {
                [] => return Token::Broken,
                [b'/', b'*', ..] => {
                    self.at += 2;
                    depth += 1;
                }
                [b'*', b'/', ..] => {
                    self.at += 2;
                    depth -= 1;
                    if depth == 0 {
                        let whole = self.bytes.get(start..self.at);
                        return Token::Comment(whole.unwrap_or_default());
                    }
                }
                _ => self.at += 1,
            }
        }
    }

    fn text(&mut self, is_raw: bool) -> Token<'t> {
        let quote = match self.rest() {
            [a, b, c, ..] if a == b && b == c => self.take(3),
            _ => self.take(1),
        };
        let start = self.at;
        loop {
            let rest = self.rest();
            if rest.starts_with(quote) {
                let inside = self.bytes.get(start..self.at).unwrap_or_default();
                self.at += quote.len();
                return Token::Text(inside);
            }
            match rest {
                [] => return Token::Broken,
                [b'\n' | b'\r', ..] if quote.len() == 1 => return Token::Broken,
                [b'\\', ..] if !is_raw => self.at += 2,
                [b'$', b'{', ..] if !is_raw => {
                    self.at += 1;
                    if self.depth == DEEPEST {
                        return Token::Broken;
                    }
                    self.depth += 1;
                    if !self.balanced(b'{', b'}') {
                        return Token::Broken;
                    }
                    self.depth -= 1;
                }
                _ => self.at += 1,
            }
        }
    }

    fn balanced(&mut self, open: u8, close: u8) -> bool {
        let mut depth = 0_usize;
        loop {
            match self.next() {
                Token::Mark(mark) if mark == open => depth += 1,
                Token::Mark(mark) if mark == close => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return true;
                    }
                }
                Token::End | Token::Broken => return false,
                _ => {}
            }
        }
    }

    fn skip_annotation(&mut self) {
        _ = self.code();
        loop {
            let mut ahead = *self;
            match ahead.code() {
                Token::Mark(b'.') => _ = ahead.code(),
                Token::Mark(b'<') => _ = self.balanced(b'<', b'>'),
                Token::Mark(b'(') => {
                    _ = self.balanced(b'(', b')');
                    return;
                }
                _ => return,
            }
            self.at = self.at.max(ahead.at);
        }
    }

    fn skip_directive(&mut self) {
        while !matches!(self.code(), Token::Mark(b';') | Token::End | Token::Broken) {}
    }

    fn part(mut self) -> Directive {
        match self.code() {
            Token::Text(uri) => Directive::Part(owned(uri)),
            Token::Word(b"of") => match self.code() {
                Token::Text(uri) => Directive::PartOfUri(owned(uri)),
                _ => Directive::PartOf,
            },
            _ => Directive::Other,
        }
    }
}

pub(super) fn directives(text: &str) -> Vec<Directive> {
    let mut found = Vec::new();
    let mut tokens = Tokens::new(text.trim_start_matches('\u{feff}').as_bytes());
    loop {
        match tokens.code() {
            Token::Mark(b'@') => {
                tokens.skip_annotation();
                continue;
            }
            Token::Word(b"part") => found.push(tokens.part()),
            Token::Word(b"library" | b"import" | b"export" | b"augment") => {
                found.push(Directive::Other);
            }
            _ => return found,
        }
        tokens.skip_directive();
    }
}

pub(super) fn uris(text: &[u8]) -> Option<Vec<String>> {
    let mut found = Vec::new();
    let mut tokens = Tokens::new(text);
    let mut open: Option<String> = None;
    let mut is_expected = false;
    let mut is_inside = false;
    loop {
        let token = tokens.next();
        if let Token::Text(uri) = token {
            if is_expected || is_inside {
                open.get_or_insert_default().push_str(&owned(uri));
                is_inside = true;
            }
            is_expected = false;
            continue;
        }
        if let Token::Comment(comment) = token {
            found.extend(imported_by_comment(comment));
            continue;
        }
        found.extend(open.take());
        match token {
            Token::End => return Some(found),
            Token::Broken => return None,
            Token::Word(b"import" | b"export" | b"part") => is_expected = true,
            Token::Word(b"of" | b"augment" | b"library") => {}
            Token::Mark(b';') => (is_expected, is_inside) = (false, false),
            _ => is_expected = false,
        }
    }
}

fn imported_by_comment(comment: &[u8]) -> impl Iterator<Item = String> {
    comment.split(|byte| *byte == b'\n').filter_map(|line| {
        let start = line
            .iter()
            .position(|byte| !matches!(byte, b'/' | b'*') && !byte.is_ascii_whitespace())?;
        let imported = line.get(start..)?.strip_prefix(b"@docImport")?;
        match Tokens::new(imported).next() {
            Token::Text(uri) => Some(owned(uri)),
            Token::End | Token::Broken => Some(UNREAD.to_owned()),
            _ => None,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::Directive::{Other, Part, PartOf, PartOfUri};
    use super::{directives, uris};

    #[test]
    fn every_uri_of_the_directives_is_read() {
        let deep = format!("var a = {}", "'${".repeat(100_000));
        for (text, expected) in [
            ("", Some(vec![])),
            ("var a = 'b';\nimport 'c.dart';", Some(vec!["c.dart"])),
            ("@A<int>()\nimport 'c.dart';", Some(vec!["c.dart"])),
            (
                ";;@A . b ()\nexport 'c.dart'; void f() {}\npart 'd.dart';",
                Some(vec!["c.dart", "d.dart"]),
            ),
            ("/// @docImport 'a.dart';\nlibrary;", Some(vec!["a.dart"])),
            (
                "/**\n * @docImport 'dart:io';\n * @docImport 'a.dart';\n */\nlibrary;",
                Some(vec!["dart:io", "a.dart"]),
            ),
            ("/** @docImport\n * 'a.dart'; */", Some(vec!["?"])),
            ("/// @docImport\n/// 'a.dart';\nlibrary;", Some(vec!["?"])),
            (
                "/// Reads `@docImport` lines.\nf() => '@docImport ';",
                Some(vec![]),
            ),
            (
                "var part = 'b'; var parts = ['part', 'c', 'import ', ''' export 'd' ''', '${a['part']}', \"${b(\"import 'e'\")}\"];",
                Some(vec![]),
            ),
            (
                "import augment 'a.dart'; augment library 'b.dart';",
                Some(vec!["a.dart"]),
            ),
            (
                "@A('no')\nlibrary a.b;\nimport 'a.dart'\n  if (dart.library.io) \"b.dart\" as c show D, E;\nexport '../' /* x */ r'f.dart';\npart of 'g.dart';\nvoid h() => print('i');",
                Some(vec!["a.dart", "b.dart", "../f.dart", "g.dart"]),
            ),
            (
                "#!/it's/dart\n// import 'no.dart';\n/* it's /* */ */ import 'a.dart'",
                Some(vec!["a.dart"]),
            ),
            (
                "import 'a.dart'\nimport 'b.dart'\nvar c;",
                Some(vec!["a.dart", "b.dart"]),
            ),
            ("var a = 'open;\nimport 'a.dart';", None),
            ("var a = '''open", None),
            ("/* open", None),
            (deep.as_str(), None),
        ] {
            let expected = expected.map(|uris| uris.into_iter().map(str::to_owned).collect());
            assert_eq!(uris(text.as_bytes()), expected, "{text:.80}");
        }
    }

    #[test]
    fn directives_are_read_and_comments_and_code_are_not() {
        for (text, expected) in [
            ("", vec![]),
            ("void main() {}\npart of 'late.dart';\n", vec![]),
            (
                "// part of 'a.dart';\n/* part of b; /* c */ */ void f() {}\n",
                vec![],
            ),
            (
                "part of 'a.dart';\r\n",
                vec![PartOfUri("a.dart".to_owned())],
            ),
            ("\u{feff}part /* x */ of\n  a.b.c ;", vec![PartOf]),
            (
                "#!/usr/bin/env dart\n// c\n@Deprecated(\"a;)\")\nlibrary a;\nimport \"b.dart\" if (dart.library.io) 'c.dart' show D;\npart '''p.dart''';\n@pragma('x')\npart r'q.dart';\nclass A {}\npart 'no.dart';",
                vec![
                    Other,
                    Other,
                    Part("p.dart".to_owned()),
                    Part("q.dart".to_owned()),
                ],
            ),
            (
                "@Deprecated('Don\\'t; \\\\')\nlibrary a;\nimport r'\\';\npart 'p.dart';",
                vec![Other, Other, Part("p.dart".to_owned())],
            ),
            ("part", vec![Other]),
            ("import 'open", vec![Other]),
            ("/* open", vec![]),
            ("@a.b('é')part 'ü.dart';", vec![Part("ü.dart".to_owned())]),
        ] {
            assert_eq!(directives(text), expected, "{text}");
        }
    }
}

use std::borrow::Cow;

use crate::lexer::lex;
use crate::literal::{string_value, text_block_value};
use crate::text::{is_guava_whitespace, is_java_whitespace};
use crate::token::{Keyword, Lexed, SyntaxError, TokenKind};

#[derive(Debug, PartialEq, Eq)]
enum Item<'s> {
    Code(&'s str),
    Modifiers(Vec<&'s str>),
    Text(Cow<'s, str>),
}

#[derive(Debug)]
struct Comment {
    place: usize,
    text: String,
    start: u32,
}

#[derive(Debug, Default)]
struct Outline<'s> {
    header: String,
    imports: Vec<String>,
    items: Vec<Item<'s>>,
    comments: Vec<Comment>,
}

struct Reader<'s, 'l> {
    source: &'s str,
    lexed: &'l Lexed,
    at: usize,
    next_comment: usize,
    header_end: u32,
    has_markdown_header: bool,
    markdown_place: Option<usize>,
    outline: Outline<'s>,
}

const LAYOUT_TAGS: [&str; 4] = ["p", "li", "dt", "dd"];

const MODIFIERS: [&str; 12] = [
    "public",
    "protected",
    "private",
    "abstract",
    "default",
    "static",
    "final",
    "transient",
    "volatile",
    "synchronized",
    "native",
    "strictfp",
];

impl<'s, 'l> Reader<'s, 'l> {
    fn kind(&self, at: usize) -> TokenKind {
        self.lexed
            .tokens
            .get(at)
            .map_or(TokenKind::Eof, |token| token.kind)
    }

    fn text(&self, at: usize) -> &'s str {
        let source = self.source;
        self.lexed.tokens.get(at).map_or("", |token| {
            &source[token.start as usize..token.end as usize]
        })
    }

    fn take_comments(&mut self, end: u32) {
        let lexed = self.lexed;
        while let Some(comment) = lexed.comments.get(self.next_comment)
            && comment.start < end
        {
            self.next_comment += 1;
            let text = &self.source[comment.start as usize..comment.end as usize];
            let place = self.outline.items.len();
            let is_header = comment.start < self.header_end;
            let goes_on = if is_header {
                self.has_markdown_header
            } else {
                self.markdown_place == Some(place)
            };
            let is_markdown = text.starts_with("///") || (goes_on && text.starts_with("//"));
            self.markdown_place = is_markdown.then_some(place);
            let mut joined = Cow::Borrowed(text);
            while is_markdown
                && let Some(next) = lexed.comments.get(self.next_comment)
                && next.start < end
                && (next.start < self.header_end) == is_header
            {
                let line = &self.source[next.start as usize..next.end as usize];
                if !line.starts_with("//") {
                    break;
                }
                self.next_comment += 1;
                let joined = joined.to_mut();
                joined.push('\n');
                joined.push_str(line);
            }
            let text = words(&joined, is_markdown);
            if is_header {
                self.outline.header.push_str(&text);
                continue;
            }
            match self.outline.comments.last_mut() {
                Some(known) if known.place == place => known.text.extend(text.split(' ')),
                _ => {
                    let text: String = text.split(' ').collect();
                    let start = comment.start;
                    self.outline.comments.push(Comment { place, text, start });
                }
            }
        }
    }

    fn read(mut self) -> Outline<'s> {
        while self.at < self.lexed.tokens.len() {
            self.take_comments(self.lexed.tokens[self.at].start);
            self.item();
        }
        self.take_comments(u32::MAX);
        self.outline
            .comments
            .retain(|comment| !comment.text.is_empty());
        self.outline
    }

    fn item(&mut self) {
        match self.kind(self.at) {
            TokenKind::Keyword(Keyword::Import) => self.import(),
            TokenKind::Semicolon if self.is_empty_statement() => self.at += 1,
            TokenKind::LeftParen if self.is_empty_annotation() => self.at += 2,
            TokenKind::LeftParen if self.is_lambda_parameter() => {
                self.at += 1;
                self.item();
                self.at += 1;
            }
            TokenKind::StringLiteral => self.string(),
            TokenKind::TextBlock => {
                let value = text_block_value(self.text(self.at));
                self.outline.items.push(Item::Text(value.into()));
                self.at += 1;
            }
            _ if self.modifier_len(self.at) > 0 => self.modifiers(),
            _ => self.push_code(),
        }
    }

    fn push_code(&mut self) {
        let text = self.text(self.at);
        if text.bytes().all(|byte| byte == b'>') {
            let halves = (0..text.len()).map(|at| Item::Code(&text[at..=at]));
            self.outline.items.extend(halves);
        } else {
            self.outline.items.push(Item::Code(text));
        }
        self.at += 1;
    }

    fn import(&mut self) {
        let mut name = String::new();
        self.at += 1;
        while !matches!(self.kind(self.at), TokenKind::Semicolon | TokenKind::Eof) {
            name.push_str(self.text(self.at));
            name.push(' ');
            self.at += 1;
        }
        self.at += 1;
        self.outline.imports.push(name);
    }

    fn is_empty_statement(&self) -> bool {
        let Some(before) = self.at.checked_sub(1) else {
            return true;
        };
        match self.text(before) {
            "{" | "}" | ";" => true,
            ":" => !self.is_label(before),
            _ => false,
        }
    }

    fn is_label(&self, colon: usize) -> bool {
        colon >= 1
            && self.kind(colon - 1) == TokenKind::Identifier
            && (colon == 1
                || matches!(
                    self.text(colon - 2),
                    "{" | "}" | ";" | ":" | ")" | "else" | "do" | "->"
                ))
    }

    fn is_empty_annotation(&self) -> bool {
        if self.kind(self.at + 1) != TokenKind::RightParen {
            return false;
        }
        let mut at = self.at;
        while at >= 2 && self.kind(at - 1) == TokenKind::Identifier {
            match self.kind(at - 2) {
                TokenKind::At => return true,
                TokenKind::Dot => at -= 2,
                _ => return false,
            }
        }
        false
    }

    fn is_lambda_parameter(&self) -> bool {
        matches!(
            self.kind(self.at + 1),
            TokenKind::Identifier | TokenKind::Underscore
        ) && self.kind(self.at + 2) == TokenKind::RightParen
            && self.kind(self.at + 3) == TokenKind::Arrow
    }

    fn string(&mut self) {
        let literal = self.text(self.at);
        let mut value = string_value(&literal[1..literal.len() - 1]);
        self.at += 1;
        while self.text(self.at) == "+"
            && self.kind(self.at + 1) == TokenKind::StringLiteral
            && self.kind(self.at + 2) != TokenKind::Dot
        {
            let literal = self.text(self.at + 1);
            value
                .to_mut()
                .push_str(&string_value(&literal[1..literal.len() - 1]));
            self.at += 2;
        }
        self.outline.items.push(Item::Text(value));
    }

    fn modifier_len(&self, at: usize) -> usize {
        match self.text(at) {
            "sealed" => 1,
            "non" if self.text(at + 1) == "-" && self.text(at + 2) == "sealed" => 3,
            text => usize::from(MODIFIERS.contains(&text)),
        }
    }

    fn modifiers(&mut self) {
        let mut run = Vec::new();
        loop {
            let len = self.modifier_len(self.at);
            if len == 0 {
                break;
            }
            run.push(self.text(self.at));
            self.at += len;
        }
        run.sort_unstable();
        self.outline.items.push(Item::Modifiers(run));
    }
}

fn outline<'s>(source: &'s str, lexed: &Lexed) -> Outline<'s> {
    let header_end = header_end(lexed);
    let has_markdown_header = lexed
        .comments
        .iter()
        .take_while(|comment| comment.start < header_end)
        .any(|comment| source[comment.start as usize..].starts_with("///"));
    Reader {
        source,
        lexed,
        at: 0,
        next_comment: 0,
        header_end,
        has_markdown_header,
        markdown_place: None,
        outline: Outline::default(),
    }
    .read()
}

fn header_end(lexed: &Lexed) -> u32 {
    let tokens = &lexed.tokens;
    let last = |keyword| {
        let kind = TokenKind::Keyword(keyword);
        tokens.iter().rposition(|token| token.kind == kind)
    };
    let code = match last(Keyword::Import).or_else(|| last(Keyword::Package)) {
        Some(at) => tokens[at..]
            .iter()
            .skip_while(|token| token.kind != TokenKind::Semicolon)
            .find(|token| token.kind != TokenKind::Semicolon),
        None => tokens
            .iter()
            .find(|token| token.kind != TokenKind::Semicolon),
    };
    code.map_or(u32::MAX, |token| token.start)
}

fn same_header(old: &str, new: &str) -> bool {
    old.split(' ').eq(new.split(' '))
        || closes_fences(&old.replace(' ', ""), &new.replace(' ', ""))
        || sorted_words(&with_tags_apart(old)) == sorted_words(&with_tags_apart(new))
}

fn with_tags_apart(text: &str) -> String {
    text.replace('<', " <").replace('>', "> ")
}

fn sorted_words(text: &str) -> Vec<&str> {
    let mut words: Vec<&str> = text.split(' ').filter(|word| !word.is_empty()).collect();
    words.sort_unstable();
    words
}

fn words(comment: &str, is_markdown: bool) -> String {
    let mut out = String::with_capacity(comment.len());
    let mut rest = comment;
    let is_doc = is_markdown || comment.starts_with("/**");
    let has_tags = is_markdown || !comment.starts_with("//");
    while let Some(c) = rest.chars().next() {
        if let Some(end) = tag_end(rest, &LAYOUT_TAGS).filter(|_| has_tags) {
            out.push(' ');
            rest = &rest[end..];
            continue;
        }
        if let Some(end) = tag_end(rest, &["br"]).filter(|_| is_doc) {
            out.push_str("<br>");
            rest = &rest[end..];
            continue;
        }
        if c <= ' ' || is_guava_whitespace(c) || is_java_whitespace(c) || matches!(c, '/' | '*') {
            out.push(' ');
        } else if !(is_markdown && c == '>') {
            out.push(c);
        }
        rest = &rest[c.len_utf8()..];
    }
    out
}

fn changed_comment(old: &[Comment], new: &[Comment]) -> Option<u32> {
    let is_same = |(old, new): &(&Comment, &Comment)| {
        old.place == new.place && (old.text == new.text || closes_fences(&old.text, &new.text))
    };
    let same = old.iter().zip(new).take_while(is_same).count();
    if same == old.len() && same == new.len() {
        return None;
    }
    let first = old.get(same).or(old.last());
    Some(first.map_or(0, |comment| comment.start))
}

fn closes_fences(old: &str, new: &str) -> bool {
    let (mut left, mut rest) = (old, new);
    loop {
        let same = left.bytes().zip(rest.bytes());
        let same = same.take_while(|(old, new)| old == new).count();
        let Some((next, after)) = left.get(same..).zip(rest.get(same..)) else {
            return false;
        };
        (left, rest) = (next, after);
        if rest.is_empty() {
            return left.is_empty();
        }
        let fence = rest.chars().next().filter(|mark| matches!(mark, '`' | '~'));
        let count = fence.map_or(0, |mark| rest.len() - rest.trim_start_matches(mark).len());
        let (added, after) = rest.split_at(count);
        if count < 3 || !old.contains(&added[..3]) {
            return false;
        }
        rest = after;
    }
}

fn tag_end(text: &str, names: &[&str]) -> Option<usize> {
    let tag = text.strip_prefix('<')?;
    let tag = tag.strip_prefix('/').unwrap_or(tag);
    let (name, rest) = tag.split_at(tag.find(|c: char| !c.is_ascii_alphanumeric())?);
    if !names.iter().any(|known| name.eq_ignore_ascii_case(known)) {
        return None;
    }
    let after = rest.trim_start_matches(|c| c <= ' ' || matches!(c, '/' | '*'));
    after.starts_with('>').then(|| text.len() - after.len() + 1)
}

pub fn same_meaning(before: &str, after: &str) -> Result<(), SyntaxError> {
    let (old, new) = (lex(before)?, lex(after)?);
    let (old, new) = (outline(before, &old), outline(after, &new));
    let is_known = |name: &String| old.imports.contains(name);
    const COMMENT: &str = "formatting would change a comment, so the file is left as it is";
    let (offset, problem) = if old.items != new.items || !new.imports.iter().all(is_known) {
        let problem = "formatting would change the code, so the file is left as it is";
        (0, problem)
    } else if let Some(start) = changed_comment(&old.comments, &new.comments) {
        (start, COMMENT)
    } else if !same_header(&old.header, &new.header) {
        (0, COMMENT)
    } else {
        return Ok(());
    };
    Err(SyntaxError {
        offset,
        message: problem.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::same_meaning;

    fn body(code: &str) -> String {
        format!("class A {{\n  void f() {{\n    {code}\n  }}\n}}\n")
    }

    #[test]
    fn a_changed_comment_is_named_by_its_place() {
        let before = "class C {}\n// a\nclass D {}\n// b\nclass E {}\n";
        let error = same_meaning(before, &before.replace("// b", "// c")).unwrap_err();
        assert_eq!(error.offset as usize, before.find("// b").unwrap());
        let error = same_meaning(before, &before.replace("// b\n", "")).unwrap_err();
        assert_eq!(error.offset as usize, before.find("// b").unwrap());
    }

    #[test]
    fn a_word_lost_between_two_line_comments_is_found() {
        for (before, after) in [
            ("// a <p b\n// c> d\n", "// a <p b\n// > d\n"),
            ("// a <p class=b> c\n", "// a c\n"),
            ("/// a <p b\n/// c <i> d\n", "/// a <p b\n/// <i> d\n"),
            ("// a\n// b\n", "// a\n"),
            ("/// a\n/// b\n", "/// a\n"),
        ] {
            let code = |text: &str| format!("class C {{\n{text}int a;\n}}\n");
            assert!(
                same_meaning(&code(before), &code(after)).is_err(),
                "{before}"
            );
        }
    }

    #[test]
    fn a_changed_meaning_is_found() {
        for (before, after) in [
            ("x = (a + b) * c;", "x = a + b * c;"),
            ("if (a) ; b();", "if (a) b();"),
            ("a: ; b();", "a: b();"),
            ("x = a - b + c;", "x = a + b - c;"),
            ("f(\"a\" + \"b\".length());", "f(\"ab\".length());"),
            ("f(\"a\" + b + \"c\");", "f(\"ac\" + b);"),
            ("f(a, b);", "f(b, a);"),
            ("f(() -> a);", "f(a);"),
            ("f((a, b) -> a);", "f(a, b -> a);"),
            ("f((sealed) -> a);", "f(a -> a);"),
            ("final int a; int b;", "int a; final int b;"),
            ("a(); // one\n b(); // two", "a(); // two\n b(); // one"),
            ("/* a */ a(); b();", "a(); /* a */ b();"),
            ("a(); // Keep", "a(); // keep"),
            ("a(); // one", "a();"),
            ("a(); // <BR>", "a(); // <br>"),
            ("/* a</p b <i>c */ a();", "/* a c */ a();"),
            ("/* <p id=a>b */ a();", "/* b */ a();"),
        ] {
            assert!(
                same_meaning(&body(before), &body(after)).is_err(),
                "{before}"
            );
        }
        for (before, after) in [
            ("import a.B;\nclass C {}", "import a.D;\nclass C {}"),
            ("class C {}", "import a.B;\nclass C {}"),
            (
                "class C { static int a; int b; }",
                "class C { int a; static int b; }",
            ),
            ("@A(1) class C {}", "@A class C {}"),
            ("/// a\nclass C {}", "/// a\n/// ```\nclass C {}"),
            (
                "/// ```\n/// a\nclass C {}",
                "/// ```\n/// a\n/// ~~~\nclass C {}",
            ),
        ] {
            assert!(same_meaning(before, after).is_err(), "{before}");
        }
    }

    #[test]
    fn what_the_formatter_does_is_accepted() {
        for (before, after) in [
            ("a();; b();", "a(); b();"),
            (
                "switch (a) { case 1: ; b(); }",
                "switch (a) { case 1: b(); }",
            ),
            ("f((a) -> a);", "f(a -> a);"),
            ("f((sealed) -> a);", "f(sealed -> a);"),
            ("f((non) -> a);", "f(non -> a);"),
            ("f(\"a\" + \"b\" + \"c\");", "f(\"abc\");"),
            ("f(\"abc\");", "f(\"a\" + \"bc\");"),
            ("a(); // one two", "a(); // one\n // two"),
            ("final @A() int a;", "final @A int a;"),
        ] {
            let result = same_meaning(&body(before), &body(after));
            assert!(result.is_ok(), "{before}: {result:?}");
        }
        for (before, after) in [
            (
                "import a.B;\nimport a.C;\nclass D {}",
                "import a.C;\nclass D {}",
            ),
            ("final static class C {}", "static final class C {}"),
            ("final non-sealed class C {}", "non-sealed final class C {}"),
            ("class C {}; ;", "class C {}"),
            (
                "/** a<BR>b<br/> */ class C {}",
                "/** a<br>\n * b<br> */ class C {}",
            ),
            ("/// a<BR>b\nclass C {}", "/// a<br>\n/// b\nclass C {}"),
            (
                "import a.B;\n\n/// ```\n/// a\nclass C { B b; }",
                "import a.B;\n\n/// ```\n/// a\n/// ```\nclass C { B b; }",
            ),
            (
                "class C { void f() {\n/// a > b > c\ng(); } }",
                "class C { void f() {\n/// a > b\n// > c\ng(); } }",
            ),
            (
                "/// - a\n///   ```\n///   b\n/// ```\n/// c\nclass C {}",
                "/// - a\n///\n///   ```\n///   b\n///   ```\n///\n/// ```\n/// c\n/// ```\nclass C {}",
            ),
        ] {
            let result = same_meaning(before, after);
            assert!(result.is_ok(), "{before}: {result:?}");
        }
    }
}

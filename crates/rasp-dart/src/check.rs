use std::hash::{DefaultHasher, Hash as _, Hasher as _};

use crate::ast::{Ast, Entity, Node, NodeId};
use crate::token::{CommentKind, TokenId, TokenKind};
use crate::{Error, Result};

const fn is_ignored(c: char) -> bool {
    matches!(
        c,
        ',' | '['
            | ']'
            | '{'
            | '}'
            | ';'
            | '\t'..='\r'
            | ' '
            | '\u{85}'
            | '\u{a0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200a}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}'
            | '\u{feff}'
    )
}

pub(crate) fn same_code(before: &str, after: &str) -> Result<()> {
    let before = before.chars().filter(|&c| !is_ignored(c));
    let after = after.chars().filter(|&c| !is_ignored(c));
    if before.eq(after) {
        Ok(())
    } else {
        Err(Error::Unexpected(
            "formatting would change more than whitespace".into(),
        ))
    }
}

pub(crate) fn same_meaning(before: &Ast, after: &Ast) -> Result<()> {
    if tree_hash(before) != tree_hash(after) {
        return Err(Error::Unexpected(
            "formatting would change the syntax tree".into(),
        ));
    }
    same_remarks(&remarks(before), &remarks(after))
        .map_err(|reason| Error::Unexpected(reason.into()))
}

const CHANGED_COMMENTS: &str = "formatting would change the comments";
const MOVED_IGNORE: &str = "formatting would move an `// ignore:` or `// coverage:ignore-line` comment to another line; put it on the line above the code it is about";

fn tree_hash(ast: &Ast) -> u64 {
    let mut hasher = DefaultHasher::new();
    let mut stack = vec![Entity::Node(ast.root)];
    let mut children = Vec::new();
    while let Some(entity) = stack.pop() {
        match entity {
            Entity::Node(node) => {
                ast.node(node).name().hash(&mut hasher);
                let ignored = optional_token(ast, node);
                ast.node(node).entities(ast, &mut |entity| {
                    if ignored.is_none_or(|token| entity != Entity::Token(token)) {
                        children.push(entity);
                    }
                });
                children.len().hash(&mut hasher);
                stack.extend(children.drain(..).rev());
            }
            Entity::Token(token) => {
                let lexeme = if ast.kind(token) == TokenKind::ScriptTag {
                    ast.lexeme(token).trim_end()
                } else {
                    ast.lexeme(token)
                };
                let (quote, text) = split_blank_first_line(lexeme);
                quote.hash(&mut hasher);
                if text.contains('\r') {
                    text.replace("\r\n", "\n")
                        .replace('\r', "\n")
                        .hash(&mut hasher);
                } else {
                    text.hash(&mut hasher);
                }
            }
        }
    }
    hasher.finish()
}

fn split_blank_first_line(text: &str) -> (&str, &str) {
    let quote = ["\'\'\'", "r\'\'\'", "\"\"\"", "r\"\"\""]
        .into_iter()
        .find(|quote| text.starts_with(quote))
        .map_or(0, str::len);
    let (quote, content) = text.split_at(quote);
    let mut rest = content;
    loop {
        rest = rest.trim_start_matches([' ', '\t']);
        match rest.strip_prefix('\\') {
            Some(after) if after.starts_with([' ', '\t', '\n', '\r']) => rest = after,
            _ => break,
        }
    }
    if quote.is_empty() || !rest.starts_with(['\n', '\r']) {
        (quote, content)
    } else {
        (quote, rest)
    }
}

fn optional_token(ast: &Ast, node: NodeId) -> Option<TokenId> {
    match ast.node(node) {
        Node::BlockEnumBody(body) => body.semicolon,
        _ => None,
    }
}

struct Remark {
    text: String,
    position: usize,
    line: bool,
    line_bound: bool,
    starts_line: bool,
    starts_line_without_punctuation: bool,
    blank_after: bool,
    may_move_down: bool,
    may_move_up: bool,
    joins_next: bool,
}

impl Remark {
    fn may_become(&self, found: &Self) -> bool {
        if self.position != found.position || self.line != found.line {
            return false;
        }
        if !self.line {
            return true;
        }
        if self.line_bound {
            return self.starts_line == found.starts_line
                && (!self.starts_line || self.blank_after || !found.blank_after);
        }
        found.starts_line == self.starts_line
            || found.starts_line == self.starts_line_without_punctuation
            || (found.starts_line && self.may_move_down)
            || (!found.starts_line && self.may_move_up)
    }
}

fn same_remarks(before: &[Remark], after: &[Remark]) -> std::result::Result<(), &'static str> {
    let mut before = before.iter();
    for found in after {
        let Some(first) = before.next() else {
            return Err(CHANGED_COMMENTS);
        };
        let mut text = first.text.clone();
        let mut last = first;
        while last.joins_next && text != found.text {
            let Some(next) = before.next() else {
                return Err(CHANGED_COMMENTS);
            };
            text.push(' ');
            text.push_str(&next.text);
            last = next;
        }
        if text != found.text {
            return Err(CHANGED_COMMENTS);
        }
        if !first.may_become(found) {
            let stays_between = first.position == found.position && first.line == found.line;
            return Err(if first.line_bound && stays_between {
                MOVED_IGNORE
            } else {
                CHANGED_COMMENTS
            });
        }
    }
    match before.next() {
        None => Ok(()),
        Some(_) => Err(CHANGED_COMMENTS),
    }
}

fn optional_punctuation(ast: &Ast) -> Vec<bool> {
    let mut optional: Vec<bool> = ast
        .tokens
        .iter()
        .map(|token| token.kind == TokenKind::Comma)
        .collect();
    for node in &ast.nodes {
        let tokens = match node {
            Node::BlockEnumBody(body) => [body.semicolon, None],
            Node::FormalParameterList(list) => [list.left_delimiter, list.right_delimiter],
            Node::RecordTypeAnnotationNamedFields(fields) => {
                [Some(fields.left_bracket), Some(fields.right_bracket)]
            }
            _ => continue,
        };
        for token in tokens.into_iter().flatten() {
            if let Some(flag) = optional.get_mut(token.index()) {
                *flag = true;
            }
        }
    }
    optional
}

fn initializer_colons(ast: &Ast) -> Vec<TokenId> {
    let mut colons: Vec<TokenId> = ast
        .nodes
        .iter()
        .filter_map(|node| match node {
            Node::ConstructorDeclaration(constructor) => constructor.separator,
            Node::PrimaryConstructorBody(body) => body.colon,
            _ => None,
        })
        .collect();
    colons.sort_unstable();
    colons
}

fn comment_text(text: &str) -> String {
    text.trim_end_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n")
}

fn remarks(ast: &Ast) -> Vec<Remark> {
    let optional = optional_punctuation(ast);
    let colons = initializer_colons(ast);
    let gap = |from: usize, to: u32| ast.source.get(from..to as usize).unwrap_or_default();
    let breaks =
        |from: Option<usize>, to: u32| from.is_none_or(|from| gap(from, to).contains(['\n', '\r']));
    let mut remarks: Vec<Remark> = Vec::new();
    let mut position = 0;
    let mut end = None;
    let mut significant_end = None;
    let mut may_move_down = false;
    let mut may_move_up = false;
    let mut token = ast.first_token;
    loop {
        let comments = ast.comments_before(token);
        let following = comments
            .iter()
            .skip(1)
            .map(|comment| comment.offset)
            .chain(std::iter::once(ast.token(token).offset));
        for (index, (comment, following)) in comments.iter().zip(following).enumerate() {
            let text = comment_text(ast.comment_text(comment));
            let line = comment.kind == CommentKind::SingleLine;
            let doc = line && text.starts_with("///") && !text.starts_with("////");
            let joins_next = line
                && comments.get(index + 1).is_some_and(|next| {
                    let gap = gap(comment.end as usize, next.offset);
                    next.kind == CommentKind::SingleLine
                        && gap.contains('\r')
                        && !gap.contains('\n')
                });
            remarks.push(Remark {
                position,
                line,
                line_bound: line
                    && (text.contains("ignore:") || text.contains("coverage:ignore-line")),
                starts_line: breaks(end, comment.offset),
                starts_line_without_punctuation: breaks(significant_end, comment.offset),
                blank_after: gap(comment.end as usize, following).matches('\n').count() > 1,
                may_move_down: may_move_down || (doc && index == 0),
                may_move_up,
                joins_next,
                text,
            });
            end = Some(comment.end as usize);
            significant_end = end;
        }
        let current = ast.token(token);
        end = Some(current.end as usize);
        if !optional.get(token.index()).copied().unwrap_or_default() {
            position += 1;
            significant_end = end;
        }
        may_move_down = matches!(
            current.kind,
            TokenKind::OpenParen | TokenKind::OpenBracket | TokenKind::OpenBrace | TokenKind::Lt
        );
        may_move_up = colons.binary_search(&token).is_ok();
        let next = ast.next(token);
        if next == token {
            return remarks;
        }
        token = next;
    }
}

#[cfg(test)]
mod tests {
    use super::same_meaning;
    use crate::{Error, Options, Result, Version, format, format_statement, parse};

    fn compare(before: &str, after: &str) -> Result<()> {
        let options = Options::default();
        same_meaning(&parse(before, &options)?, &parse(after, &options)?)
    }

    fn changed_comments() -> Error {
        Error::Unexpected("formatting would change the comments".into())
    }

    #[track_caller]
    fn rejects(cases: &[(&str, &str)]) {
        for (before, after) in cases {
            assert_eq!(
                compare(before, after),
                Err(changed_comments()),
                "{before:?} became {after:?}"
            );
        }
    }

    #[track_caller]
    fn accepts(cases: &[(&str, &str)]) {
        for (before, after) in cases {
            assert_eq!(
                compare(before, after),
                Ok(()),
                "{before:?} became {after:?}"
            );
        }
    }

    #[test]
    fn the_text_of_a_comment_stays() {
        rejects(&[
            ("// a b\nvar x = 1;\n", "// ab\nvar x = 1;\n"),
            ("/* a b */\nvar x = 1;\n", "/* ab */\nvar x = 1;\n"),
            ("// a  b\nvar x = 1;\n", "// a b\nvar x = 1;\n"),
            ("// a\n// b\nvar x = 1;\n", "// a // b\nvar x = 1;\n"),
            ("// ab\nvar x = 1;\n", "// a\n// b\nvar x = 1;\n"),
            ("/* a\n   b */\nvar x = 1;\n", "/* a\nb */\nvar x = 1;\n"),
            ("/* a\n\nb */\nvar x = 1;\n", "/* a\nb */\nvar x = 1;\n"),
            ("/* a \nb */\nvar x = 1;\n", "/* a\nb */\nvar x = 1;\n"),
            ("var x = 1; /* a */\n", "var x = 1; // a\n"),
        ]);
    }

    #[test]
    fn a_comment_stays_between_the_same_tokens() {
        rejects(&[
            (
                "var x = f(a, // about b\n  b, c);\n",
                "var x = f(a, b, // about b\n  c);\n",
            ),
            (
                "var x = f(a, // ignore: y\n  b);\n",
                "var x = f(a, b); // ignore: y\n",
            ),
            ("var x = f(/* a= */ a, b);\n", "var x = f(a, /* a= */ b);\n"),
            ("var x = [a, /* b */ b];\n", "var x = [a, b /* b */];\n"),
            ("void f() { a(); /* c */ }\n", "void f() { a(); } /* c */\n"),
        ]);
    }

    #[test]
    fn a_line_comment_keeps_its_kind_of_line() {
        rejects(&[
            (
                "var x = f(a, // about b\n  b);\n",
                "var x = f(a,\n  // about b\n  b);\n",
            ),
            (
                "var x = f(a // about b\n  , b);\n",
                "var x = f(a,\n  // about b\n  b);\n",
            ),
            (
                "var x = f(a,\n  // about b\n  b);\n",
                "var x = f(a, // about b\n  b);\n",
            ),
            ("var x = 1; // one\n", "var x = 1;\n// one\n"),
            ("var x = 1;\n// two\n", "var x = 1; // two\n"),
            (
                "var x = 1; // ignore_for_file: y\n",
                "var x = 1;\n// ignore_for_file: y\n",
            ),
        ]);
    }

    #[test]
    fn an_ignore_comment_keeps_the_line_that_it_is_about() {
        for (before, after) in [
            (
                "void f() { // ignore: y\n  a();\n}\n",
                "void f() {\n  // ignore: y\n  a();\n}\n",
            ),
            (
                "var x = f( // ignore: y\n  a);\n",
                "var x = f(\n  // ignore: y\n  a);\n",
            ),
            ("// ignore: y\nvar x = 1;\n", "// ignore: y\n\nvar x = 1;\n"),
            (
                "void f() { // coverage:ignore-line\n  a();\n}\n",
                "void f() {\n  // coverage:ignore-line\n  a();\n}\n",
            ),
        ] {
            let found = compare(before, after);
            assert!(
                matches!(&found, Err(Error::Unexpected(reason)) if reason == super::MOVED_IGNORE),
                "{before:?}: {found:?}"
            );
        }
        accepts(&[
            (
                "var x = 1; // ignore: y\nvar z = 2;\n",
                "var x = 1; // ignore: y\n\nvar z = 2;\n",
            ),
            ("// ignore: y\n\nvar x = 1;\n", "// ignore: y\nvar x = 1;\n"),
        ]);
    }

    #[test]
    fn a_comment_may_move_with_the_punctuation_that_formatting_changes() {
        accepts(&[
            ("var x = f(a // c\n);\n", "var x = f(\n  a, // c\n);\n"),
            ("var x = f(a, /* c */);\n", "var x = f(a /* c */);\n"),
            ("var x = f(a /* c */, b);\n", "var x = f(a, /* c */ b);\n"),
            (
                "var x = f(a // c\n, b);\n",
                "var x = f(\n  a, // c\n  b,\n);\n",
            ),
            (
                "var x = f(a\n, // c\n b);\n",
                "var x = f(\n  a, // c\n  b,\n);\n",
            ),
            ("enum E { a, b /* c */; }\n", "enum E { a, b /* c */ }\n"),
            ("enum E { a\n, // c\n ; }\n", "enum E {\n  a,\n  // c\n}\n"),
            (
                "void f(int a, [int b /* c */,]) {}\n",
                "void f(int a, [int b] /* c */) {}\n",
            ),
            (
                "(int a, // c\n {int b}) x;\n",
                "(\n  int a, { // c\n  int b,\n})\nx;\n",
            ),
        ]);
    }

    #[test]
    fn a_comment_may_move_the_way_dart_format_moves_it() {
        accepts(&[
            ("class C { // c\n}\n", "class C {\n  // c\n}\n"),
            ("var x = f( // c\n  a);\n", "var x = f(\n  // c\n  a);\n"),
            (
                "var x = 1; /// c\nvar y = 2;\n",
                "var x = 1;\n\n/// c\nvar y = 2;\n",
            ),
            (
                "class A { A() :\n  // c\n  b = 1; }\n",
                "class A {\n  A() : // c\n      b = 1;\n}\n",
            ),
            ("// a \t\nvar x = 1;\n", "// a\nvar x = 1;\n"),
            (
                "/* a\r\n b */\r\nvar x = 1;\r\n",
                "/* a\n b */\nvar x = 1;\n",
            ),
            ("// a\r// b\nvar x = 1;\n", "// a // b\nvar x = 1;\n"),
        ]);
    }

    #[test]
    fn a_statement_gets_the_same_check_as_a_file() {
        assert_eq!(
            format_statement("if (a) { // ignore: y\n b(); }", &Options::default()),
            Err(Error::Unexpected(super::MOVED_IGNORE.into()))
        );
        assert_eq!(
            format_statement("// c\nif (a) {\n  b(); // d\n}", &Options::default()).as_deref(),
            Ok("// c\nif (a) {\n  b(); // d\n}")
        );
    }

    #[test]
    fn a_blank_first_line_of_a_multiline_string_may_be_trimmed() {
        let options = Options {
            language_version: Version::new(3, 6),
            ..Options::default()
        };
        assert_eq!(
            format("var a = '''  \n  b\n''';\n", &options).as_deref(),
            Ok("var a = '''\n  b\n''';\n")
        );
        assert_eq!(
            format("var a = '''\\ \t\\\n  b\n''';\n", &options).as_deref(),
            Ok("var a = '''\\ \\\n  b\n''';\n")
        );
    }
}

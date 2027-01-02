use std::hash::{DefaultHasher, Hash, Hasher as _};
use std::mem::discriminant;

use mago_database::file::File;
use mago_formatter::settings::{FormatSettings, SortOrder};
use mago_span::HasSpan;
use mago_syntax::cst::{
    ArrayElement, BinaryOperator, ClassLikeMember, DocumentKind, Expression, Hint, LiteralString,
    LiteralStringKind, Node, Program, Statement, StringPart, TraitUseSpecification, UseItem,
    UseItems, UseType,
};
use mago_syntax::lexer::Lexer;
use mago_syntax::settings::LexerSettings;
use mago_syntax::token::{Token, TokenKind};
use mago_syntax_core::input::Input;

#[derive(Clone, Copy)]
pub(super) struct Reordered {
    methods: bool,
    attributes: bool,
}

impl Reordered {
    pub(super) const fn by(style: &FormatSettings) -> Self {
        Self {
            methods: style.sort_class_methods,
            attributes: !matches!(style.attributes_order, SortOrder::Preserve),
        }
    }
}

#[derive(PartialEq, Eq)]
pub(super) struct Meaning {
    pub(super) code: u64,
    pub(super) comments: Vec<u64>,
}

impl Meaning {
    pub(super) fn of(
        file: &File,
        program: &Program<'_>,
        lexer: LexerSettings,
        reordered: Reordered,
    ) -> Self {
        let mut tokens = Vec::new();
        let mut comments = Vec::new();
        let mut lexer = Lexer::new(Input::from_file(file), lexer);
        while let Some(Ok(token)) = lexer.advance() {
            if token.kind.is_comment() {
                comments.extend(words(token.value).map(hash_of));
            } else if !token.kind.is_trivia() {
                tokens.push(token);
            }
        }
        comments.sort_unstable();
        let mut reader = Reader {
            tokens: &tokens,
            reordered,
        };
        let mut code = Vec::new();
        reader.node(Node::Program(program), &mut code);
        Self {
            code: hash_of(code),
            comments,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Likeness {
    Same,
    ButCommas,
    Unclear,
}

pub(super) fn likeness(before: &File, after: &File, settings: LexerSettings) -> Likeness {
    let mut before = Tokens::of(before, settings);
    let mut after = Tokens::of(after, settings);
    loop {
        match (before.next(), after.next()) {
            (Some(left), Some(right)) if is_the_same(&left, &right) => {}
            (None, None) => break,
            _ => return Likeness::Unclear,
        }
    }
    let is_read = !before.is_broken && !after.is_broken;
    if !is_read || before.comments.finish() != after.comments.finish() {
        Likeness::Unclear
    } else if before.commas == after.commas {
        Likeness::Same
    } else {
        Likeness::ButCommas
    }
}

struct Tokens<'src> {
    lexer: Lexer<'src>,
    comments: DefaultHasher,
    held: Option<Token<'src>>,
    last: Option<TokenKind>,
    commas: Vec<usize>,
    given: usize,
    is_broken: bool,
}

impl<'src> Tokens<'src> {
    fn of(file: &'src File, settings: LexerSettings) -> Self {
        Self {
            lexer: Lexer::new(Input::from_file(file), settings),
            comments: DefaultHasher::new(),
            held: None,
            last: None,
            commas: Vec::new(),
            given: 0,
            is_broken: false,
        }
    }

    fn read(&mut self) -> Option<Token<'src>> {
        if let Some(held) = self.held.take() {
            return Some(held);
        }
        loop {
            let token = self.lexer.advance()?;
            let Ok(token) = token else {
                self.is_broken = true;
                return None;
            };
            if token.kind.is_comment() {
                for word in words(token.value) {
                    word.hash(&mut self.comments);
                }
            } else if !token.kind.is_trivia() {
                return Some(token);
            }
        }
    }
}

impl<'src> Iterator for Tokens<'src> {
    type Item = Token<'src>;

    fn next(&mut self) -> Option<Self::Item> {
        let mut token = self.read()?;
        let follows_an_item = self.last.is_some_and(|last| {
            !matches!(
                last,
                TokenKind::Comma
                    | TokenKind::LeftParenthesis
                    | TokenKind::LeftBracket
                    | TokenKind::LeftBrace
            )
        });
        if token.kind == TokenKind::Comma && follows_an_item {
            match self.read() {
                Some(next) if closes_a_list(next.kind) => {
                    self.commas.push(self.given);
                    token = next;
                }
                next => self.held = next,
            }
        }
        self.given += 1;
        self.last = Some(token.kind);
        Some(token)
    }
}

const fn closes_a_list(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::RightParenthesis | TokenKind::RightBracket | TokenKind::RightBrace
    )
}

fn is_the_same(left: &Token<'_>, right: &Token<'_>) -> bool {
    left.kind == right.kind
        && (left.value == right.value
            || left.kind == TokenKind::LiteralString
                && plain(left.value)
                    .zip(plain(right.value))
                    .is_some_and(|(left, right)| left == right))
}

fn plain(string: &[u8]) -> Option<&[u8]> {
    let (b'"' | b'\'', rest) = string.split_first()? else {
        return None;
    };
    let (_, text) = rest.split_last()?;
    let needs_care = |byte: &u8| matches!(byte, b'\\' | b'$' | b'"' | b'\'');
    (!text.iter().any(needs_care)).then_some(text)
}

fn words(comment: &[u8]) -> impl Iterator<Item = &[u8]> {
    comment
        .split(u8::is_ascii_whitespace)
        .map(|word| {
            let mark = |byte: &u8| matches!(byte, b'/' | b'*' | b'#');
            let start = word.iter().position(|byte| !mark(byte));
            let end = word.iter().rposition(|byte| !mark(byte));
            let kept = start
                .zip(end)
                .and_then(|(start, end)| word.get(start..=end));
            kept.unwrap_or_default()
        })
        .filter(|word| !word.is_empty())
}

fn holds_variable(string: &LiteralString<'_>) -> bool {
    let mut is_escaped = false;
    string.kind == LiteralStringKind::DoubleQuoted
        && string.raw.array_windows().any(|[mark, name]| {
            let is_variable = !is_escaped && *mark == b'$' && !name.is_ascii();
            is_escaped = !is_escaped && *mark == b'\\';
            is_variable
        })
}

pub(super) fn with_unix_lines(text: &[u8]) -> Vec<u8> {
    let mut lines = Vec::with_capacity(text.len());
    for line in text.split_inclusive(|byte| *byte == b'\n') {
        lines.extend_from_slice(line.strip_suffix(b"\r\n").unwrap_or(line));
        if line.ends_with(b"\r\n") {
            lines.push(b'\n');
        }
    }
    lines
}

fn hash_of(value: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

struct Reader<'a, 'src> {
    tokens: &'a [Token<'src>],
    reordered: Reordered,
}

#[derive(Default)]
struct Pending {
    imports: Vec<u64>,
    modifiers: Vec<u64>,
    attributes: Vec<u64>,
}

impl Pending {
    fn flush(&mut self, reordered: Reordered, into: &mut Vec<u64>) {
        self.imports.sort_unstable();
        self.modifiers.sort_unstable();
        if reordered.attributes {
            self.attributes.sort_unstable();
        }
        into.append(&mut self.imports);
        into.append(&mut self.attributes);
        into.append(&mut self.modifiers);
    }
}

impl Reader<'_, '_> {
    fn next_before(&mut self, offset: u32) -> Option<Token<'_>> {
        let (token, rest) = self.tokens.split_first()?;
        (token.start.offset < offset).then(|| {
            self.tokens = rest;
            *token
        })
    }

    fn skip(&mut self, offset: u32) {
        while self.next_before(offset).is_some() {}
    }

    fn at_the_end_of_a_list(&self) -> bool {
        self.tokens
            .iter()
            .find(|token| token.kind != TokenKind::Comma)
            .is_none_or(|token| {
                matches!(
                    token.kind,
                    TokenKind::RightParenthesis
                        | TokenKind::RightBracket
                        | TokenKind::RightBrace
                        | TokenKind::EqualGreaterThan
                )
            })
    }

    fn read(&mut self, offset: u32, into: &mut Vec<u64>) {
        while let Some(token) = self.next_before(offset) {
            let (kind, value) = (token.kind, hash_of(token.value));
            match kind {
                TokenKind::LeftParenthesis
                | TokenKind::RightParenthesis
                | TokenKind::Semicolon
                | TokenKind::CloseTag
                | TokenKind::OpenTag
                | TokenKind::ShortOpenTag => {}
                TokenKind::Comma if self.at_the_end_of_a_list() => {}
                _ if kind.is_keyword() || kind.is_cast() => into.push(hash_of(discriminant(&kind))),
                _ => into.push(hash_of((discriminant(&kind), value))),
            }
        }
    }

    fn node(&mut self, node: Node<'_, '_>, into: &mut Vec<u64>) {
        let end = node.span().end.offset;
        match node {
            Node::Terminator(_) | Node::OpeningTag(_) | Node::ClosingTag(_) => {}
            Node::LiteralString(string) => {
                let value = string.value.unwrap_or(string.raw);
                into.push(hash_of(("string", value, holds_variable(string))));
            }
            Node::DocumentString(document) => {
                let mut parts = vec![hash_of((
                    document.kind == DocumentKind::Nowdoc,
                    document.prefix.is_some(),
                ))];
                for part in &document.parts {
                    if let StringPart::Literal(literal) = part {
                        self.skip(literal.span.end.offset);
                        parts.push(hash_of(literal.raw));
                    } else {
                        self.node(Node::StringPart(part), &mut parts);
                    }
                }
                into.push(hash_of(("document", parts)));
            }
            Node::Statement(Statement::Use(import)) => imported(&import.items, into),
            Node::Hint(hint) => {
                let mut members = Vec::new();
                self.hint(hint, &mut members);
                members.sort_unstable();
                into.push(hash_of(("hint", members)));
            }
            Node::TraitUse(node)
                if matches!(node.specification, TraitUseSpecification::Abstract(_)) =>
            {
                for name in &node.trait_names {
                    into.push(hash_of(("trait", name.value())));
                }
            }
            Node::AttributeList(list) => {
                for attribute in &list.attributes {
                    self.skip(attribute.start_offset());
                    self.node(Node::Attribute(attribute), into);
                }
            }
            Node::Inline(inline) => {
                let text = if self.tokens.len() <= 1 {
                    inline.value.trim_ascii_end()
                } else {
                    inline.value
                };
                if !text.is_empty() {
                    into.push(hash_of(("inline", with_unix_lines(text))));
                }
            }
            _ => self.children(node, into),
        }
        self.skip(end);
    }

    fn children(&mut self, node: Node<'_, '_>, into: &mut Vec<u64>) {
        let mut children = Vec::new();
        node.visit_children(|child| children.push(child));
        children.sort_by_key(|child| start_of(*child));
        while let Some(Node::ArrayElement(ArrayElement::Missing(_))) = children.last() {
            _ = children.pop();
        }
        let mut parts = Vec::new();
        let mut pending = Pending::default();
        let operator = chain(node);
        for child in children {
            let list = match child {
                Node::Modifier(_) => &mut pending.modifiers,
                Node::AttributeList(_) => &mut pending.attributes,
                Node::Statement(Statement::Use(_)) => &mut pending.imports,
                _ => {
                    let mut found = Vec::new();
                    self.read(start_of(child), &mut found);
                    match (operator, child) {
                        (Some(operator), Node::Expression(operand)) => {
                            self.operands(operand, operator, &mut found);
                        }
                        _ => self.node(child, &mut found),
                    }
                    if !found.is_empty() {
                        pending.flush(self.reordered, &mut parts);
                        parts.append(&mut found);
                    }
                    continue;
                }
            };
            self.node(child, list);
        }
        pending.flush(self.reordered, &mut parts);
        self.read(node.span().end.offset, &mut parts);
        if self.reordered.methods
            && matches!(
                node,
                Node::Class(_)
                    | Node::AnonymousClass(_)
                    | Node::Interface(_)
                    | Node::Trait(_)
                    | Node::Enum(_)
            )
        {
            parts.sort_unstable();
        }
        match node {
            Node::ArgumentList(_) | Node::PartialArgumentList(_) if parts.is_empty() => {}
            Node::Expression(_)
            | Node::Statement(_)
            | Node::ClassLikeMember(_)
            | Node::Parenthesized(_)
            | Node::BinaryOperator(_) => into.append(&mut parts),
            _ => into.push(hash_of((node.kind(), parts))),
        }
    }

    fn operands(&mut self, operand: &Expression<'_>, operator: Chain, into: &mut Vec<u64>) {
        let mut bare = operand;
        while let Expression::Parenthesized(inner) = bare {
            bare = inner.expression;
        }
        match bare {
            Expression::Binary(binary) if chain(Node::Binary(binary)) == Some(operator) => {
                self.operands(binary.lhs, operator, into);
                self.read(binary.rhs.start_offset(), into);
                self.operands(binary.rhs, operator, into);
                self.skip(operand.end_offset());
            }
            _ => self.node(Node::Expression(operand), into),
        }
    }

    fn hint(&mut self, hint: &Hint<'_>, into: &mut Vec<u64>) {
        match hint {
            Hint::Parenthesized(inner) => self.hint(inner.hint, into),
            Hint::Nullable(inner) => {
                into.push(hash_of("null"));
                self.hint(inner.hint, into);
            }
            Hint::Union(union) => {
                self.hint(union.left, into);
                self.hint(union.right, into);
            }
            Hint::Null(_) => into.push(hash_of("null")),
            Hint::Intersection(_) => {
                let mut members = Vec::new();
                self.intersection(hint, &mut members);
                into.push(hash_of(("intersection", members)));
            }
            Hint::Identifier(name) => into.push(hash_of(name.value())),
            _ => {
                self.skip(hint.start_offset());
                while let Some(token) = self.next_before(hint.end_offset()) {
                    into.push(hash_of(token.value.to_ascii_lowercase()));
                }
            }
        }
    }

    fn intersection(&mut self, hint: &Hint<'_>, into: &mut Vec<u64>) {
        match hint {
            Hint::Intersection(both) => {
                self.intersection(both.left, into);
                self.intersection(both.right, into);
            }
            Hint::Parenthesized(inner) => self.intersection(inner.hint, into),
            _ => self.hint(hint, into),
        }
    }
}

fn start_of(node: Node<'_, '_>) -> u32 {
    let (Node::ClassLikeMember(ClassLikeMember::Constant(constant))
    | Node::ClassLikeConstant(constant)) = node
    else {
        return node.start_offset();
    };
    constant
        .attribute_lists
        .first()
        .map_or_else(|| constant.start_offset(), HasSpan::start_offset)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Chain {
    And,
    Or,
    Concat,
}

const fn chain(node: Node<'_, '_>) -> Option<Chain> {
    let Node::Binary(binary) = node else {
        return None;
    };
    match binary.operator {
        BinaryOperator::And(_) | BinaryOperator::LowAnd(_) => Some(Chain::And),
        BinaryOperator::StringConcat(_) => Some(Chain::Concat),
        BinaryOperator::Or(_) | BinaryOperator::LowOr(_) => Some(Chain::Or),
        _ => None,
    }
}

fn imported(items: &UseItems<'_>, into: &mut Vec<u64>) {
    let before = into.len();
    let mut add = |space: Option<&[u8]>, kind: Option<&UseType<'_>>, item: &UseItem<'_>| {
        let mut name = space.unwrap_or_default().to_vec();
        if space.is_some() {
            name.push(b'\\');
        }
        name.extend_from_slice(item.name.value());
        let name = name.strip_prefix(b"\\").unwrap_or(&name);
        let alias = item.alias.as_ref().map(|alias| alias.identifier.value);
        into.push(hash_of(("use", kind.map(discriminant), name, alias)));
    };
    match items {
        UseItems::Sequence(list) => {
            for item in &list.items {
                add(None, None, item);
            }
        }
        UseItems::TypedSequence(list) => {
            for item in &list.items {
                add(None, Some(&list.r#type), item);
            }
        }
        UseItems::TypedList(list) => {
            for item in &list.items {
                add(Some(list.namespace.value()), Some(&list.r#type), item);
            }
        }
        UseItems::MixedList(list) => {
            for entry in &list.items {
                add(
                    Some(list.namespace.value()),
                    entry.r#type.as_ref(),
                    &entry.item,
                );
            }
        }
    }
    if into.len() == before {
        into.push(hash_of("an empty group of imports"));
    }
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use mago_allocator::LocalArena;
    use mago_syntax::parser::parse_file_with_settings;
    use mago_syntax::settings::ParserSettings;

    use super::*;

    const AS_WRITTEN: Reordered = Reordered {
        methods: false,
        attributes: false,
    };

    fn meaning(code: &str, reordered: Reordered) -> Meaning {
        let text = format!("<?php\n{code}\n");
        let file = File::ephemeral(Cow::Borrowed(b"a.php"), Cow::Owned(text.into_bytes()));
        let arena = LocalArena::new();
        let settings = ParserSettings::default();
        let program = parse_file_with_settings(&arena, &file, settings);
        assert!(program.errors.is_empty(), "{code}: {:?}", program.errors);
        Meaning::of(&file, program, settings.lexer, reordered)
    }

    fn alike(left: &str, right: &str) -> Likeness {
        let [left, right] = [left, right].map(|code| {
            let text = format!("<?php\n{code}\n");
            File::ephemeral(Cow::Borrowed(b"a.php"), Cow::Owned(text.into_bytes()))
        });
        likeness(&left, &right, ParserSettings::default().lexer)
    }

    fn same(left: &str, right: &str) -> bool {
        let is_same = meaning(left, AS_WRITTEN) == meaning(right, AS_WRITTEN);
        assert!(
            is_same || alike(left, right) == Likeness::Unclear,
            "{left}\n{right}"
        );
        is_same
    }

    #[test]
    fn the_same_tokens_need_no_closer_look() {
        for (left, right, expected) in [
            ("$a=f(1,2);", "$a = f(\n    1, 2\n);", Likeness::Same),
            (
                "$a=[1,2];",
                "$a = [\n    1,\n    2,\n];",
                Likeness::ButCommas,
            ),
            ("f([1,], 2);", "f([1], 2,);", Likeness::ButCommas),
            ("$a = \"it\";", "$a = 'it';", Likeness::Same),
            ("// one\n// two\na();", "/* one two */ a();", Likeness::Same),
            ("$a = \"a\\n\";", "$a = 'a\\n';", Likeness::Unclear),
            ("$a = \"it's\";", "$a = 'it\\'s';", Likeness::Unclear),
            ("[, $a] = $b;", "[$a] = $b;", Likeness::Unclear),
            ("[$a, , ] = $b;", "[$a] = $b;", Likeness::Unclear),
            ("$a = ($b);", "$a = $b;", Likeness::Unclear),
            ("a();", "a(); // one", Likeness::Unclear),
            ("a();", "// a();", Likeness::Unclear),
            ("$a = 'b';", "$a = 'c';", Likeness::Unclear),
            ("a();", "a(); 'b", Likeness::Unclear),
        ] {
            assert_eq!(alike(left, right), expected, "{left}\n{right}");
        }
    }

    #[test]
    fn another_layout_means_the_same() {
        for (left, right) in [
            ("$a=[1,2];", "$a = [\n    1,\n    2,\n];"),
            ("[$a, , ,] = $b;", "[$a] = $b;"),
            ("$a = ($b);", "$a = $b;"),
            ("$a = $b && ($c && $d);", "$a = $b && $c && $d;"),
            ("$a = $b . ($c . $d);", "$a = $b . $c . $d;"),
            ("$a = TRUE;", "$a = true;"),
            ("$a = new A;", "$a = new A();"),
            ("$a = \"it\";", "$a = 'it';"),
            ("$a = \"it's\";", "$a = 'it\\'s';"),
            ("use B; use A;", "use A;\nuse B;"),
            ("use A\\{C, B as D};", "use A\\B as D;\nuse A\\C;"),
            (
                "use function A\\{c, b};",
                "use function A\\b;\nuse function A\\c;",
            ),
            (
                "class A { static public function b(string|null $a) {} }",
                "class A { public static function b(null|string $a) {} }",
            ),
            (
                "class A { use B, C; }",
                "class A {\n    use B;\n    use C;\n}",
            ),
            ("function a(?int $b) {}", "function a(null|int $b) {}"),
            (
                "function a(String $b, ?Int $c): Void {}",
                "function a(string $b, ?int $c): void {}",
            ),
            ("match ($a) { 1, 2 => 3 };", "match ($a) { 1, 2, => 3, };"),
            (
                "$a = <<<EOF\none\n  two\nEOF;",
                "$a = <<<EOF\n    one\n      two\n    EOF;",
            ),
            ("// one\n// two", "/* one two */"),
            ("a(); ?>\n", "a();"),
        ] {
            assert!(same(left, right), "{left}\n{right}");
        }
    }

    #[test]
    fn a_changed_program_means_something_else() {
        for (left, right) in [
            ("$a = [1, 2];", "$a = [2, 1];"),
            ("[, $a] = $b;", "[$a] = $b;"),
            ("$a = $b - ($c - $d);", "$a = $b - $c - $d;"),
            ("$a = ($b + $c) * $d;", "$a = $b + $c * $d;"),
            ("$a = $b && ($c || $d);", "$a = $b && $c || $d;"),
            ("$a = $b and $c;", "$a = $b && $c;"),
            ("$a = 'b';", "$a = 'c';"),
            ("$a = \"\\n\";", "$a = '\\n';"),
            ("use A;", "use A as B;"),
            ("use A;", "use function A;"),
            ("use A; b(); use C;", "use A; use C; b();"),
            ("use A\\{};", ""),
            ("use function A\\{}; b();", "b();"),
            ("function a(int $b) {}", "function a(?int $b) {}"),
            ("function a(&$b) {}", "function a($b) {}"),
            ("function a(Foo $b) {}", "function a(Bar $b) {}"),
            ("function a(int $b) {}", "function a(float $b) {}"),
            ("function a(...$b) {}", "function a($b) {}"),
            (
                "class A { public function b() {} }",
                "class A { private function b() {} }",
            ),
            (
                "class A { function b() {} function c() {} }",
                "class A { function c() {} function b() {} }",
            ),
            ("#[A] #[B] class C {}", "#[B] #[A] class C {}"),
            ("$a = <<<EOF\none\nEOF;", "$a = <<<EOF\n one\nEOF;"),
            ("$a = <<<EOF\n  one\n  EOF;", "$a = <<<EOF\n  one\nEOF;"),
            ("$a = <<<EOF\none\nEOF;", "$a = <<<'EOF'\none\nEOF;"),
            ("$a = \"b\r\n$c\";", "$a = \"b\n$c\";"),
            ("if ($a) b(); c();", "if ($a) { b(); c(); }"),
            ("return; $a;", "return $a;"),
            ("?>\n<p>\n<?php", "?>\n<b>\n<?php"),
            ("// one\na();", "a();"),
            ("// one\na();", "// two\na();"),
        ] {
            assert!(!same(left, right), "{left}\n{right}");
        }
    }

    #[test]
    fn a_config_that_sorts_may_move_members_and_attributes() {
        let sorted = Reordered {
            methods: true,
            attributes: true,
        };
        for (left, right) in [
            (
                "class A { function b() {} function c() {} }",
                "class A { function c() {} function b() {} }",
            ),
            ("#[A] #[B] class C {}", "#[B] #[A] class C {}"),
            ("#[A, B] class C {}", "#[B] #[A] class C {}"),
            (
                "class D { #[A] #[B] const C = 1; }",
                "class D { #[B] #[A] const C = 1; }",
            ),
        ] {
            assert!(meaning(left, sorted) == meaning(right, sorted), "{left}");
        }
        assert!(
            meaning("class A { function b() {} }", sorted)
                != meaning("class A { function c() {} }", sorted)
        );
    }
}

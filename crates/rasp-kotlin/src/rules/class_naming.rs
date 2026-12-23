use std::sync::LazyLock;

use regex::Regex;

use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{
    CLASS, DOT_QUALIFIED_EXPRESSION, IDENTIFIER, IMPORT_DIRECTIVE, KindSet, OBJECT_DECLARATION,
};
use crate::tree::{Node, Tree};

static UPPERCASE_LETTER: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"^[\p{Lu}--[\x{1c89}\x{a7cb}\x{a7cc}\x{a7da}\x{a7dc}\x{10d50}-\x{10d65}]]$").ok()
});
static LOWERCASE_LETTER: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[\p{Ll}--[\x{1c8a}\x{a7cd}\x{a7db}\x{10d70}-\x{10d85}]]$").ok());

const KEYWORDS: &[&str] = &[
    "abstract",
    "actual",
    "all",
    "annotation",
    "as",
    "break",
    "by",
    "catch",
    "class",
    "companion",
    "const",
    "constructor",
    "context",
    "continue",
    "contract",
    "crossinline",
    "data",
    "delegate",
    "do",
    "dynamic",
    "else",
    "enum",
    "error",
    "expect",
    "external",
    "false",
    "field",
    "file",
    "final",
    "finally",
    "for",
    "fun",
    "get",
    "if",
    "import",
    "in",
    "infix",
    "init",
    "inline",
    "inner",
    "interface",
    "internal",
    "is",
    "lateinit",
    "noinline",
    "null",
    "object",
    "open",
    "operator",
    "out",
    "override",
    "package",
    "param",
    "private",
    "property",
    "protected",
    "public",
    "receiver",
    "reified",
    "return",
    "sealed",
    "set",
    "setparam",
    "super",
    "suspend",
    "tailrec",
    "this",
    "throw",
    "true",
    "try",
    "typealias",
    "typeof",
    "val",
    "value",
    "var",
    "vararg",
    "when",
    "where",
    "while",
];

#[derive(Default)]
pub struct ClassNamingRule {
    allow_backticks: bool,
}

fn is_letter(class: &LazyLock<Option<Regex>>, character: char) -> bool {
    class
        .as_ref()
        .is_some_and(|regex| regex.is_match(character.encode_utf8(&mut [0; 4])))
}

fn is_upper(character: char) -> bool {
    if character.is_ascii() {
        character.is_ascii_uppercase()
    } else {
        is_letter(&UPPERCASE_LETTER, character)
    }
}

pub(super) fn is_lower(character: char) -> bool {
    if character.is_ascii() {
        character.is_ascii_lowercase()
    } else {
        is_letter(&LOWERCASE_LETTER, character)
    }
}

fn is_upper_or_digit(character: char) -> bool {
    character.is_ascii_digit() || is_upper(character)
}

pub(super) fn is_letter_or_digit(character: char) -> bool {
    is_upper_or_digit(character) || is_lower(character)
}

pub(super) fn is_name(name: &str, first: fn(char) -> bool, rest: fn(char) -> bool) -> bool {
    let mut characters = name.chars();
    characters.next().is_some_and(first) && characters.all(rest)
}

pub(super) fn is_pascal_case(name: &str) -> bool {
    is_name(name, is_upper, is_letter_or_digit)
}

pub(super) fn is_camel_case(name: &str) -> bool {
    is_name(name, is_lower, is_letter_or_digit)
}

pub(super) fn is_upper_snake_case(name: &str) -> bool {
    is_name(name, is_upper, |character| {
        character == '_' || is_upper_or_digit(character)
    })
}

pub(super) fn without_backticks(name: &str) -> &str {
    name.strip_prefix('`')
        .and_then(|name| name.strip_suffix('`'))
        .unwrap_or(name)
}

pub(super) fn is_backticked(name: &str) -> bool {
    let line_end = ['\n', '\r', '\u{85}', '\u{2028}', '\u{2029}'];
    name.strip_prefix('`')
        .and_then(|name| name.strip_suffix('`'))
        .is_some_and(|name| !name.contains(line_end))
}

pub(super) fn is_keyword(name: &str) -> bool {
    KEYWORDS.binary_search(&without_backticks(name)).is_ok()
}

fn imports_junit_jupiter(tree: &Tree, import: Node) -> bool {
    tree.find_child(import, DOT_QUALIFIED_EXPRESSION)
        .is_some_and(|name| tree.text(name).starts_with("org.junit.jupiter.api"))
}

impl Rule for ClassNamingRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[IMPORT_DIRECTIVE, CLASS, OBJECT_DECLARATION])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        let kind = tree.kind(node);
        if kind == IMPORT_DIRECTIVE {
            self.allow_backticks = self.allow_backticks || imports_junit_jupiter(tree, node);
        }
        if !matches!(kind, CLASS | OBJECT_DECLARATION) {
            return Ok(());
        }
        let Some(identifier) = tree.find_child(node, IDENTIFIER) else {
            return Ok(());
        };
        let name = tree.leaf_text(identifier);
        if !is_pascal_case(name)
            && !(self.allow_backticks && is_backticked(name))
            && !is_keyword(name)
        {
            emitter.report(
                tree.start(identifier),
                "Class or object name should start with an uppercase letter and use camel case",
            );
        }
        Ok(())
    }
}

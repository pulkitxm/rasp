use std::borrow::Cow;

use indexmap::IndexMap;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::language::Language;
use crate::cops::rspec::scope::body_statements;
use crate::cops::shared::configurable_naming::is_listed;
use crate::kind::Kind;
use crate::ruby_regex::Regexp;
use crate::util::{signed, str_text};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    make: |cx| Box::new(IndexedLet::new(cx)),
    ..CopDef::new("RSpec/IndexedLet")
};

crate::regexes! {
    INDEX_AT_END = r"_?\d+$";
    INDEX = r"\d+";
}

struct IndexedLet {
    allowed: Vec<String>,
    patterns: Option<Vec<Regexp>>,
}

fn let_name<'a>(language: &Language, node: Node<'a>) -> Option<Cow<'a, str>> {
    if !language.is_let(node) {
        return None;
    }
    let name = node.send_node().unwrap_or(node).first_argument()?;
    match name.kind() {
        Kind::Sym => name.sym(0).map(Cow::Borrowed),
        Kind::Str => Some(str_text(name)),
        _ => None,
    }
}

impl IndexedLet {
    fn new(cx: &Cx<'_>) -> Self {
        let both = |key: &str| {
            let mut values = cx.all.for_cop("Naming/VariableNumber").strings(key);
            values.extend(cx.config.strings(key));
            values
        };
        Self {
            allowed: both("AllowedIdentifiers"),
            patterns: both("AllowedPatterns")
                .iter()
                .map(|pattern| Regexp::compile(pattern, "").ok())
                .collect(),
        }
    }

    fn is_allowed(&self, name: &str) -> bool {
        let matches = |patterns: &Vec<Regexp>| patterns.iter().any(|own| own.is_match(name));
        is_listed(&self.allowed, name) || self.patterns.as_ref().is_some_and(matches)
    }
}

impl<'a> Cop<'a> for IndexedLet {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let language = Language::of(cx);
        if !language.is_spec_group(node) {
            return;
        }
        let mut groups: IndexMap<String, Vec<(Node<'a>, String)>> = IndexMap::new();
        for child in body_statements(node) {
            let Some(name) = let_name(language, child).filter(|name| INDEX_AT_END.is_match(name))
            else {
                continue;
            };
            if self.patterns.is_none() {
                cx.abort();
                return;
            }
            if let Some(index) = INDEX.find(&name).filter(|_| !self.is_allowed(&name)) {
                let stem = INDEX.replace_all(&name, |_| String::new());
                let index = index.as_str().to_owned();
                groups.entry(stem).or_default().push((child, index));
            }
        }
        let max = cx.config.int("Max").unwrap_or(1);
        let indexed = groups.into_values().filter(|lets| signed(lets.len()) > max);
        for (declaration, index) in indexed.flatten() {
            let message = format!(
                "This `let` statement uses `{index}` in its name. \
                 Please give it a meaningful name."
            );
            cx.offense(declaration, message);
        }
    }
}

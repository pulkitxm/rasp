use std::borrow::Cow;

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::rspec::call::is_static_call;
use crate::cops::shared::allowed_pattern::AllowedPatterns;
use crate::kind::Kind;
use crate::ruby_regex::Regexp;
use crate::util::str_text;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    make: |cx| Box::new(ContextWording::new(cx)),
    ..CopDef::new("RSpec/ContextWording")
};

crate::regexes! {
    SPECIAL = r"[\[\]{}()|\-*.\\?+^$# \n\t\f\v\r]";
}

struct ContextWording {
    allowed: AllowedPatterns,
    prefixes: Option<Vec<Regexp>>,
    message: String,
}

fn escape(text: &str) -> String {
    let mut escaped = String::new();
    for c in text.chars() {
        let letter = match c {
            '\n' => 'n',
            '\t' => 't',
            '\r' => 'r',
            '\u{c}' => 'f',
            '\u{b}' => 'v',
            other => other,
        };
        if SPECIAL.is_match(c.encode_utf8(&mut [0; 4])) {
            escaped.push('\\');
        }
        escaped.push(letter);
    }
    escaped
}

fn pattern_list(cx: &Cx<'_>, prefixes: &[String]) -> Vec<String> {
    let between_slashes = |text: String| match text.strip_prefix('"') {
        Some(rest) => format!("/{}/", rest.strip_suffix('"').unwrap_or(rest)),
        None => text,
    };
    ["AllowedPatterns", "IgnoredPatterns"]
        .into_iter()
        .filter_map(|key| cx.config.get(key)?.as_array())
        .flatten()
        .map(|pattern| between_slashes(pattern.inspect()))
        .chain(
            prefixes
                .iter()
                .map(|prefix| format!("/^{}\\b/", prefix.replace('/', "\\/"))),
        )
        .collect()
}

fn expected(mut patterns: Vec<String>) -> String {
    match patterns.pop() {
        None => "Current settings will always report an offense. Please add allowed words to \
                 `Prefixes` or `AllowedPatterns`."
            .to_owned(),
        Some(last) if patterns.is_empty() => {
            format!("Context description should match {last}.")
        }
        Some(last) => {
            let first = patterns.join(", ");
            format!("Context description should match {first}, or {last}.")
        }
    }
}

impl ContextWording {
    fn new(cx: &Cx<'_>) -> Self {
        let prefixes = cx.config.get("Prefixes").and_then(|list| list.as_array());
        let prefixes: Option<Vec<_>> = prefixes
            .unwrap_or_default()
            .iter()
            .map(|prefix| prefix.as_str().map(escape))
            .collect();
        Self {
            allowed: AllowedPatterns::new(cx),
            message: expected(pattern_list(cx, prefixes.as_deref().unwrap_or_default())),
            prefixes: prefixes.map(|prefixes| {
                prefixes
                    .iter()
                    .map(|prefix| Regexp::shared(&format!("^{prefix}\\b"), ""))
                    .collect()
            }),
        }
    }
}

fn description<'a>(node: Node<'a>) -> Option<Cow<'a, str>> {
    match node.kind() {
        Kind::Str => Some(str_text(node)),
        Kind::Dstr => node.dstr_value().map(Cow::Owned),
        Kind::Xstr => node
            .node(0)
            .filter(|first| first.is(Kind::Str))
            .map(str_text),
        _ => None,
    }
}

impl<'a> Cop<'a> for ContextWording {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let context = node
            .send_node()
            .filter(|call| is_static_call(*call, &["context", "shared_context"]))
            .and_then(Node::first_argument);
        let Some((context, text)) = context.and_then(|name| Some((name, description(name)?)))
        else {
            return;
        };
        let Some(prefixes) = &self.prefixes else {
            cx.abort();
            return;
        };
        if !self.allowed.matches(cx, &text) && !prefixes.iter().any(|prefix| prefix.is_match(&text))
        {
            cx.offense(context, self.message.clone());
        }
    }
}

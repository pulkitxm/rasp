use crate::ast::Node;
use crate::config::Value;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Sym, Kind::Send, Kind::Hash],
    methods: &["to_sym", "intern"],
    autocorrect: true,
    make: |_| Box::new(SymbolConversion),
    ..CopDef::new("Lint/SymbolConversion")
};

struct SymbolConversion;

fn inspect(name: &str) -> String {
    Value::Sym(name.to_owned()).inspect()
}

fn symbol(node: Node<'_>) -> &str {
    node.sym(0).unwrap_or_default()
}

fn text_of(node: Node<'_>) -> String {
    match node.kind() {
        Kind::Str => node.str_value().unwrap_or_default().to_owned(),
        Kind::Dstr => node.child_nodes().map(text_of).collect(),
        _ => node.source().to_owned(),
    }
}

fn conversion(receiver: Node<'_>) -> Option<String> {
    match receiver.kind() {
        Kind::Str => receiver.str_value().map(inspect),
        Kind::Sym => Some(inspect(symbol(receiver))),
        Kind::Dstr if receiver.is_heredoc() => None,
        Kind::Dstr if receiver.is_double_quoted() => Some(format!(":{}", receiver.source())),
        Kind::Dstr => Some(format!(":\"{}\"", text_of(receiver))),
        _ => None,
    }
}

fn is_properly_quoted(cx: &Cx<'_>, source: &str, value: &str) -> bool {
    (cx.is_style("strict") && (!source.contains(['\'', '"']) || value.ends_with('=')))
        || source == value
        || source.replace('"', "\\\"").replace('\'', "\"") == value
}

fn needs_quotes(key: Node<'_>) -> bool {
    let shown = inspect(symbol(key));
    shown.starts_with(":\"") || shown.ends_with('=')
}

fn report<'a>(cx: &Cx<'a>, node: Node<'a>, correction: &str, shown: &str) {
    let message = format!("Unnecessary symbol conversion; use `{shown}` instead.");
    cx.add(node, message, |fix| fix.replace(node, correction));
}

fn check_hash_key<'a>(cx: &Cx<'a>, key: Node<'a>, pair: Node<'a>) {
    let name = symbol(key);
    if !name.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_') {
        return;
    }
    let shown = inspect(name);
    let is_colon = pair.is_colon();
    let correction = if is_colon { &shown[1..] } else { &shown };
    if is_properly_quoted(cx, key.source(), correction) {
        return;
    }
    let suffix = if is_colon { ":" } else { "" };
    report(cx, key, correction, &format!("{correction}{suffix}"));
}

fn check_symbol<'a>(cx: &Cx<'a>, node: Node<'a>) {
    let shown = inspect(symbol(node));
    if cx.is_ignored_node(node) || is_properly_quoted(cx, node.source(), &shown) {
        return;
    }
    if let Some(parent) = node.parent() {
        let is_in_percent_array = parent.is(Kind::Array) && parent.is_percent_literal();
        if parent.is(Kind::Alias) || is_in_percent_array {
            return;
        }
        if parent.is(Kind::Pair) && parent.key() == Some(node) {
            check_hash_key(cx, node, parent);
            return;
        }
    }
    report(cx, node, &shown, &shown);
}

fn check_consistency<'a>(cx: &Cx<'a>, hash: Node<'a>) {
    let keys: Vec<_> = hash
        .pairs()
        .into_iter()
        .filter_map(|pair| Some((pair.key()?, pair)))
        .filter(|(key, _)| key.is(Kind::Sym))
        .collect();
    if !keys.iter().any(|(key, _)| needs_quotes(*key)) {
        for (key, pair) in keys {
            check_hash_key(cx, key, pair);
        }
        return;
    }
    for (key, pair) in keys {
        cx.ignore_node(key);
        let correction = format!("\"{}\"", symbol(key));
        if needs_quotes(key)
            || pair.is_value_omission()
            || is_properly_quoted(cx, key.source(), &correction)
        {
            continue;
        }
        let message = format!(
            "Symbol hash key should be quoted for consistency; use `{correction}:` instead."
        );
        cx.add(key, message, |fix| fix.replace(key, &correction));
    }
}

impl<'a> Cop<'a> for SymbolConversion {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        match node.kind() {
            Kind::Sym => check_symbol(cx, node),
            Kind::Hash => {
                if cx.is_style("consistent") {
                    check_consistency(cx, node);
                }
            }
            _ => {
                if let Some(correction) = node.receiver().and_then(conversion) {
                    report(cx, node, &correction, &correction);
                }
            }
        }
    }
}

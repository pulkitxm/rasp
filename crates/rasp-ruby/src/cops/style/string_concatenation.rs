use std::iter::successors;

use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::{inspect_str, str_text};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["+"],
    autocorrect: true,
    make: |_| Box::new(StringConcatenation::default()),
    ..CopDef::new("Style/StringConcatenation")
};

#[derive(Default)]
struct StringConcatenation<'a> {
    corrected: Vec<Node<'a>>,
}

crate::regexes! {
    ESCAPED = r#"\\|"|#\{|#@|#\$"#;
    LINE_END = r"\+\s*\n";
    OPEN_HASH = r"(?<!\\)(?:\\\\)*#\z";
}

fn is_plus(node: Node<'_>) -> bool {
    node.is(Kind::Send) && node.is_method("+")
}

fn is_str(node: Option<Node<'_>>) -> bool {
    node.is_some_and(|node| node.is(Kind::Str))
}

fn is_line_end_concatenation(node: Node<'_>) -> bool {
    is_str(node.receiver())
        && is_str(node.first_argument())
        && node.is_multiline()
        && LINE_END.is_match(node.source())
}

fn collect_parts<'a>(node: Option<Node<'a>>, parts: &mut Vec<Node<'a>>) {
    match node {
        Some(node) if is_plus(node) => {
            collect_parts(node.receiver(), parts);
            collect_parts(node.first_argument(), parts);
        }
        node => parts.extend(node),
    }
}

fn unquoted(literal: &str) -> &str {
    let mut chars = literal.chars();
    chars.next();
    chars.next_back();
    chars.as_str()
}

fn string_content(node: Node<'_>) -> String {
    let source = node.source();
    let is_quoted = node.loc_begin().is_some();
    if source == "__FILE__" && !node.parent().is_some_and(|parent| parent.is(Kind::Dstr)) {
        format!("#{{{source}}}")
    } else if is_quoted && source.starts_with('\'') {
        ESCAPED.replace_all(&str_text(node), |found| format!("\\{}", &found[0]))
    } else if is_quoted && source.starts_with('"') {
        unquoted(source).to_owned()
    } else {
        unquoted(&inspect_str(node)).to_owned()
    }
}

fn content(node: Node<'_>) -> String {
    match node.kind() {
        Kind::Str => string_content(node),
        Kind::Dstr | Kind::Begin => node.child_nodes().map(content).collect(),
        _ => format!("#{{{}}}", node.source()),
    }
}

fn replacement(parts: &[Node<'_>]) -> String {
    let mut out = String::new();
    for part in parts {
        let mut part = content(*part);
        if part == "\"" {
            part.insert(0, '\\');
        }
        if part.starts_with(['{', '@', '$']) && OPEN_HASH.is_match(&out) {
            out.insert(out.len() - 1, '\\');
        }
        out.push_str(&part);
    }
    format!("\"{out}\"")
}

impl<'a> StringConcatenation<'a> {
    fn is_inside_corrected(&self, node: Node<'a>) -> bool {
        node.ancestors()
            .any(|ancestor| self.corrected.iter().any(|other| other.same(ancestor)))
    }
}

impl<'a> Cop<'a> for StringConcatenation<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.child_count() != 3
            || !(is_str(node.receiver()) || is_str(node.first_argument()))
            || is_line_end_concatenation(node)
        {
            return;
        }
        let is_plus_parent = |node: &Node<'a>| node.parent().filter(|parent| is_plus(*parent));
        let topmost = successors(Some(node), is_plus_parent)
            .last()
            .unwrap_or(node);
        if topmost
            .descendants()
            .any(|child| child.is_any_str() && child.loc(LocKey::HeredocBody).is_some())
        {
            return;
        }
        let mut parts = Vec::new();
        collect_parts(Some(topmost), &mut parts);
        if cx.config.str("Mode") == Some("conservative") && !is_str(parts.first().copied()) {
            return;
        }
        let is_correctable = !parts.iter().any(|part| {
            part.is_multiline() || part.descendants().any(|child| child.is_any_block())
        });
        let is_corrected = is_correctable && !self.is_inside_corrected(topmost);
        cx.add(
            topmost,
            "Prefer string interpolation to string concatenation.",
            |fix| {
                if is_corrected {
                    fix.replace(topmost, replacement(&parts));
                    self.corrected.push(topmost);
                }
            },
        );
    }
}

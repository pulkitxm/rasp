use crate::ast::{Child, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::endless_method_body_help::{is_command_call, is_do_end_block};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::RubyStr;
use crate::util::by_whole_lines;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["private", "protected", "public", "module_function"],
    autocorrect: true,
    incompatible: &["Style/EndlessMethod", "Style/SingleLineMethods"],
    make: |_| Box::new(AccessModifierDeclarations),
    ..CopDef::new("Style/AccessModifierDeclarations")
};

const ATTRIBUTE_METHODS: &[&str] = &["attr", "attr_reader", "attr_writer", "attr_accessor"];

struct AccessModifierDeclarations;

fn has_symbols(node: Node<'_>) -> bool {
    let arguments = node.arguments();
    if let &[splat] = arguments.as_slice()
        && splat.is(Kind::Splat)
    {
        return splat.node(0).is_some_and(|value| {
            value.is_any(&[Kind::Const, Kind::Send])
                || (value.is(Kind::Array) && value.is_percent_literal_of("iI"))
        });
    }
    !arguments.is_empty() && arguments.iter().all(|argument| argument.is(Kind::Sym))
}

fn receiverless_call(node: Node<'_>) -> Option<Node<'_>> {
    match node.arguments().as_slice() {
        &[call] if call.is(Kind::Send) && call.receiver().is_none() => Some(call),
        _ => None,
    }
}

fn has_attribute(node: Node<'_>) -> bool {
    receiverless_call(node)
        .is_some_and(|call| call.is_method_in(ATTRIBUTE_METHODS) && call.has_arguments())
}

fn has_alias_method(node: Node<'_>) -> bool {
    receiverless_call(node)
        .is_some_and(|call| call.is_method("alias_method") && call.arguments().len() == 2)
}

fn is_allowed(cx: &Cx<'_>, node: Node<'_>) -> bool {
    !node.is_access_modifier()
        || node
            .parent()
            .is_some_and(|parent| parent.is(Kind::Pair) || parent.is_any_block())
        || (node.arguments().iter().any(|arg| arg.is(Kind::Splat)) && !has_symbols(node))
        || (cx.config.truthy("AllowModifiersOnSymbols") && has_symbols(node))
        || (cx.config.truthy("AllowModifiersOnAttrs") && has_attribute(node))
        || (cx.config.truthy("AllowModifiersOnAliasMethod") && has_alias_method(node))
}

fn corresponding_defs(node: Node<'_>) -> Vec<Node<'_>> {
    if !has_symbols(node) {
        return node.first_argument().into_iter().collect();
    }
    let arguments = node.arguments();
    let names: Vec<_> = arguments.iter().filter_map(|arg| arg.sym(0)).collect();
    let defs: Vec<_> = node
        .parent()
        .into_iter()
        .flat_map(Node::child_nodes)
        .filter(|child| child.is(Kind::Def) && names.contains(&child.method_name()))
        .collect();
    if defs.len() == names.len() {
        defs
    } else {
        Vec::new()
    }
}

fn is_followed_by_same_modifier(cx: &Cx<'_>, node: Node<'_>) -> bool {
    node.right_siblings()
        .into_iter()
        .filter_map(Child::node)
        .any(|sibling| {
            sibling.is(Kind::Send)
                && sibling.is_method(node.method_name())
                && sibling.has_arguments()
                && !is_allowed(cx, sibling)
                && !corresponding_defs(sibling).is_empty()
        })
}

fn grouped_defs(node: Node<'_>) -> Vec<Node<'_>> {
    node.right_siblings()
        .into_iter()
        .filter_map(Child::node)
        .take_while(|sibling| !sibling.is_bare_access_modifier_declaration())
        .filter(|sibling| sibling.is(Kind::Def))
        .collect()
}

fn is_unsafe_to_inline(cx: &Cx<'_>, body: Node<'_>) -> bool {
    if body.each_node().any(is_do_end_block) {
        return true;
    }
    let mut body = body;
    while body.is(Kind::Rescue) {
        let Some(inner) = body.body() else {
            return false;
        };
        body = inner;
    }
    let is_bare_not = body.is(Kind::Send) && body.is_prefix_not() && !body.is_parenthesized();
    cx.ruby < 40 && (is_bare_not || is_command_call(body))
}

fn is_offense(cx: &Cx<'_>, node: Node<'_>) -> bool {
    if cx.is_style("group") {
        let is_excluded = node
            .parent()
            .map_or_else(|| has_symbols(node), |parent| parent.is(Kind::If));
        return !is_excluded && node.has_arguments() && !is_followed_by_same_modifier(cx, node);
    }
    let defs = grouped_defs(node);
    !node.has_arguments()
        && !defs.is_empty()
        && !defs.iter().any(|def| {
            def.is_endless() && def.body().is_some_and(|body| is_unsafe_to_inline(cx, body))
        })
}

fn remove<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>) {
    if by_whole_lines(node, false).source().strip_ws() == node.source() {
        let with_comments = cx
            .comments_of(node)
            .into_iter()
            .fold(node.range(), |range, comment| range.join(comment.range));
        fix.remove(by_whole_lines(with_comments, true));
    } else {
        fix.remove(node);
    }
}

fn group<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>) {
    let defs = corresponding_defs(node);
    if defs.is_empty() {
        return;
    }
    let name = node.method_name();
    let comments = cx.comments_of(node);
    let parts: Vec<_> = comments
        .iter()
        .map(|comment| comment.text())
        .chain(defs.iter().map(|def| def.source()))
        .collect();
    let source = parts.join("\n");
    let bare_modifier = node
        .parent()
        .into_iter()
        .flat_map(Node::child_nodes)
        .find(|n| n.is(Kind::Send) && n.is_method(name) && !n.has_arguments());
    let class = node.ancestor_of(&[Kind::Class, Kind::Module, Kind::Sclass]);
    if let Some(modifier) = bare_modifier {
        fix.insert_after(modifier, format!("\n\n{source}"));
    } else if let Some(end) = class.and_then(Node::loc_end) {
        let newline = if end.begins_its_line() { "" } else { "\n" };
        fix.insert_before(end, format!("{newline}{name}\n\n{source}\n"));
    } else {
        fix.replace(node, format!("{name}\n\n{source}"));
        return;
    }
    for node in defs.into_iter().chain([node]) {
        remove(cx, fix, node);
    }
}

fn inline<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>) {
    if node.parent().is_some_and(|parent| parent.is(Kind::Begin)) {
        let Some(next) = node.right_sibling().node() else {
            cx.abort();
            return;
        };
        let end = cx
            .comments_of(next)
            .iter()
            .find(|comment| comment.line() < next.first_line())
            .map_or_else(|| next.begin_pos(), |comment| comment.range.begin_pos());
        fix.remove(cx.range(node.begin_pos(), end));
    } else {
        remove(cx, fix, node);
    }
    for def in grouped_defs(node) {
        fix.insert_before(def, format!("{} ", node.method_name()));
    }
}

impl<'a> Cop<'a> for AccessModifierDeclarations {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(selector) = node.loc_selector() else {
            return;
        };
        if is_allowed(cx, node) || !is_offense(cx, node) {
            return;
        }
        let (name, is_group) = (selector.source(), cx.is_style("group"));
        let verb = if is_group { "should not" } else { "should" };
        let message = format!("`{name}` {verb} be inlined in method definitions.");
        cx.add(selector, message, |fix| {
            if is_group {
                group(cx, fix, node);
            } else {
                inline(cx, fix, node);
            }
        });
    }
}

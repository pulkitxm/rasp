use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::each_to_for::correct_each_to_for;
use crate::cops::shared::for_to_each::correct_for_to_each;
use crate::kind::Kind;
use crate::source::{Range, RubyStr};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Numblock, Kind::Itblock, Kind::Block, Kind::For],
    autocorrect: true,
    incompatible: &[
        "Style/BlockDelimiters",
        "Style/RedundantBegin",
        "Style/ItBlockParameter",
    ],
    make: |_| Box::new(For),
    ..CopDef::new("Style/For")
};

struct For;

const IMPLICIT_PARAMETERS: &[&str] = &["_1", "_2", "_3", "_4", "_5", "_6", "_7", "_8", "_9", "it"];
const SCOPES: &[Kind] = &[
    Kind::Def,
    Kind::Defs,
    Kind::Class,
    Kind::Module,
    Kind::Sclass,
];
const SCOPES_AND_BLOCKS: &[Kind] = &[
    Kind::Def,
    Kind::Defs,
    Kind::Class,
    Kind::Module,
    Kind::Sclass,
    Kind::Block,
    Kind::Numblock,
    Kind::Itblock,
];

fn is_implicit_parameter(node: Node<'_>, for_node: Node<'_>) -> bool {
    let is_reference = match node.kind() {
        Kind::Lvar => node
            .sym(0)
            .is_some_and(|name| IMPLICIT_PARAMETERS.contains(&name)),
        Kind::Send => {
            node.is_method_in(IMPLICIT_PARAMETERS)
                && node.receiver().is_none()
                && !node.has_arguments()
        }
        _ => false,
    };
    is_reference
        && !node
            .ancestors()
            .take_while(|n| !n.same(for_node))
            .any(Node::is_any_block)
}

fn is_convertible_to_each(node: Node<'_>) -> bool {
    node.node(0).is_some_and(|variable| {
        variable
            .each_node()
            .all(|n| n.is_any(&[Kind::Lvasgn, Kind::Mlhs, Kind::Splat]))
    }) && !node
        .body()
        .is_some_and(|body| body.each_node().any(|n| is_implicit_parameter(n, node)))
}

fn is_convertible_to_for(node: Node<'_>) -> bool {
    if !node.is(Kind::Block) {
        return false;
    }
    let is_single_splat = matches!(node.arguments()[..], [arg] if arg.is(Kind::Restarg));
    !is_single_splat
        && node.args_node().is_none_or(|args| {
            args.descendants()
                .all(|n| n.is_any(&[Kind::Arg, Kind::Restarg, Kind::Mlhs]))
        })
}

fn innermost_scope<'a>(cx: &Cx<'a>, node: Node<'a>, kinds: &[Kind]) -> Option<Node<'a>> {
    node.ancestor_of(kinds).or(cx.root)
}

fn leaked_names<'a>(cx: &Cx<'a>, node: Node<'a>) -> Vec<&'a str> {
    let parameters = node.args_node().into_iter().flat_map(Node::descendants);
    let assignments = node
        .body()
        .into_iter()
        .flat_map(Node::each_node)
        .filter(|n| {
            n.is(Kind::Lvasgn)
                && innermost_scope(cx, *n, SCOPES_AND_BLOCKS).is_some_and(|scope| scope.same(node))
        });
    parameters
        .filter(|n| n.is_any(&[Kind::Arg, Kind::Restarg]))
        .chain(assignments)
        .filter_map(|n| n.sym(0))
        .collect()
}

fn is_leaked_variable_called_later<'a>(cx: &Cx<'a>, node: Node<'a>) -> bool {
    let names = leaked_names(cx, node);
    let (Some(area), Some(scope)) = (
        innermost_scope(cx, node, SCOPES_AND_BLOCKS),
        innermost_scope(cx, node, SCOPES),
    ) else {
        return false;
    };
    !names.is_empty()
        && area.descendants_of(&[Kind::Send]).any(|call| {
            call.begin_pos() >= node.end_pos()
                && names.contains(&call.method_name())
                && call.receiver().is_none()
                && !call.is_parenthesized()
                && innermost_scope(cx, call, SCOPES).is_some_and(|s| s.same(scope))
        })
}

fn is_correctable_to_for<'a>(cx: &Cx<'a>, node: Node<'a>, receiver: Node<'a>) -> bool {
    is_convertible_to_for(node)
        && !node
            .body()
            .is_some_and(|body| body.is_any(&[Kind::Rescue, Kind::Ensure]))
        && !receiver
            .each_node()
            .any(|n| n.is_any_block() && n.is_keywords())
        && !is_leaked_variable_called_later(cx, node)
}

fn offense_range<'a>(node: Node<'a>, selector: Range<'a>) -> Range<'a> {
    let range = node.range();
    if range.line() == selector.line() {
        return range;
    }
    let line = selector.src.line_range(selector.line());
    range.with_begin(line.begin_pos() + line.source().indentation())
}

impl<'a> Cop<'a> for For {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_each_style = cx.is_style("each");
        if node.is(Kind::For) {
            if is_each_style {
                cx.add(node, "Prefer `each` over `for`.", |fix| {
                    if is_convertible_to_each(node) && correct_for_to_each(fix, node).is_none() {
                        cx.abort();
                    }
                });
            }
            return;
        }
        let (false, Some(send), Some(receiver)) =
            (is_each_style, node.send_node(), node.receiver())
        else {
            return;
        };
        let Some(selector) = send.loc(LocKey::Selector) else {
            return;
        };
        if node.is_multiline()
            && node.is_method("each")
            && !send.has_arguments()
            && is_correctable_to_for(cx, node, receiver)
        {
            let range = offense_range(node, selector);
            cx.add(range, "Prefer `for` over `each`.", |fix| {
                if correct_each_to_for(fix, node, receiver).is_none() {
                    cx.abort();
                }
            });
        }
    }
}

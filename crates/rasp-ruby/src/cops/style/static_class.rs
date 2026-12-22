use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::visibility_help::node_visibility;
use crate::kind::Kind;
use crate::rewriter::Corrector;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Class],
    autocorrect: true,
    make: |_| Box::new(StaticClass),
    ..CopDef::new("Style/StaticClass")
};

struct StaticClass;

fn elements(body: Option<Node<'_>>) -> Vec<Node<'_>> {
    match body {
        None => Vec::new(),
        Some(body) if body.is(Kind::Begin) => body.child_nodes().collect(),
        Some(body) => vec![body],
    }
}

fn is_public(node: Node<'_>) -> bool {
    node_visibility(node) == "public"
}

fn is_convertible(node: Node<'_>) -> bool {
    match node.kind() {
        Kind::Defs => is_public(node),
        Kind::Send => node.is_method("extend"),
        Kind::Sclass => elements(node.body()).into_iter().all(|child| {
            is_public(child) && (child.is(Kind::Def) || child.kind().is_equals_asgn())
        }),
        kind => kind.is_equals_asgn(),
    }
}

fn is_defined_on_class(node: Node<'_>, class: Node<'_>) -> bool {
    !node.is_any(&[Kind::Defs, Kind::Sclass])
        || node.node(0).is_some_and(|target| {
            target.is(Kind::Self_)
                || class
                    .node(0)
                    .is_some_and(|name| target.is(Kind::Const) && target == name)
        })
}

fn is_instantiating(node: Node<'_>) -> bool {
    node.is_any(&[Kind::Send, Kind::Csend])
        && node.is_method_in(&["new", "allocate"])
        && node.receiver().is_none_or(|n| n.is(Kind::Self_))
}

impl<'a> Cop<'a> for StaticClass {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let elements = elements(node.body());
        if node.node(1).is_some()
            || elements.is_empty()
            || !elements.iter().all(|element| is_convertible(*element))
        {
            return;
        }
        let message = "Prefer modules to classes with only class methods.";
        cx.add(node, message, |fix| {
            let is_safe = elements
                .iter()
                .all(|element| is_defined_on_class(*element, node))
                && !node.descendants().any(is_instantiating);
            if is_safe && let (Some(keyword), Some(name)) = (node.loc_keyword(), node.loc_name()) {
                fix.replace(keyword, "module");
                fix.insert_after(name, "\nmodule_function\n");
                for element in elements {
                    correct_element(cx, fix, element);
                }
            }
        });
    }
}

fn correct_element<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>) {
    let Some(target) = node.node(0) else {
        return;
    };
    match (node.kind(), node.loc_name(), node.loc_keyword()) {
        (Kind::Defs, Some(name), _) => {
            fix.remove(cx.range(target.begin_pos(), name.begin_pos()));
        }
        (Kind::Sclass, _, Some(keyword)) => {
            fix.remove(cx.range(keyword.begin_pos(), target.end_pos()));
            if let Some(end) = node.loc_end() {
                fix.remove(end);
            }
        }
        _ => {}
    }
}

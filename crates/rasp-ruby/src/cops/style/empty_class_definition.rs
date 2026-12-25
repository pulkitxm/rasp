use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::spaces;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Casgn, Kind::Class],
    autocorrect: true,
    make: |_| Box::new(EmptyClassDefinition),
    ..CopDef::new("Style/EmptyClassDefinition")
};

struct EmptyClassDefinition;

const STATEMENTS: &[Kind] = &[
    Kind::Begin,
    Kind::Kwbegin,
    Kind::If,
    Kind::Case,
    Kind::CaseMatch,
    Kind::While,
    Kind::Until,
    Kind::For,
    Kind::Def,
    Kind::Defs,
    Kind::Class,
    Kind::Module,
    Kind::Sclass,
];

fn new_class_parent(node: Node<'_>) -> Option<Node<'_>> {
    let call = node.expression()?;
    let is_new = call.is(Kind::Send)
        && call.child_count() == 3
        && call.is_method("new")
        && call.receiver()?.is_global_const("Class");
    call.first_argument()
        .filter(|parent| is_new && parent.is(Kind::Const))
}

fn has_do_block_with_command_call(node: Node<'_>) -> bool {
    if node.is_any(STATEMENTS) {
        return false;
    }
    let Some(call) = node.send_node() else {
        return node.child_nodes().any(has_do_block_with_command_call);
    };
    (node.is_keywords() && call.has_arguments() && !call.is_parenthesized())
        || has_do_block_with_command_call(call)
}

fn check_assignment<'a>(cx: &Cx<'a>, node: Node<'a>, allowed: &[String]) {
    let (Some(parent), Some(name)) = (new_class_parent(node), node.loc_name()) else {
        return;
    };
    let parent = parent.source();
    if allowed.iter().any(|name| name == parent) {
        return;
    }
    cx.add(
        node,
        "Use the `class` keyword instead of `Class.new` to define an empty class.",
        |fix| {
            let name = name.with_begin(node.begin_pos()).source();
            let indentation = spaces(node.column());
            fix.replace(node, format!("class {name} < {parent}\n{indentation}end"));
        },
    );
}

fn check_class<'a>(cx: &Cx<'a>, node: Node<'a>, allowed: &[String]) {
    let Some((name, parent)) = node.node(0).zip(node.node(1)) else {
        return;
    };
    if node.body().is_some_and(|body| body.child_count() > 0)
        || allowed.iter().any(|name| name == parent.source())
        || has_do_block_with_command_call(parent)
    {
        return;
    }
    cx.add(
        node,
        "Use `Class.new` instead of the `class` keyword to define an empty class.",
        |fix| {
            fix.replace(
                node,
                format!("{} = Class.new({})", name.source(), parent.source()),
            );
        },
    );
}

impl<'a> Cop<'a> for EmptyClassDefinition {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let allowed = cx.config.strings("AllowedParentClasses");
        match (node.kind(), cx.style()) {
            (Kind::Casgn, "class_keyword" | "class_definition") => {
                check_assignment(cx, node, &allowed);
            }
            (Kind::Class, "class_new") => check_class(cx, node, &allowed),
            _ => {}
        }
    }
}

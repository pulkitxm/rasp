use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Super],
    autocorrect: true,
    make: |_| Box::new(SuperArguments),
    ..CopDef::new("Style/SuperArguments")
};

const MSG: &str = "Call `super` without arguments and parentheses when the signature is identical.";
const MSG_INLINE_BLOCK: &str = "Call `super` without arguments and parentheses when all \
                                positional and keyword arguments are forwarded.";

struct SuperArguments;

fn is_sending_to_super(block: Node<'_>, super_node: Node<'_>) -> bool {
    block.send_node().is_some_and(|call| {
        call.each_node()
            .any(|node| node.is(Kind::Super) && node == super_node)
    })
}

fn enclosing_def<'a>(super_node: Node<'a>) -> Option<Node<'a>> {
    for node in super_node.ancestors() {
        if node.is_any_block() && !is_sending_to_super(node, super_node) {
            return None;
        }
        if node.is_any_def() {
            return Some(node);
        }
    }
    None
}

fn passed_arguments<'a>(super_node: Node<'a>) -> Vec<Node<'a>> {
    super_node
        .arguments()
        .into_iter()
        .flat_map(|argument| {
            if argument.is(Kind::Hash) && !argument.is_braces() {
                argument.child_nodes().collect()
            } else {
                vec![argument]
            }
        })
        .collect()
}

fn is_reading(node: Option<Node<'_>>, name: Option<&str>) -> bool {
    node.is_some_and(|node| node.is(Kind::Lvar) && node.sym(0) == name)
}

fn is_same_keyword(argument: Node<'_>, passed: Node<'_>) -> bool {
    let (Some(key), Some(value)) = (passed.node(0), passed.node(1)) else {
        return false;
    };
    passed.is(Kind::Pair)
        && key.is(Kind::Sym)
        && value.is(Kind::Lvar)
        && key.source() == value.source()
        && argument.sym(0) == key.sym(0)
}

fn is_same_block(def: Node<'_>, argument: Node<'_>, passed: Node<'_>) -> bool {
    if !passed.is(Kind::BlockPass) {
        return false;
    }
    let name = argument.sym(0);
    let Some(value) = passed.node(0) else {
        return name.is_none();
    };
    value.child(0).sym() == name
        && value.child(0).node().is_none()
        && !def
            .each_node()
            .any(|node| node.is(Kind::Lvasgn) && node.sym(0) == name)
}

fn is_same<'a>(def: Node<'a>, argument: Node<'a>, passed: Node<'a>) -> bool {
    let name = argument.sym(0);
    match argument.kind() {
        Kind::Arg | Kind::Optarg => is_reading(Some(passed), name),
        Kind::Restarg => {
            (name.is_none() && passed.is(Kind::ForwardedRestarg))
                || (passed.is(Kind::Splat) && is_reading(passed.node(0), name))
        }
        Kind::Kwarg | Kind::Kwoptarg => is_same_keyword(argument, passed),
        Kind::Kwrestarg => {
            (name.is_none() && passed.is(Kind::ForwardedKwrestarg))
                || (passed.is(Kind::Kwsplat) && is_reading(passed.node(0), name))
        }
        Kind::Blockarg => is_same_block(def, argument, passed),
        Kind::ForwardArg => passed.is(Kind::ForwardedArgs),
        _ => false,
    }
}

impl<'a> Cop<'a> for SuperArguments {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(def) = enclosing_def(node) else {
            return;
        };
        if def
            .arguments()
            .iter()
            .any(|argument| argument.is(Kind::Mlhs))
        {
            return;
        }
        let arguments = def.argument_list();
        let passed = passed_arguments(node);
        let has_block = node
            .parent()
            .is_some_and(|parent| is_sending_to_super(parent, node));
        let is_block = |argument: &Node<'_>| argument.is(Kind::Blockarg);
        let is_block_replaced = has_block && arguments.iter().any(is_block);
        if arguments.len() - usize::from(is_block_replaced) != passed.len() {
            return;
        }
        let is_identical = arguments.iter().enumerate().all(|(index, &argument)| {
            (has_block && argument.is(Kind::Blockarg))
                || passed
                    .get(index)
                    .is_some_and(|&passed| is_same(def, argument, passed))
        });
        if !is_identical {
            return;
        }
        let message = if arguments.len() == passed.len() {
            MSG
        } else {
            MSG_INLINE_BLOCK
        };
        let is_passing_symbol = passed.iter().any(|argument| {
            argument.is(Kind::BlockPass) && argument.node(0).is_some_and(|n| !n.is(Kind::Lvar))
        });
        cx.add(node, message, |fix| {
            if !is_passing_symbol {
                fix.replace(node, "super");
            }
        });
    }
}

use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::Range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defs, Kind::Def],
    autocorrect: true,
    make: |_| Box::new(DefWithParentheses),
    ..CopDef::new("Style/DefWithParentheses")
};

struct DefWithParentheses;

const MSG: &str = "Omit the parentheses in defs when the method doesn't accept any arguments.";

crate::regexes! {
    SPACES_BEFORE_ASSIGNMENT = r"\A(?:[ \t]|\\\n)+\z";
}

fn is_parentheses_required(cx: &Cx<'_>, node: Node<'_>, arguments: Range<'_>) -> bool {
    if cx.src.char(arguments.end_pos()) == Some(';') {
        return false;
    }
    if !node.is_endless() {
        return node.is_single_line();
    }
    node.loc(LocKey::Assignment).is_none_or(|assignment| {
        let spaces = arguments.end().with_end(assignment.begin_pos());
        !SPACES_BEFORE_ASSIGNMENT.is_match(spaces.source())
    })
}

impl<'a> Cop<'a> for DefWithParentheses {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if !node.has_arguments()
            && let Some(arguments) = node.args_node().and_then(Node::expr)
            && !is_parentheses_required(cx, node, arguments)
        {
            cx.add(arguments, MSG, |fix| fix.remove(arguments));
        }
    }
}

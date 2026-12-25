use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Def],
    autocorrect: true,
    make: |_| Box::new(BinaryOperatorParameterName),
    ..CopDef::new("Naming/BinaryOperatorParameterName")
};

const EXCLUDED: &[&str] = &["+@", "-@", "[]", "[]=", "<<", "===", "`", "=~"];

crate::regexes! {
    WORD_START = r"\A[[:word:]]";
}

struct BinaryOperatorParameterName;

fn is_operator_like(name: &str) -> bool {
    !EXCLUDED.contains(&name) && (!WORD_START.is_match(name) || matches!(name, "eql?" | "equal?"))
}

fn is_shadowed(variable: Node<'_>, name: &str, def: Node<'_>) -> bool {
    variable
        .ancestors()
        .filter(|block| block.is(Kind::Block) && def.range().contains(block.range()))
        .flat_map(Node::arguments)
        .any(|argument| argument.kind().is_argument() && argument.sym(0) == Some(name))
}

impl<'a> Cop<'a> for BinaryOperatorParameterName {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let operator = node.method_name();
        let [argument] = *node.arguments() else {
            return;
        };
        if !is_operator_like(operator)
            || !argument.is(Kind::Arg)
            || matches!(argument.sym(0), Some("other" | "_other"))
        {
            return;
        }
        let message =
            format!("When defining the `{operator}` operator, name its argument `other`.");
        cx.add(argument, message, |fix| {
            fix.replace(argument, "other");
            let name = argument.source();
            for variable in node.descendants_of(&[Kind::Lvar, Kind::Lvasgn]) {
                if let Some(range) = variable.loc_name().filter(|range| range.is(name))
                    && !is_shadowed(variable, name, node)
                {
                    fix.replace(range, "other");
                }
            }
        });
    }
}

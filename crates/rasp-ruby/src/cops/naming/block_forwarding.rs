use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::add_parentheses;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defs, Kind::Def],
    min_ruby: 31,
    autocorrect: true,
    incompatible: &[
        "Style/ArgumentsForwarding",
        "Style/EndlessMethod",
        "Style/ExplicitBlockArgument",
        "Style/MethodDefParentheses",
    ],
    make: |cx| {
        Box::new(BlockForwarding {
            is_anonymous: cx.is_style("anonymous"),
            name: cx.config.str("BlockForwardingName").unwrap_or("block"),
        })
    },
    ..CopDef::new("Naming/BlockForwarding")
};

struct BlockForwarding<'a> {
    is_anonymous: bool,
    name: &'a str,
}

fn is_used_as_variable(def: Node<'_>, name: &str) -> bool {
    def.body().is_some_and(|body| {
        body.each_node()
            .filter(|node| node.is_any(&[Kind::Lvar, Kind::Lvasgn]))
            .any(|variable| {
                variable.sym(0) == Some(name)
                    && !variable.parent().is_some_and(|p| p.is(Kind::BlockPass))
            })
    })
}

fn has_keyword_argument(def: Node<'_>) -> bool {
    def.args_node().is_some_and(|args| {
        args.descendants_of(&[Kind::Kwarg, Kind::Kwoptarg])
            .next()
            .is_some()
    })
}

fn is_index_call(node: Node<'_>) -> bool {
    node.is(Kind::Send) && node.is_method_in(&["[]", "[]="]) && node.loc_dot().is_none()
}

impl BlockForwarding<'_> {
    fn is_expected(&self, def: Node<'_>, last: Node<'_>) -> bool {
        if !last.is(Kind::Blockarg) {
            return true;
        }
        match last.sym(0) {
            Some(name) => {
                !self.is_anonymous || has_keyword_argument(def) || is_used_as_variable(def, name)
            }
            None => self.is_anonymous,
        }
    }

    fn register<'a>(&self, cx: &Cx<'a>, argument: Node<'a>, def: Node<'a>) {
        let message = format!("Use {} block forwarding.", cx.style());
        cx.add(argument, message, |fix| {
            if !self.is_anonymous {
                if !is_used_as_variable(def, self.name) {
                    fix.replace(argument, format!("&{}", self.name));
                }
                return;
            }
            fix.replace(argument, "&");
            if let Some(arguments) = argument.parent()
                && !arguments.is_parenthesized_call()
                && !is_index_call(arguments)
            {
                add_parentheses(arguments, fix);
            }
        });
    }
}

impl<'a> Cop<'a> for BlockForwarding<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(last) = node.last_argument() else {
            return;
        };
        if self.is_expected(node, last) {
            return;
        }
        let passes: Vec<_> = node.descendants_of(&[Kind::BlockPass]).collect();
        if cx.ruby <= 33
            && passes
                .iter()
                .any(|pass| pass.ancestors().any(Node::is_any_block))
        {
            return;
        }
        for pass in passes {
            let is_symbol = pass.node(0).is_some_and(|value| value.is(Kind::Sym));
            if !is_symbol && pass.source() == last.source() {
                self.register(cx, pass, node);
            }
        }
        self.register(cx, last, node);
    }
}

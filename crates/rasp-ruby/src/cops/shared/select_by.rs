use crate::ast::Node;
use crate::kind::Kind;
use crate::rewriter::Corrector;

#[derive(Clone, Copy, Debug)]
pub struct Filter<'a> {
    pub block: Node<'a>,
    pub check: Node<'a>,
    pub is_negated: bool,
    call: Node<'a>,
    variable: &'a str,
}

#[must_use]
pub fn unwrap_parentheses(node: Node<'_>) -> Node<'_> {
    node.node(0)
        .filter(|_| node.is(Kind::Begin) && node.child_count() == 1)
        .unwrap_or(node)
}

fn is_hash(node: Node<'_>) -> bool {
    let is_constant = |call: Node<'_>| {
        call.receiver()
            .is_some_and(|n| n.is(Kind::Const) && n.short_name() == "Hash")
    };
    match node.kind() {
        Kind::Hash => true,
        Kind::Const => node.is_global_const("ENV"),
        Kind::Send | Kind::Csend => {
            node.is_method_in(&["to_h", "to_hash"])
                || (node.is_method_in(&["new", "[]"]) && is_constant(node))
        }
        Kind::Block => node
            .send_node()
            .is_some_and(|call| call.is_call() && call.is_method("new") && is_constant(call)),
        _ => false,
    }
}

fn block_variable(block: Node<'_>) -> Option<&str> {
    match block.kind() {
        Kind::Block => match block.arguments()[..] {
            [argument] if argument.is(Kind::Arg) => argument.sym(0),
            _ => None,
        },
        Kind::Numblock => (block.child(1).int() == Some(1)).then_some("_1"),
        _ => Some("it"),
    }
}

impl<'a> Filter<'a> {
    #[must_use]
    pub fn of(call: Node<'a>) -> Option<Self> {
        let block = call.block_node()?;
        let body = block.body().filter(|body| !body.is(Kind::Begin))?;
        if block.receiver().is_some_and(is_hash) {
            return None;
        }
        let negated = body
            .receiver()
            .filter(|_| body.is(Kind::Send) && body.is_method("!") && body.child_count() == 2);
        Some(Self {
            block,
            check: negated.unwrap_or(body),
            is_negated: negated.is_some(),
            call,
            variable: block_variable(block)?,
        })
    }

    #[must_use]
    pub fn is_variable(&self, node: Node<'_>) -> bool {
        node.is(Kind::Lvar) && node.sym(0) == Some(self.variable)
    }

    #[must_use]
    pub fn is_using_variable(&self, node: Node<'_>) -> bool {
        node.each_node().any(|node| self.is_variable(node))
    }

    #[must_use]
    pub fn grep(&self) -> &'static str {
        if self.call.is_method("reject") == self.is_negated {
            "grep"
        } else {
            "grep_v"
        }
    }

    pub fn replace(&self, fix: &mut Corrector<'a>, text: &str) {
        if let (Some(selector), Some(end)) = (self.call.loc_selector(), self.block.loc_end()) {
            fix.replace(selector.join(end), text);
        }
    }
}

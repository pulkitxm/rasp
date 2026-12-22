use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_methods::is_allowed_method;
use crate::cops::shared::allowed_pattern::AllowedPatterns;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Send,
        Kind::Csend,
        Kind::Block,
    ],
    autocorrect: true,
    incompatible: &["Style/AndOr"],
    make: |cx| Box::new(AmbiguousBlockAssociation(AllowedPatterns::new(cx))),
    ..CopDef::new("Lint/AmbiguousBlockAssociation")
};

const BLOCK_METHODS: &[&str] = &[
    "map",
    "collect",
    "flat_map",
    "collect_concat",
    "select",
    "filter",
    "find_all",
    "reject",
    "find",
    "detect",
    "each",
    "each_with_object",
    "each_with_index",
    "reduce",
    "inject",
    "sort_by",
    "min_by",
    "max_by",
    "group_by",
    "filter_map",
];

struct AmbiguousBlockAssociation(AllowedPatterns);

fn block_method_argument<'a>(send: Node<'a>) -> Option<Node<'a>> {
    let end = send.end_pos();
    send.last_argument()?.each_node().find(|node| {
        node.is_call()
            && node.end_pos() == end
            && node.is_method_in(BLOCK_METHODS)
            && !node.has_arguments()
    })
}

impl AmbiguousBlockAssociation {
    fn check_send<'a>(&self, cx: &Cx<'a>, node: Node<'a>) {
        let Some(block) = node.last_argument().filter(|arg| arg.is_any_block()) else {
            return;
        };
        let Some(inner) = block.send_node().filter(|send| !send.has_arguments()) else {
            return;
        };
        if node.is_parenthesized()
            || block.is_lambda_or_proc()
            || node.is_assignment()
            || node.is_operator_method()
            || node.is_method("[]")
            || is_allowed_method(cx.config, block.method_name())
            || self.0.matches(cx, inner.source())
        {
            return;
        }
        let message = format!(
            "Parenthesize the param `{}` to make sure that the block will be associated with the \
             `{}` method call.",
            block.source(),
            inner.source()
        );
        cx.add(node, message, |fix| {
            let (Some(selector), Some(first)) = (node.loc_selector(), node.first_argument()) else {
                return cx.abort();
            };
            let range = selector.end().join(first.range().begin());
            fix.remove(range);
            fix.insert_before(range, "(");
            fix.insert_after(block, ")");
        });
    }

    fn check_block<'a>(&self, cx: &Cx<'a>, node: Node<'a>) {
        let Some(send) = node.send_node().filter(|send| {
            !node.is_braces()
                && send.is(Kind::Send)
                && send.has_arguments()
                && !send.is_parenthesized()
        }) else {
            return;
        };
        let Some(argument) = block_method_argument(send) else {
            return;
        };
        if is_allowed_method(cx.config, argument.method_name())
            || self.0.matches(cx, argument.source())
        {
            return;
        }
        let message = format!(
            "`{}` is called without a block because the `do` block binds to `{}`. Use braces or \
             extract to a variable.",
            argument.method_name(),
            send.method_name()
        );
        cx.offense(argument, message);
    }
}

impl<'a> Cop<'a> for AmbiguousBlockAssociation {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is_call() {
            self.check_send(cx, node);
        } else {
            self.check_block(cx, node);
        }
    }
}

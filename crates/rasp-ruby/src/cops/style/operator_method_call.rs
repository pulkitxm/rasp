use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::parentheses_corrector::correct_parentheses;
use crate::kind::Kind;
use crate::rewriter::Corrector;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &[
        "|", "^", "&", "<=>", "==", "===", "=~", ">", ">=", "<", "<=", "<<", ">>", "+", "-", "*",
        "/", "%", "**", "!=", "!~",
    ],
    autocorrect: true,
    incompatible: &["Style/TrailingCommaInArguments"],
    make: |_| Box::new(OperatorMethodCall),
    ..CopDef::new("Style/OperatorMethodCall")
};

struct OperatorMethodCall;

fn is_parenthesized_in_send(argument: Node<'_>, node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| parent.is(Kind::Send))
        && !argument.child(0).is_none()
        && node.is_parenthesized()
}

fn is_operand_in_parentheses(node: Node<'_>) -> bool {
    let outer = node
        .parent()
        .filter(|parent| parent.is(Kind::Begin) && parent.loc_begin().is_some())
        .and_then(Node::parent);
    outer.is_some_and(|outer| {
        outer.is_call() || outer.is_any(&[Kind::Defined, Kind::Erange, Kind::Irange])
    })
}

fn is_invalid_argument(argument: Node<'_>) -> bool {
    let argument = if argument.is(Kind::Hash) {
        argument.node(0)
    } else {
        Some(argument)
    };
    argument.is_some_and(|argument| {
        argument.is_any(&[
            Kind::Splat,
            Kind::Kwsplat,
            Kind::ForwardedArgs,
            Kind::ForwardedRestarg,
            Kind::ForwardedKwrestarg,
            Kind::BlockPass,
        ])
    })
}

fn is_chained(node: Node<'_>) -> bool {
    node.parent()
        .filter(|parent| parent.is_call())
        .is_some_and(|parent| {
            !parent
                .first_argument()
                .is_some_and(|argument| argument.same(node))
                || (parent.is_binary_operation() && !parent.is_method("[]"))
        })
}

fn remove_trailing_comma<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>, end: usize) {
    if !node.is_parenthesized() {
        return;
    }
    let next = cx
        .tokens_within(node)
        .iter()
        .find(|token| token.begin as usize >= end && !token.is_comment());
    if let Some(comma) = next.filter(|token| token.is_comma()) {
        fix.remove(comma.range(cx.src));
    }
}

impl<'a> Cop<'a> for OperatorMethodCall {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(dot), Some(receiver), Some(selector)) =
            (node.loc_dot(), node.receiver(), node.loc_selector())
        else {
            return;
        };
        let [argument] = node.arguments()[..] else {
            return;
        };
        if receiver.is(Kind::Const)
            || node.is_block_literal()
            || is_parenthesized_in_send(argument, node)
            || is_invalid_argument(argument)
        {
            return;
        }
        cx.add(dot, "Redundant dot detected.", |fix| {
            if cx.keeps_code() && is_operand_in_parentheses(node) {
                return;
            }
            remove_trailing_comma(cx, fix, node, argument.end_pos());
            let is_chained = is_chained(node);
            if is_chained {
                if node.is_parenthesized() {
                    correct_parentheses(cx, fix, node);
                    fix.insert_after(selector, " ");
                }
                fix.wrap(node, "(", ")");
            }
            fix.replace(dot, " ");
            if selector.end_pos() == argument.begin_pos()
                || (!is_chained && node.is_parenthesized())
            {
                fix.insert_after(selector, " ");
            }
        });
    }
}

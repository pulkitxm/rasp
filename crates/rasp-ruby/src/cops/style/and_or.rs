use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Until,
        Kind::Or,
        Kind::And,
        Kind::WhilePost,
        Kind::UntilPost,
        Kind::If,
        Kind::While,
    ],
    autocorrect: true,
    incompatible: &[
        "Style/MethodCallWithArgsParentheses",
        "Style/ReturnNil",
        "Style/ReturnNilInPredicateMethodDefinition",
    ],
    make: |_| Box::new(AndOr),
    ..CopDef::new("Style/AndOr")
};

crate::regexes! {
    CHARACTER_LITERAL = r"\?\S";
}

struct AndOr;

fn is_call_or_super(node: Node<'_>) -> bool {
    node.is_any(&[Kind::Send, Kind::Csend, Kind::Super])
}

fn needs_parentheses(node: Node<'_>) -> bool {
    node.is_any(&[
        Kind::Return,
        Kind::Next,
        Kind::Break,
        Kind::Yield,
        Kind::MatchPattern,
        Kind::MatchPatternP,
        Kind::Irange,
        Kind::Erange,
        Kind::Defined,
    ]) || node.is_assignment()
        || (node.is(Kind::If) && node.is_ternary())
}

fn is_wrapped_whole(node: Node<'_>) -> bool {
    node.is_comparison_method()
        || (!node.is_method("[]") && node.is_dot() && node.is_operator_method())
}

struct Operands<'c, 'a> {
    cx: &'c Cx<'a>,
    fix: &'c mut Corrector<'a>,
}

impl<'a> Operands<'_, 'a> {
    fn correct_operand(&mut self, node: Node<'a>) {
        let node = node.send_node().unwrap_or(node);
        if is_call_or_super(node) {
            self.correct_call(node);
        } else if needs_parentheses(node) {
            self.wrap(node);
        }
    }

    fn correct_call(&mut self, node: Node<'a>) {
        if node.is_method("!") {
            self.correct_not(node);
        } else if node.is_setter_method() {
            if let (Some(receiver), Some(argument)) = (node.receiver(), node.last_argument()) {
                self.fix.insert_before(receiver, "(");
                self.fix.insert_after(argument, ")");
            } else {
                self.cx.abort();
            }
        } else if is_wrapped_whole(node) {
            self.wrap(node.block_node().unwrap_or(node));
        } else {
            self.correct_block_receiver(node);
            self.parenthesize_arguments(node);
        }
    }

    fn correct_not(&mut self, node: Node<'a>) {
        if node.is_prefix_bang() {
            let receiver = node
                .receiver()
                .map(|receiver| receiver.send_node().unwrap_or(receiver));
            if let Some(receiver) = receiver.filter(|receiver| is_call_or_super(*receiver)) {
                self.correct_call(receiver);
            }
        } else if node.is_prefix_not() {
            self.wrap(node);
        } else {
            self.cx.abort();
        }
    }

    fn wrap(&mut self, node: Node<'a>) {
        let is_bare_last = node.child_count() == 0 && node.right_sibling().is_none();
        if !node.is_parenthesized_call() && !is_bare_last {
            self.fix.wrap(node, "(", ")");
        }
    }

    fn correct_block_receiver(&mut self, node: Node<'a>) {
        let mut receiver = node.receiver();
        while let Some(call) = receiver.filter(|receiver| receiver.is_call()) {
            receiver = call.receiver();
        }
        if let Some(block) = receiver.filter(|receiver| receiver.is_any_block()) {
            self.correct_operand(block);
        }
    }

    fn parenthesize_arguments(&mut self, node: Node<'a>) {
        if (node.is_operator_method() && node.loc_dot().is_none()) || node.is_parenthesized() {
            return;
        }
        let (Some(argument), Some(selector)) = (node.last_argument(), node.selector()) else {
            return;
        };
        let begin = selector.end_pos();
        let width = usize::from(!CHARACTER_LITERAL.is_match(node.source()));
        let space = self.cx.range(begin, begin + width);
        self.fix.remove(space);
        self.fix.insert_before(space, "(");
        self.fix.insert_after(argument, ")");
    }
}

fn check<'a>(cx: &Cx<'a>, node: Node<'a>) {
    let Some(operator) = node.loc_operator() else {
        return;
    };
    let prefer = match operator.source() {
        "and" => "&&",
        "or" => "||",
        _ => return,
    };
    let message = format!("Use `{prefer}` instead of `{}`.", operator.source());
    cx.add(operator, message, |fix| {
        let mut operands = Operands { cx, fix };
        for operand in node.child_nodes() {
            operands.correct_operand(operand);
        }
        fix.replace(operator, prefer);
        if node.is(Kind::Or) && node.parent().is_some_and(|parent| parent.is(Kind::And)) {
            fix.wrap(node, "(", ")");
        } else if let Some(rhs) = node.rhs()
            && node.is(Kind::And)
            && rhs.is(Kind::Or)
        {
            fix.wrap(rhs, "(", ")");
        }
    });
}

impl<'a> Cop<'a> for AndOr {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_operator = node.kind().is_operator_keyword();
        if is_operator && cx.is_style("always") {
            check(cx, node);
        } else if !is_operator
            && cx.is_style("conditionals")
            && let Some(condition) = node.condition()
        {
            for operator in condition
                .each_node()
                .filter(|n| n.kind().is_operator_keyword())
            {
                check(cx, operator);
            }
        }
    }
}

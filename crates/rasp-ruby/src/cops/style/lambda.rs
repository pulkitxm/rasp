use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::lambda_literal_to_method_corrector::{
    argument_text, correct_lambda_literal, is_replacing_delimiters,
};
use crate::cops::shared::pattern_matching_help::is_in_pattern;
use crate::cops::shared::rescue_node::is_rescue_modifier;
use crate::cops::shared::statement_modifier::is_space_inside_parentheses;
use crate::kind::Kind;
use crate::rewriter::Corrector;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Numblock, Kind::Itblock, Kind::Block],
    autocorrect: true,
    incompatible: &["Style/SymbolProc"],
    make: |_| Box::new(Lambda),
    ..CopDef::new("Style/Lambda")
};

struct Lambda;

fn has_rescue_or_ensure<'a>(cx: &Cx<'a>, block: Node<'a>) -> bool {
    block.body().is_some_and(|body| {
        body.is(Kind::Ensure)
            || (body.is(Kind::Rescue)
                && !body
                    .resbody_branches()
                    .first()
                    .is_some_and(|branch| is_rescue_modifier(cx, *branch)))
    })
}

fn correct_method<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, block: Node<'a>, send: Node<'a>) {
    fix.replace(send, "->");
    let (Some(arguments), Some(begin)) = (
        block.args_node().filter(|_| block.has_arguments()),
        block.loc_begin(),
    ) else {
        return;
    };
    let mut text = argument_text(arguments, |argument| argument.source().to_owned());
    if is_space_inside_parentheses(cx) {
        text = format!(" {text} ");
    }
    let literal_space = "Layout/SpaceInLambdaLiteral";
    let is_space_required = cx.all.cop_enabled(literal_space)
        && cx.all.for_cop(literal_space).str("EnforcedStyle") == Some("require_space");
    let space = if is_space_required { " " } else { "" };
    fix.insert_after(send, format!("{space}({text})"));
    if let Some(end) = arguments.loc_end() {
        fix.remove(begin.end().join(end));
    }
}

impl<'a> Cop<'a> for Lambda {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(send) = node.send_node().filter(|_| node.is_lambda()) else {
            return;
        };
        let is_multiline = node.is_multiline();
        let offending = match cx.style() {
            "literal" => "lambda",
            "line_count_dependent" if !is_multiline => "lambda",
            _ => "->",
        };
        let is_literal = send.is_lambda_literal();
        if send.source() != offending
            || (is_literal
                && (is_in_pattern(node)
                    || (has_rescue_or_ensure(cx, node) && is_replacing_delimiters(node))))
        {
            return;
        }
        let modifier = match cx.style() {
            "line_count_dependent" if is_multiline => "multiline",
            "line_count_dependent" => "single line",
            _ => "all",
        };
        let message = if is_literal {
            format!("Use the `lambda` method for {modifier} lambdas.")
        } else {
            format!("Use the `-> {{ ... }}` lambda literal syntax for {modifier} lambdas.")
        };
        cx.add(send, message, |fix| {
            if node
                .ancestors()
                .any(|ancestor| cx.is_ignored_node(ancestor))
            {
                return;
            }
            if is_literal {
                correct_lambda_literal(cx, fix, node);
            } else {
                correct_method(cx, fix, node, send);
            }
            if let Some(arguments) = node.args_node().filter(|_| node.has_arguments()) {
                cx.ignore_node(arguments);
            }
        });
    }
}

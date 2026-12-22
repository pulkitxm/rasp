use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::is_space;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["new", "compile"],
    autocorrect: true,
    make: |_| Box::new(RedundantRegexpConstructor),
    ..CopDef::new("Style/RedundantRegexpConstructor")
};

struct RedundantRegexpConstructor;

fn is_ambiguous<'a>(node: Node<'a>, regexp: Node<'a>) -> bool {
    regexp.is_slash_literal()
        && regexp
            .regexp_content()
            .starts_with(|c| is_space(c) || c == '=')
        && node.ancestors().any(|call| {
            call.is_call()
                && call.is_command_call()
                && call
                    .first_argument()
                    .is_some_and(|first| first.begin_pos() == node.begin_pos())
        })
}

fn is_dropping_heredoc_or_comment<'a>(cx: &Cx<'a>, node: Node<'a>, regexp: Node<'a>) -> bool {
    node.is_multiline()
        && cx.tokens_within(node).iter().any(|token| {
            !regexp.range().contains(token.range(cx.src))
                && (token.is_comment() || token.kind == "tSTRING_END")
        })
}

fn is_condition(node: Node<'_>) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    match parent.kind() {
        Kind::Begin | Kind::And | Kind::Or => is_condition(parent),
        Kind::Send => parent.is_negation_method(),
        Kind::If | Kind::While | Kind::Until | Kind::WhilePost | Kind::UntilPost => {
            node.sibling_index() == Some(0)
        }
        _ => false,
    }
}

impl<'a> Cop<'a> for RedundantRegexpConstructor {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_regexp = node.receiver().is_some_and(|n| n.is_global_const("Regexp"));
        let Some(regexp) = node
            .first_argument()
            .filter(|n| is_regexp && node.child_count() == 3 && n.is(Kind::Regexp))
        else {
            return;
        };
        let message = format!("Remove the redundant `Regexp.{}`.", node.method_name());
        cx.add(node, message, |fix| {
            if !is_ambiguous(node, regexp)
                && !is_dropping_heredoc_or_comment(cx, node, regexp)
                && !is_condition(node)
            {
                fix.replace(node, regexp.source());
            }
        });
    }
}

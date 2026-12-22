use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::{Range, RubyStr};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defs, Kind::Def],
    autocorrect: true,
    make: |_| Box::new(MethodDefParentheses),
    ..CopDef::new("Style/MethodDefParentheses")
};

struct MethodDefParentheses;

fn has_anonymous_arguments(arguments: &[Node<'_>]) -> bool {
    arguments.iter().any(|argument| {
        argument.is_any(&[Kind::ForwardArg, Kind::ForwardArgs])
            || (argument.is_any(&[Kind::Restarg, Kind::Kwrestarg]) && argument.child(0).is_none())
    }) || arguments
        .last()
        .is_some_and(|last| last.is(Kind::Blockarg) && last.child(0).is_none())
}

fn needs_parentheses(node: Node<'_>, args: Node<'_>) -> bool {
    let arguments = node.arguments();
    let is_on_own_line = |first: &Node<'_>| {
        args.is_parenthesized()
            && args
                .loc_begin()
                .is_some_and(|open| open.line() != first.first_line())
    };
    node.is_endless()
        || has_anonymous_arguments(&arguments)
        || arguments
            .first()
            .is_some_and(|first| first.is(Kind::Mlhs) || is_on_own_line(first))
}

fn range_before<'a>(name: Range<'a>, args: Node<'a>) -> Range<'a> {
    let range = name.end().with_end(args.begin_pos());
    let source = range.source();
    source.rfind('\n').map_or(range, |last_line_break| {
        range.resize(source[..last_line_break].char_len())
    })
}

fn remove_parentheses<'a>(fix: &mut Corrector<'a>, args: Node<'a>) {
    let (Some(open), Some(close)) = (args.loc_begin(), args.loc_end()) else {
        return;
    };
    fix.replace(open, " ");
    let line_end = close.src.line_end(close.line());
    let rest = close.src.slice(close.end_pos(), line_end).strip_ws();
    if rest.is_empty() || rest.starts_with([';', '#']) {
        fix.remove(close);
    } else {
        fix.replace(close, ";");
    }
}

impl<'a> Cop<'a> for MethodDefParentheses {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(args), Some(name)) = (node.args_node(), node.loc_name()) else {
            return;
        };
        let is_required = match cx.style() {
            "require_parentheses" => true,
            "require_no_parentheses_except_multiline" => args.is_multiline(),
            _ => false,
        };
        if is_required {
            if node.has_arguments() && !args.is_parenthesized() {
                let message = "Use def with parentheses when there are parameters.";
                cx.add(args, message, |fix| {
                    fix.replace(range_before(name, args), "(");
                    fix.insert_after(args, ")");
                });
            }
        } else if !needs_parentheses(node, args) && args.is_parenthesized() {
            cx.add(args, "Use def without parentheses.", |fix| {
                remove_parentheses(fix, args);
            });
        }
    }
}

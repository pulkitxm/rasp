use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::percent_element::inspect_element;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::{Range, is_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["concat"],
    autocorrect: true,
    incompatible: &[
        "Style/MethodCallWithArgsParentheses",
        "Style/TrailingCommaInArguments",
    ],
    make: |_| Box::new(ConcatArrayLiterals),
    ..CopDef::new("Style/ConcatArrayLiterals")
};

struct ConcatArrayLiterals;

fn preferred_method(arguments: &[Node<'_>]) -> Option<String> {
    let elements: Option<Vec<_>> = arguments
        .iter()
        .flat_map(|array| {
            let is_percent = array.is_percent_literal();
            array.child_nodes().map(move |element| {
                if is_percent {
                    inspect_element(element).filter(|_| !element.is(Kind::Dstr))
                } else {
                    Some(element.source().to_owned())
                }
            })
        })
        .collect();
    Some(format!("push({})", elements?.join(", ")))
}

fn has_comment(cx: &Cx<'_>, range: Range<'_>) -> bool {
    cx.comments_in_lines(range.line(), range.last_line())
        .iter()
        .any(|comment| range.contains(comment.range))
}

fn has_trailing_comma<'a>(cx: &Cx<'a>, node: Node<'a>, last: Node<'a>) -> bool {
    node.is_parenthesized()
        && cx.last_token_of(last).is_some_and(|token| {
            cx.tokens_within(node)
                .iter()
                .skip_while(|t| (t.begin, t.end) != (token.begin, token.end))
                .nth(1)
                .is_some_and(|next| next.is_comma())
        })
}

fn remove_brackets<'a>(
    cx: &Cx<'a>,
    fix: &mut Corrector<'a>,
    node: Node<'a>,
    arguments: &[Node<'a>],
) -> Option<()> {
    let (first, last) = (arguments.first()?, arguments.last()?);
    let selector = node.loc_selector()?;
    let has_trailing_comma = has_trailing_comma(cx, node, *last);
    let mut brackets = Vec::new();
    for array in arguments {
        let end = array.loc_end()?;
        let closing = if array.same(*last) && !has_trailing_comma {
            end
        } else {
            end.with_begin(array.last_child().node()?.end_pos())
        };
        brackets.push((array.loc_begin()?, closing));
    }
    let is_removable = |closing: Range<'_>| {
        closing
            .source()
            .strip_suffix(']')
            .is_some_and(|rest| rest.chars().all(|c| c == ',' || is_space(c)))
    };
    if !brackets.iter().all(|(_, closing)| is_removable(*closing)) {
        return Some(());
    }
    if node.is_parenthesized() || node.is_single_line() {
        fix.replace(selector, "push");
    } else {
        fix.replace(selector.with_end(first.begin_pos()), "push(");
        fix.insert_after(last.loc_end()?, ")");
    }
    for (opening, closing) in brackets {
        fix.remove(opening);
        fix.remove(closing);
    }
    Some(())
}

impl<'a> Cop<'a> for ConcatArrayLiterals {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let arguments = node.arguments();
        let Some(selector) = node.loc_selector() else {
            return;
        };
        if arguments.is_empty() || !arguments.iter().all(|arg| arg.is(Kind::Array)) {
            return;
        }
        let range = selector.with_end(node.end_pos());
        let current = range.source();
        let preferred = preferred_method(&arguments);
        let message = preferred.as_ref().map_or_else(
            || {
                format!(
                    "Use `push` with elements as arguments without array brackets instead of `{current}`."
                )
            },
            |preferred| format!("Use `{preferred}` instead of `{current}`."),
        );
        let is_rebuilt = arguments
            .iter()
            .any(|array| array.is_percent_literal() || array.child_count() == 0);
        cx.add(range, message, |fix| {
            if is_rebuilt {
                if let Some(preferred) = preferred.filter(|_| !has_comment(cx, range)) {
                    fix.replace(range, preferred);
                }
            } else if remove_brackets(cx, fix, node, &arguments).is_none() {
                cx.abort();
            }
        });
    }
}

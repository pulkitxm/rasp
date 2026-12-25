use crate::ast::Node;
use crate::cop::Cx;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::is_space;

#[must_use]
pub fn is_replacing_delimiters(block: Node<'_>) -> bool {
    !block.is_braces() && is_argument_of_unparenthesized_call(block)
}

fn is_argument_of_unparenthesized_call(block: Node<'_>) -> bool {
    let argument = match block.parent() {
        Some(pair) if pair.is(Kind::Pair) => pair.parent(),
        _ => Some(block),
    };
    argument.is_some_and(|argument| {
        argument.is_argument() && !argument.parent().is_some_and(Node::is_parenthesized_call)
    })
}

fn argument_source(argument: Node<'_>) -> String {
    let default = argument
        .node(1)
        .filter(|_| argument.is_any(&[Kind::Optarg, Kind::Kwoptarg]))
        .filter(|default| {
            default.kind().is_range()
                || default.is_any(&[Kind::If, Kind::And, Kind::Or])
                || (default.is_call() && default.is_operator_method() && !default.is_method("[]"))
        });
    default.map_or_else(
        || argument.source().to_owned(),
        |default| {
            let name = argument.range().with_end(default.begin_pos());
            format!("{}({})", name.source(), default.source())
        },
    )
}

#[must_use]
pub fn argument_text(arguments: Node<'_>, source: fn(Node<'_>) -> String) -> String {
    let (shadow, regular): (Vec<_>, Vec<_>) = arguments
        .child_nodes()
        .partition(|argument| argument.is(Kind::Shadowarg));
    let regular: Vec<_> = regular.into_iter().map(source).collect();
    let shadow: Vec<_> = shadow.into_iter().map(Node::source).collect();
    let mut text = regular.join(", ");
    if !shadow.is_empty() {
        text.push_str("; ");
        text.push_str(&shadow.join(", "));
    }
    text
}

fn is_separating_space_needed(method: Node<'_>, arguments: Node<'_>, begin: usize) -> bool {
    let end = method.end_pos();
    let is_enclosed = arguments
        .loc_end()
        .is_some_and(|close| close.end_pos() == begin)
        && arguments
            .loc_begin()
            .is_some_and(|open| open.begin_pos() == end);
    is_enclosed || begin == end
}

pub fn correct_lambda_literal<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, block: Node<'a>) {
    let (Some(method), Some(begin), Some(end)) =
        (block.send_node(), block.loc_begin(), block.loc_end())
    else {
        return;
    };
    let arguments = block.args_node();
    let present = arguments.filter(|_| block.has_arguments());
    if let Some(arguments) = present.filter(|arguments| !arguments.is_parenthesized_call()) {
        fix.remove_preceding(arguments, arguments.begin_pos() - method.end_pos());
        let whitespace = cx.range(arguments.end_pos(), begin.begin_pos());
        if whitespace.size() > 1 {
            fix.replace(whitespace, " ");
        }
    }
    if let Some(arguments) = arguments {
        if is_separating_space_needed(method, arguments, begin.begin_pos()) {
            fix.insert_before(begin, " ");
        }
        if arguments.expr().is_some() {
            fix.remove(arguments);
        }
    }
    fix.replace(method, "lambda");
    if is_replacing_delimiters(block) {
        if !cx.src.char(begin.begin_pos() + 2).is_some_and(is_space) {
            fix.insert_after(begin, " ");
        }
        fix.replace(begin, "{");
        fix.replace(end, "}");
    }
    if let Some(arguments) = present {
        let text = argument_text(arguments, argument_source);
        fix.insert_after(begin, format!(" |{text}|"));
    }
}

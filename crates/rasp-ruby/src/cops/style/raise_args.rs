use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::Range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["raise", "fail"],
    autocorrect: true,
    incompatible: &["Style/TrailingCommaInArguments"],
    make: |_| Box::new(RaiseArgs),
    ..CopDef::new("Style/RaiseArgs")
};

struct RaiseArgs;

const ACCEPTABLE_ARGUMENTS: &[Kind] = &[
    Kind::Hash,
    Kind::ForwardedRestarg,
    Kind::Splat,
    Kind::ForwardedKwrestarg,
    Kind::ForwardedArgs,
];

fn new_receiver(node: Node<'_>) -> Option<Node<'_>> {
    node.receiver()
        .filter(|_| node.is(Kind::Send) && node.is_method("new"))
}

fn has_heredoc(node: Node<'_>) -> bool {
    node.each_node().any(Node::is_heredoc)
}

fn between<'a>(left: Node<'a>, right: Node<'a>) -> Range<'a> {
    left.range().end().with_end(right.begin_pos())
}

fn needs_parentheses(node: Node<'_>) -> bool {
    node.is_parenthesized()
        || node.parent().is_some_and(|parent| {
            parent.kind().is_operator_keyword()
                || parent.is_any(&[
                    Kind::Send,
                    Kind::Csend,
                    Kind::Super,
                    Kind::Yield,
                    Kind::Array,
                    Kind::Pair,
                ])
                || (parent.is_any_def() && parent.is_endless())
                || parent.is_ternary()
        })
}

fn call_source(node: Node<'_>, arguments: &str) -> String {
    let name = node.method_name();
    if needs_parentheses(node) {
        format!("{name}({arguments})")
    } else {
        format!("{name} {arguments}")
    }
}

fn to_compact<'a>(fix: &mut Corrector<'a>, node: Node<'a>) {
    let arguments = node.arguments();
    let [exception, message] = arguments[..] else {
        return;
    };
    let class = new_receiver(exception).unwrap_or(exception);
    if node.is_parenthesized() && has_heredoc(message) {
        fix.replace(between(class, message), ".new(");
        fix.insert_after(message, ")");
    } else {
        let argument = format!("{}.new({})", class.source(), message.source());
        fix.replace(node, call_source(node, &argument));
    }
}

fn to_exploded<'a>(
    cx: &Cx<'a>,
    fix: &mut Corrector<'a>,
    node: Node<'a>,
    class: Node<'a>,
    message: Option<Node<'a>>,
) {
    let Some(message) = message else {
        fix.replace(node, call_source(node, class.source()));
        return;
    };
    if !has_heredoc(message) || (!node.is_parenthesized() && needs_parentheses(node)) {
        let arguments = format!("{}, {}", class.source(), message.source());
        fix.replace(node, call_source(node, &arguments));
        return;
    }
    let end = message.parent().and_then(Node::loc_end);
    let after = message.range().end();
    if end.is_some()
        && let Some(token) = cx.first_token_of(after).filter(|token| token.is_comma())
    {
        fix.remove(after.join(token.range(cx.src)));
    }
    fix.replace(between(class, message), ", ");
    if let Some(end) = end {
        fix.remove(end);
    }
}

fn check_compact<'a>(cx: &Cx<'a>, node: Node<'a>, exception: Node<'a>) {
    let has_hash = exception
        .first_argument()
        .is_some_and(|arg| exception.is(Kind::Send) && arg.is(Kind::Hash));
    let is_complete = new_receiver(exception).is_some() && exception.has_arguments();
    if has_hash || is_complete {
        return;
    }
    let name = node.method_name();
    cx.add(
        node,
        format!("Provide an exception object as an argument to `{name}`."),
        |fix| correct_once(cx, node, || to_compact(fix, node)),
    );
}

fn check_exploded<'a>(cx: &Cx<'a>, node: Node<'a>, exception: Node<'a>) {
    let Some(class) = new_receiver(exception) else {
        return;
    };
    let arguments = exception.arguments();
    let message = arguments.first().copied();
    if arguments.len() > 1
        || message.is_some_and(|arg| arg.is_any(ACCEPTABLE_ARGUMENTS))
        || class
            .const_name()
            .is_some_and(|name| cx.config.strings("AllowedCompactTypes").contains(&name))
    {
        return;
    }
    let name = node.method_name();
    cx.add(
        node,
        format!("Provide an exception class and message as arguments to `{name}`."),
        |fix| correct_once(cx, node, || to_exploded(cx, fix, node, class, message)),
    );
}

fn correct_once<'a>(cx: &Cx<'a>, node: Node<'a>, correct: impl FnOnce()) {
    if !node
        .ancestors()
        .any(|ancestor| ancestor.is(Kind::Send) && cx.is_ignored_node(ancestor))
    {
        correct();
        cx.ignore_node(node);
    }
}

impl<'a> Cop<'a> for RaiseArgs {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(exception) = node.first_argument().filter(|_| node.receiver().is_none()) else {
            return;
        };
        let is_single = node.arguments().len() == 1;
        if cx.is_style("compact") {
            if !is_single {
                check_compact(cx, node, exception);
            }
        } else if is_single {
            check_exploded(cx, node, exception);
        }
    }
}

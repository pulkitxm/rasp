use crate::ast::{Child, LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::sorbet::rbs_comment::is_absurd;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::util::{Space, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Begin,
        Kind::Kwbegin,
        Kind::Ensure,
        Kind::Block,
    ],
    autocorrect: true,
    may_change_code: true,
    make: |_| Box::new(Void),
    ..CopDef::new("Lint/Void")
};

const BINARY_OPERATORS: &[&str] = &[
    "*", "/", "%", "+", "-", "==", "===", "!=", "<", ">", "<=", ">=", "<=>",
];
const UNARY_OPERATORS: &[&str] = &["+@", "-@", "~", "!"];
const METHODS_WITH_BANG_VERSION: &[&str] = &[
    "capitalize",
    "chomp",
    "chop",
    "compact",
    "delete_prefix",
    "delete_suffix",
    "downcase",
    "encode",
    "flatten",
    "gsub",
    "lstrip",
    "merge",
    "next",
    "reject",
    "reverse",
    "rotate",
    "rstrip",
    "scrub",
    "select",
    "shuffle",
    "slice",
    "sort",
    "sort_by",
    "squeeze",
    "strip",
    "sub",
    "succ",
    "swapcase",
    "tr",
    "tr_s",
    "transform_values",
    "unicode_normalize",
    "uniq",
    "upcase",
];

struct Void;

fn is_in_void_context(node: Node<'_>) -> bool {
    node.parent()
        .is_some_and(|parent| parent.last_child() == Child::Node(node) && parent.is_void_context())
}

fn is_operation(node: Node<'_>) -> bool {
    let arguments = node.arguments();
    match arguments.as_slice() {
        [] => UNARY_OPERATORS.contains(&node.method_name()) || node.loc_dot().is_none(),
        [argument] => {
            let after = argument.range().end().join(node.range().end());
            let is_value = match argument.kind() {
                Kind::Hash => argument.is_braces(),
                Kind::Splat | Kind::BlockPass | Kind::ForwardedArgs | Kind::ForwardedRestarg => {
                    false
                }
                _ => true,
            };
            is_value && !after.source().contains(',')
        }
        _ => false,
    }
}

fn check_operator<'a>(cx: &Cx<'a>, expression: Node<'a>) {
    let mut node = expression;
    while node.is(Kind::Begin) {
        let Some(first) = node.node(0) else {
            return;
        };
        node = first;
    }
    let name = node.method_name();
    if !node.is_call()
        || !(BINARY_OPERATORS.contains(&name) || UNARY_OPERATORS.contains(&name))
        || !is_operation(node)
    {
        return;
    }
    let Some(selector) = node.loc_selector() else {
        return;
    };
    let message = format!("Operator `{name}` used in void context.");
    cx.add(selector, message, |fix| {
        if let Some(receiver) = node.receiver().filter(|_| !node.has_arguments()) {
            fix.replace(node, receiver.source());
        } else {
            if let Some(dot) = node.loc_dot() {
                fix.remove(dot);
            }
            fix.replace(
                with_surrounding_space(selector, Space::BOTH.no_newlines()),
                "\n",
            );
        }
    });
}

fn is_entirely_literal(node: Node<'_>) -> bool {
    match node.kind() {
        Kind::Array => node.child_nodes().all(is_entirely_literal),
        Kind::Hash => node
            .pairs()
            .into_iter()
            .flat_map(Node::child_nodes)
            .all(is_entirely_literal),
        Kind::Send | Kind::Csend => {
            node.is_method("freeze") && node.receiver().is_some_and(is_entirely_literal)
        }
        _ => node.is_literal(),
    }
}

fn void_message(node: Node<'_>) -> Option<String> {
    let source = node.source();
    if node.is(Kind::Const) && !node.is_special_keyword() {
        return Some(format!("Constant `{source}` used in void context."));
    }
    if node.is(Kind::Const) || node.kind().is_variable() {
        return Some(format!("Variable `{source}` used in void context."));
    }
    if node.is(Kind::Self_) {
        return Some("`self` used in void context.".to_owned());
    }
    if node.is(Kind::Defined) || node.is_lambda_or_proc() {
        return Some(format!("`{source}` used in void context."));
    }
    let is_literal = is_entirely_literal(node)
        && !node.is_any(&[Kind::Xstr, Kind::Irange, Kind::Erange, Kind::Nil]);
    is_literal.then(|| format!("Literal `{source}` used in void context."))
}

fn remove_expression<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>) {
    let Some(parent) = node.parent() else {
        cx.abort();
        return;
    };
    let is_branch = parent.is_any(&[
        Kind::If,
        Kind::Case,
        Kind::When,
        Kind::CaseMatch,
        Kind::InPattern,
    ]);
    let is_in_setter = node
        .ancestors()
        .find(|n| n.is_any_def())
        .is_some_and(Node::is_assignment_method);
    if is_branch || is_in_setter || (node.is(Kind::Const) && !node.is_special_keyword()) {
        return;
    }
    let range = node
        .loc(LocKey::HeredocEnd)
        .map_or_else(|| node.range(), |end| node.range().join(end));
    fix.remove(with_surrounding_space(range, Space::LEFT));
}

fn check_nonmutating<'a>(cx: &Cx<'a>, node: Node<'a>) {
    let method = node.method_name();
    let suggestion = if ["collect", "map"].contains(&method) {
        "each".to_owned()
    } else if METHODS_WITH_BANG_VERSION.contains(&method) {
        format!("{method}!")
    } else {
        return;
    };
    let message = format!("Method `#{method}` used in void context. Did you mean `#{suggestion}`?");
    cx.add(node, message, |fix| {
        let selector = node.send_node().unwrap_or(node).loc_selector();
        if let Some(selector) = selector {
            fix.replace(selector, suggestion);
        }
    });
}

fn check_plain_expression<'a>(cx: &Cx<'a>, node: Node<'a>) {
    if let Some(message) = void_message(node) {
        let has_code = node.is_literal() || node.is_call();
        let is_kept = has_code && node.descendants().any(|n| n.is(Kind::Begin));
        cx.add(node, message, |fix| {
            if !is_kept {
                remove_expression(cx, fix, node);
            }
        });
    }
    if cx.config.truthy("CheckForMethodsWithNoSideEffects")
        && (node.is_call() || node.is_any_block())
    {
        check_nonmutating(cx, node);
    }
}

fn check_expression<'a>(cx: &Cx<'a>, node: Node<'a>) {
    if is_absurd(cx, node) {
        return;
    }
    match node.kind() {
        Kind::If => {
            if let Some(body) = node.body() {
                check_plain_expression(cx, body);
            }
        }
        Kind::Case | Kind::CaseMatch => {
            let branches = node.when_branches().into_iter().filter_map(Node::body);
            for branch in branches.chain(node.else_branch()) {
                check_expression(cx, branch);
            }
        }
        _ => check_plain_expression(cx, node),
    }
}

fn check_begin<'a>(cx: &Cx<'a>, node: Node<'a>) {
    let is_in_each = node
        .ancestors()
        .find(|n| n.is_any_block())
        .is_some_and(|block| block.is_method("each"));
    let is_in_setter = node
        .parent()
        .is_some_and(|parent| parent.is_any_def() && parent.is_assignment_method());
    let mut expressions: Vec<_> = node.child_nodes().collect();
    if !is_in_void_context(node) || is_in_each || is_in_setter {
        expressions.pop();
    }
    for expression in expressions {
        if !is_in_each {
            check_operator(cx, expression);
        }
        check_expression(cx, expression);
    }
}

impl<'a> Cop<'a> for Void {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        match node.kind() {
            Kind::Begin | Kind::Kwbegin => check_begin(cx, node),
            Kind::Ensure => {
                if let Some(body) = node.node(1).filter(|body| !body.is(Kind::Begin)) {
                    check_expression(cx, body);
                }
            }
            _ => {
                let body = node.body().filter(|body| !body.is(Kind::Begin));
                if let Some(body) = body
                    && is_in_void_context(body)
                    && !node.is_method("each")
                {
                    check_operator(cx, body);
                    check_expression(cx, body);
                }
            }
        }
    }
}

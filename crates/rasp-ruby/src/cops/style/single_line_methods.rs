use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::endless_method_body_help::is_endless_method_body;
use crate::cops::shared::line_break_corrector::{break_line_before, move_comment};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::RubyStr;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defs, Kind::Def],
    autocorrect: true,
    make: |_| Box::new(SingleLineMethods),
    ..CopDef::new("Style/SingleLineMethods")
};

struct SingleLineMethods;

fn needs_parentheses(body: Node<'_>) -> bool {
    body.is(Kind::Send)
        && !body.is_arithmetic_operation()
        && body.has_arguments()
        && !body.is_comparison_method()
}

fn captures_following_code(node: Node<'_>) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    if parent.end_pos() == node.end_pos() {
        return captures_following_code(parent);
    }
    parent.node(0).is_some_and(|first| first.same(node))
        && match parent.kind() {
            Kind::And | Kind::Or => parent.is_logical_operator(),
            Kind::If => parent.is_ternary(),
            Kind::Rescue => parent
                .resbody_branches()
                .first()
                .is_some_and(|branch| branch.first_line() == node.first_line()),
            kind => kind.is_call() || kind.is_range(),
        }
}

fn endless_body<'a>(cx: &Cx<'a>, node: Node<'a>) -> Option<Node<'a>> {
    let cop = "Style/EndlessMethod";
    let is_disallowed = cx.ruby < 30
        || !cx.all.cop_enabled(cop)
        || cx.all.for_cop(cop).str("EnforcedStyle") == Some("disallow");
    node.body().filter(|body| {
        !is_disallowed
            && !node.is_assignment_method()
            && !captures_following_code(node)
            && !body.kind().is_basic_conditional()
            && !body.is_any(&[Kind::Return, Kind::Break, Kind::Next])
            && is_endless_method_body(cx, *body, needs_parentheses(*body))
    })
}

fn body_source(body: Node<'_>) -> String {
    if !needs_parentheses(body) {
        return body.source().to_owned();
    }
    let arguments: Vec<_> = body.arguments().into_iter().map(Node::source).collect();
    let call = format!("{}({})", body.method_name(), arguments.join(", "));
    match body.receiver() {
        Some(receiver) => format!("{}.{call}", receiver.source()),
        None => call,
    }
}

fn endless_arguments(node: Node<'_>) -> String {
    match node.args_node().filter(|_| node.has_arguments()) {
        None => "()".to_owned(),
        Some(args) if args.loc_begin().is_some() => args.source().to_owned(),
        Some(args) => format!("({})", args.source()),
    }
}

fn correct_to_endless<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>, body: Node<'a>) {
    let receiver = match (node.receiver(), node.loc_keyword(), node.loc_name()) {
        (Some(_), Some(keyword), Some(name)) => keyword.end().join(name.begin()).source().lstrip(),
        _ => "",
    };
    let method = format!(
        "def {receiver}{}{} = {}",
        node.method_name(),
        endless_arguments(node),
        body_source(body)
    );
    fix.replace(node, method);
    cx.ignore_node(node);
}

fn correct_to_multiline<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>) {
    let parts = match node.body() {
        Some(body) if body.is(Kind::Begin) && !body.is_parenthesized_call() => {
            body.child_nodes().collect()
        }
        body => Vec::from_iter(body),
    };
    for part in parts {
        break_line_before(cx, fix, node, part.range(), 1);
    }
    if let Some(end) = node.loc_end() {
        break_line_before(cx, fix, node, end, 0);
    }
    move_comment(fix, node, cx.comment_at_line(node.first_line()));
}

impl<'a> Cop<'a> for SingleLineMethods {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is_multiline()
            || node.is_endless()
            || (cx.config.truthy("AllowIfMethodIsEmpty") && node.body().is_none())
        {
            return;
        }
        cx.add(node, "Avoid single-line method definitions.", |fix| {
            if cx.is_part_of_ignored_node(node) {
                return;
            }
            match endless_body(cx, node) {
                Some(body) => correct_to_endless(cx, fix, node, body),
                None => correct_to_multiline(cx, fix, node),
            }
        });
    }
}

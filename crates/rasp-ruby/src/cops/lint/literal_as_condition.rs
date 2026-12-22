use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::{Corrector, Ranged};

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Send,
        Kind::While,
        Kind::Or,
        Kind::And,
        Kind::WhilePost,
        Kind::UntilPost,
        Kind::Case,
        Kind::CaseMatch,
        Kind::If,
        Kind::Until,
    ],
    methods: &["!"],
    autocorrect: true,
    make: |_| Box::new(LiteralAsCondition),
    ..CopDef::new("Lint/LiteralAsCondition")
};

struct LiteralAsCondition;

fn add<'a>(cx: &Cx<'a>, at: impl Ranged<'a>, fix: impl FnOnce(&mut Corrector<'a>)) {
    let range = at.as_range();
    let message = format!("Literal `{}` appeared as a condition.", range.source());
    cx.add(range, message, fix);
}

fn replace<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>, text: impl AsRef<str>) {
    if !node
        .ancestors()
        .any(|ancestor| cx.is_ignored_node(ancestor))
    {
        fix.replace(node, text);
        cx.ignore_node(node);
    }
}

fn is_void_value(node: Option<Node<'_>>) -> bool {
    let mut node = node;
    while let Some(group) = node.filter(|n| n.is(Kind::Begin)) {
        node = group.last_child().node();
    }
    node.is_some_and(|n| n.is_any(&[Kind::Return, Kind::Break, Kind::Next]))
}

fn check_operator<'a>(cx: &Cx<'a>, node: Node<'a>) {
    let (Some(left), Some(right)) = (node.lhs(), node.rhs()) else {
        return;
    };
    let is_constant = if node.is(Kind::And) {
        left.kind().is_truthy_literal()
    } else {
        left.kind().is_falsey_literal()
    };
    if is_constant {
        add(cx, left, |fix| {
            if !is_void_value(Some(right)) {
                replace(cx, fix, node, right.source());
            }
        });
    }
}

fn is_removable(node: Node<'_>) -> bool {
    if node.is_value_used() {
        return false;
    }
    node.parent().is_none_or(|parent| match parent.kind() {
        Kind::Begin | Kind::Kwbegin | Kind::When => true,
        Kind::If | Kind::While | Kind::Until => parent.loc(LocKey::End).is_some(),
        _ => false,
    })
}

const fn removed(is_removable: bool) -> &'static str {
    if is_removable { "" } else { "nil" }
}

fn has_loop_control(node: Node<'_>, body: Node<'_>) -> bool {
    body.each_node()
        .filter(|inner| inner.is_any(&[Kind::Next, Kind::Break, Kind::Redo]))
        .any(|control| {
            !control
                .ancestors()
                .take_while(|ancestor| !ancestor.same(node))
                .any(|ancestor| ancestor.is_any_block() || ancestor.kind().is_loop())
        })
}

fn check_loop<'a>(cx: &Cx<'a>, node: Node<'a>, condition: Node<'a>) {
    let is_while = node.is_any(&[Kind::While, Kind::WhilePost]);
    let endless = if is_while { "true" } else { "false" };
    let kind = condition.kind();
    if condition.source() == endless || !kind.is_literal() {
        return;
    }
    let is_endless = is_while == kind.is_truthy_literal();
    let is_post = node.kind().is_post_condition_loop();
    add(cx, condition, |fix| match (is_endless, is_post) {
        (true, false) => replace(cx, fix, condition, endless),
        (true, true) => {
            let text = node.source().replacen(condition.source(), endless, 1);
            replace(cx, fix, node, text);
        }
        (false, false) => replace(cx, fix, node, removed(is_removable(node))),
        (false, true) => {
            if let Some(body) = node.body()
                && !has_loop_control(node, body)
            {
                let statements: Vec<_> = body.child_nodes().map(Node::source).collect();
                replace(cx, fix, node, statements.join("\n"));
            }
        }
    });
}

fn source_with_comments<'a>(cx: &Cx<'a>, node: Node<'a>) -> &'a str {
    cx.comments_of(node)
        .into_iter()
        .fold(node.range(), |range, comment| range.join(comment.range))
        .source()
}

fn check_if<'a>(cx: &Cx<'a>, node: Node<'a>, condition: Node<'a>) {
    let kind = condition.kind();
    if !kind.is_literal() {
        return;
    }
    let is_met = kind.is_truthy_literal() != node.is_unless();
    let (if_branch, else_branch) = (node.if_branch(), node.else_branch());
    let branch = if is_met { if_branch } else { else_branch };
    let text = match branch {
        None if node.is_elsif() || node.has_else() => return,
        Some(branch) if node.is_elsif() && is_met => {
            format!("else\n  {}", source_with_comments(cx, branch))
        }
        Some(branch) if node.is_elsif() => format!("else\n  {}", branch.source()),
        Some(branch) if !is_met && branch.is_elsif() => {
            format!("{}\nend", branch.source().replacen("elsif", "if", 1))
        }
        Some(branch) => branch.source().to_owned(),
        None => removed(is_removable(node)).to_owned(),
    };
    add(cx, condition, |fix| replace(cx, fix, node, text));
}

fn is_primitive(node: Node<'_>) -> bool {
    if node.is(Kind::Array) {
        node.child_nodes().all(is_primitive)
    } else {
        node.is_basic_literal()
    }
}

fn check_operands<'a>(cx: &Cx<'a>, node: Node<'a>) {
    match node.kind() {
        Kind::Send if node.is_prefix_bang() => {
            if let Some(receiver) = node.receiver() {
                check_operand(cx, receiver);
            }
        }
        Kind::And | Kind::Or => node.child_nodes().for_each(|side| check_operand(cx, side)),
        Kind::Begin if node.child_count() == 1 => {
            node.child_nodes()
                .for_each(|inner| check_operand(cx, inner));
        }
        _ => {}
    }
}

fn check_operand<'a>(cx: &Cx<'a>, node: Node<'a>) {
    if !node.is_literal() {
        check_operands(cx, node);
    } else if !node.parent().is_some_and(|parent| parent.is(Kind::And)) {
        add(cx, node, |_| {});
    }
}

fn check_case<'a>(cx: &Cx<'a>, condition: Node<'a>) {
    if !condition.is(Kind::Dstr) && (!condition.is(Kind::Array) || is_primitive(condition)) {
        check_operand(cx, condition);
    }
}

fn check_when<'a>(cx: &Cx<'a>, branch: Node<'a>) {
    let conditions = branch.conditions();
    if let (Some(first), Some(last)) = (conditions.first(), conditions.last())
        && conditions.iter().all(|condition| condition.is_literal())
    {
        add(cx, first.range().with_end(last.end_pos()), |_| {});
    }
}

impl<'a> Cop<'a> for LiteralAsCondition {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let condition = node.condition();
        match (node.kind(), condition) {
            (Kind::And | Kind::Or, _) => check_operator(cx, node),
            (Kind::If, Some(condition)) => check_if(cx, node, condition),
            (Kind::Case, Some(condition)) if condition.is_literal() => check_case(cx, condition),
            (Kind::Case, None) => {
                for branch in node.when_branches() {
                    check_when(cx, branch);
                }
            }
            (Kind::CaseMatch, Some(condition)) => {
                if node.descendants_of(&[Kind::MatchVar]).next().is_none() {
                    check_case(cx, condition);
                }
            }
            (Kind::Send, Some(receiver)) if receiver.is_literal() => add(cx, receiver, |_| {}),
            (Kind::Send, Some(receiver)) => check_operands(cx, receiver),
            (Kind::While | Kind::Until | Kind::WhilePost | Kind::UntilPost, Some(condition)) => {
                check_loop(cx, node, condition);
            }
            _ => {}
        }
    }
}

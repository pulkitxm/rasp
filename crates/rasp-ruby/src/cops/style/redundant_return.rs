use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::util::{Space, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defs, Kind::Send, Kind::Def],
    methods: &["define_method", "define_singleton_method", "lambda"],
    autocorrect: true,
    make: |_| Box::new(RedundantReturn),
    ..CopDef::new("Style/RedundantReturn")
};

struct RedundantReturn;

fn wrap_children<'a>(fix: &mut Corrector<'a>, node: Node<'a>, before: &str, after: &str) {
    if let (Some(first), Some(last)) = (node.node(0), node.last_child().node()) {
        fix.insert_before(first, before);
        fix.insert_after(last, after);
    }
}

fn correct<'a>(fix: &mut Corrector<'a>, node: Node<'a>) {
    let (Some(first), Some(keyword)) = (node.first_argument(), node.loc_keyword()) else {
        fix.replace(node, "nil");
        return;
    };
    if node.child_count() > 1 {
        wrap_children(fix, node, "[", "]");
    } else if first.is(Kind::Hash) && !first.is_braces() {
        wrap_children(fix, first, "{", "}");
    }
    if node.has_splat_argument() {
        let source = first.source();
        fix.replace(first, source.strip_prefix('*').unwrap_or(source));
    }
    fix.remove(with_surrounding_space(keyword, Space::RIGHT));
}

fn check_return<'a>(cx: &Cx<'a>, node: Node<'a>) {
    let is_multiple = node.child_count() > 1;
    if is_multiple && cx.config.truthy("AllowMultipleReturnValues") {
        return;
    }
    let message = if is_multiple {
        "Redundant `return` detected. To return multiple values, use an array."
    } else {
        "Redundant `return` detected."
    };
    if let Some(keyword) = node.loc_keyword() {
        cx.add(keyword, message, |fix| correct(fix, node));
    }
}

fn check_branch<'a>(cx: &Cx<'a>, node: Option<Node<'a>>) {
    let Some(node) = node else {
        return;
    };
    match node.kind() {
        Kind::Return => check_return(cx, node),
        Kind::Case | Kind::CaseMatch => {
            for branch in node.when_branches() {
                check_branch(cx, branch.body());
            }
            check_branch(cx, node.else_branch());
        }
        Kind::If if !node.is_ternary() => {
            check_branch(cx, node.if_branch());
            check_branch(cx, node.else_branch());
        }
        Kind::Rescue => {
            for branch in node.branches() {
                check_branch(cx, branch);
            }
            if !node.has_else() {
                check_branch(cx, node.body());
            }
        }
        Kind::Resbody => check_branch(cx, node.body()),
        Kind::Ensure => check_branch(cx, node.node(0)),
        Kind::Begin | Kind::Kwbegin => check_branch(cx, node.last_child().node()),
        _ => {}
    }
}

impl<'a> Cop<'a> for RedundantReturn {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is_any_def() {
            check_branch(cx, node.body());
        } else if let Some(block) = node.block_node() {
            check_branch(cx, block.body());
        }
    }
}

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_methods::is_allowed_method;
use crate::cops::shared::allowed_pattern::AllowedPatterns;
use crate::cops::shared::reparse::{Reparse, Tree};
use crate::kind::Kind;
use crate::source::Range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    autocorrect: true,
    make: |cx| {
        Box::new(MethodCallWithoutArgsParentheses {
            patterns: AllowedPatterns::new(cx),
            pending: Vec::new(),
        })
    },
    ..CopDef::new("Style/MethodCallWithoutArgsParentheses")
};

struct MethodCallWithoutArgsParentheses<'a> {
    patterns: AllowedPatterns,
    pending: Vec<Range<'a>>,
}

fn is_mass_assigned(cx: &Cx<'_>, name: &str, assignment: Node<'_>) -> bool {
    assignment
        .masgn_assignments()
        .into_iter()
        .filter(|target| !target.is(Kind::Send))
        .any(|target| {
            if target.is(Kind::Splat) {
                cx.abort();
                return true;
            }
            assigned_name(target) == Some(name)
        })
}

fn is_name_assigned_by(cx: &Cx<'_>, name: &str, assignment: Node<'_>) -> bool {
    if assignment.is(Kind::Masgn) {
        return is_mass_assigned(cx, name, assignment);
    }
    let target = assignment
        .lhs()
        .filter(|_| assignment.kind().is_shorthand_asgn());
    if target.is_some_and(Node::is_call) {
        return false;
    }
    assignment
        .loc_name()
        .or_else(|| target.and_then(Node::loc_name))
        .is_some_and(|range| range.is(name))
}

fn assigned_name(target: Node<'_>) -> Option<&str> {
    if target.is(Kind::Casgn) {
        target.sym(1)
    } else {
        target.sym(0)
    }
}

fn is_same_name_assigned(cx: &Cx<'_>, node: Node<'_>) -> bool {
    node.receiver().is_none()
        && node.ancestors().any(|ancestor| {
            ancestor.kind().is_assignment() && is_name_assigned_by(cx, node.method_name(), ancestor)
        })
}

fn is_it_in_block(node: Node<'_>) -> bool {
    node.is_method("it")
        && node.receiver().is_none()
        && !node.is_block_literal()
        && node
            .ancestors()
            .find(|ancestor| ancestor.is_any_block())
            .is_some_and(|block| {
                block
                    .args_node()
                    .is_none_or(|arguments| arguments.expr().is_none())
            })
}

impl<'a> Cop<'a> for MethodCallWithoutArgsParentheses<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.has_arguments()
            || !node.is_parenthesized()
            || node.is_camel_case_method()
            || node.is_implicit_call()
            || node.is_prefix_not()
            || node.parent().is_some_and(|parent| parent.is(Kind::Optarg))
            || is_allowed_method(cx.config, node.method_name())
            || self.patterns.matches(cx, node.method_name())
            || is_same_name_assigned(cx, node)
            || is_it_in_block(node)
        {
            return;
        }
        if let (Some(begin), Some(end)) = (node.loc_begin(), node.loc_end()) {
            let range = begin.join(end);
            if !cx.contains_comment(range) {
                self.pending.push(range);
            }
        }
    }

    fn on_investigation_end(&mut self, cx: &Cx<'a>) {
        let mut reparse = Reparse::new(str::to_owned, |kind, children| Tree::Node(kind, children));
        for range in reparse.verified(cx, &self.pending, |fix, range| fix.remove(range)) {
            let message = "Do not use parentheses for method calls with no arguments.";
            cx.add(range, message, |fix| fix.remove(range));
        }
    }
}

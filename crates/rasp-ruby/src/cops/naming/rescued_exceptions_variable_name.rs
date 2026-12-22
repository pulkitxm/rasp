use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Resbody],
    autocorrect: true,
    make: |cx| {
        Box::new(RescuedExceptionsVariableName {
            preferred: cx.config.str("PreferredName").unwrap_or("e"),
        })
    },
    ..CopDef::new("Naming/RescuedExceptionsVariableName")
};

struct RescuedExceptionsVariableName<'a> {
    preferred: &'a str,
}

struct Renaming<'n> {
    old: &'n str,
    new: &'n str,
}

impl Renaming<'_> {
    fn is_assigned(&self, node: Node<'_>) -> bool {
        if node.is(Kind::Masgn) {
            node.descendants_of(&[Kind::Lvasgn])
                .any(|target| target.sym(0) == Some(self.old))
        } else {
            node.sym(0) == Some(self.old)
        }
    }

    fn correct<'a>(&self, fix: &mut Corrector<'a>, node: Option<Node<'a>>) -> bool {
        let Some(node) = node else {
            return false;
        };
        for child in node.each_node() {
            match child.kind() {
                Kind::Lvar if self.is_assigned(child) => {
                    let pair = child
                        .parent()
                        .filter(|p| p.is(Kind::Pair) && p.is_value_omission());
                    if let Some(colon) = pair.and_then(Node::loc_operator) {
                        fix.replace(colon, format!(": {}", self.new));
                    } else {
                        fix.replace(child, self.new);
                    }
                }
                Kind::Lvasgn | Kind::Masgn if self.is_assigned(child) => {
                    self.correct(fix, child.rhs());
                    return true;
                }
                _ => {}
            }
        }
        false
    }
}

fn variable_name(variable: Node<'_>) -> Option<&str> {
    match variable.kind() {
        Kind::Casgn => variable.sym(1),
        Kind::Lvasgn | Kind::Ivasgn | Kind::Cvasgn | Kind::Gvasgn => variable.sym(0),
        _ => None,
    }
}

impl<'a> Cop<'a> for RescuedExceptionsVariableName<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(variable) = node.node(1) else {
            return;
        };
        let Some(old) = variable_name(variable) else {
            return;
        };
        let new = if old.starts_with('_') {
            format!("_{}", self.preferred)
        } else {
            self.preferred.to_owned()
        };
        if new == old
            || node.ancestor_of(&[Kind::Resbody]).is_some()
            || node
                .descendants_of(&[Kind::Lvar])
                .any(|used| used.sym(0) == Some(self.preferred))
        {
            return;
        }
        cx.add(
            variable,
            format!("Use `{new}` instead of `{old}`."),
            |fix| {
                let block = node
                    .parent()
                    .and_then(|rescue| rescue.ancestor_of(&[Kind::Kwbegin]));
                if block
                    .and_then(Node::parent)
                    .is_some_and(|parent| parent.is_call())
                {
                    return;
                }
                let renaming = Renaming { old, new: &new };
                fix.replace(variable, &new);
                if renaming.correct(fix, node.body()) {
                    return;
                }
                for sibling in block.map(Node::right_siblings).unwrap_or_default() {
                    if sibling.node().is_some() && renaming.correct(fix, sibling.node()) {
                        break;
                    }
                }
            },
        );
    }
}

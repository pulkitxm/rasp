use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    make: |cx| {
        Box::new(BlockNesting {
            max: cx.config.int("Max").unwrap_or(0),
            count_blocks: cx.config.truthy("CountBlocks"),
            count_modifier_forms: cx.config.truthy("CountModifierForms"),
        })
    },
    ..CopDef::new("Metrics/BlockNesting")
};

struct BlockNesting {
    max: i64,
    count_blocks: bool,
    count_modifier_forms: bool,
}

impl BlockNesting {
    fn is_level(&self, node: Node<'_>) -> bool {
        match node.kind() {
            Kind::If => !node.is_elsif() && (self.count_modifier_forms || !node.is_modifier_form()),
            _ => true,
        }
    }

    fn is_considered(&self, node: Node<'_>) -> bool {
        match node.kind() {
            Kind::Case
            | Kind::CaseMatch
            | Kind::If
            | Kind::While
            | Kind::WhilePost
            | Kind::Until
            | Kind::UntilPost
            | Kind::For
            | Kind::Resbody => true,
            kind => self.count_blocks && kind.is_any_block(),
        }
    }

    fn check<'a>(&self, cx: &Cx<'a>, node: Node<'a>, mut level: i64) {
        if self.is_considered(node) {
            level += i64::from(self.is_level(node));
            if level > self.max && !cx.is_part_of_ignored_node(node) {
                let message = format!("Avoid more than {} levels of block nesting.", self.max);
                cx.add(node, message, |_| cx.ignore_node(node));
            }
        }
        for child in node.child_nodes() {
            self.check(cx, child, level);
        }
    }
}

impl<'a> Cop<'a> for BlockNesting {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        if let Some(root) = cx.root {
            self.check(cx, root, 0);
        }
    }
}

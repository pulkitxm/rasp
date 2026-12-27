use crate::attachment::is_beside_comment;
use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{
    ABSTRACT_KEYWORD, ACTUAL_KEYWORD, ANNOTATION_ENTRY, ANNOTATION_KEYWORD, COMPANION_KEYWORD,
    CONST_KEYWORD, CONTEXT_PARAMETER_LIST, DATA_KEYWORD, ENUM_KEYWORD, EXPECT_KEYWORD,
    EXTERNAL_KEYWORD, FINAL_KEYWORD, INFIX_KEYWORD, INLINE_KEYWORD, INNER_KEYWORD,
    INTERNAL_KEYWORD, Kind, KindSet, LATEINIT_KEYWORD, MODIFIER_LIST, OPEN_KEYWORD,
    OPERATOR_KEYWORD, OVERRIDE_KEYWORD, PRIVATE_KEYWORD, PROTECTED_KEYWORD, PUBLIC_KEYWORD,
    SEALED_KEYWORD, SUSPEND_KEYWORD, TAILREC_KEYWORD, VARARG_KEYWORD,
};
use crate::tree::{Node, Tree};

const ORDER: &[Kind] = &[
    ANNOTATION_ENTRY,
    CONTEXT_PARAMETER_LIST,
    PUBLIC_KEYWORD,
    PROTECTED_KEYWORD,
    PRIVATE_KEYWORD,
    INTERNAL_KEYWORD,
    EXPECT_KEYWORD,
    ACTUAL_KEYWORD,
    FINAL_KEYWORD,
    OPEN_KEYWORD,
    ABSTRACT_KEYWORD,
    SEALED_KEYWORD,
    CONST_KEYWORD,
    EXTERNAL_KEYWORD,
    OVERRIDE_KEYWORD,
    LATEINIT_KEYWORD,
    TAILREC_KEYWORD,
    VARARG_KEYWORD,
    SUSPEND_KEYWORD,
    INNER_KEYWORD,
    ENUM_KEYWORD,
    ANNOTATION_KEYWORD,
    COMPANION_KEYWORD,
    INLINE_KEYWORD,
    INFIX_KEYWORD,
    OPERATOR_KEYWORD,
    DATA_KEYWORD,
];

#[derive(Default)]
pub struct ModifierOrderRule {
    careful: bool,
}

fn position(kind: Kind) -> Option<usize> {
    ORDER.iter().position(|other| *other == kind)
}

fn description(tree: &Tree, modifiers: &[(usize, Node)]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for (_, modifier) in modifiers {
        if tree.kind(*modifier) != ANNOTATION_ENTRY {
            parts.push(tree.text(*modifier).into_owned());
        } else if parts.is_empty() {
            parts.push("@Annotation...".to_owned());
        }
    }
    parts.join(" ")
}

impl Rule for ModifierOrderRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[MODIFIER_LIST])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.careful = config.careful;
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != MODIFIER_LIST {
            return Ok(());
        }
        let modifiers: Vec<(usize, Node)> = tree
            .children(node)
            .filter_map(|child| Some((position(tree.kind(child))?, child)))
            .collect();
        if modifiers.is_sorted_by_key(|(position, _)| *position) {
            return Ok(());
        }
        let mut sorted = modifiers.clone();
        sorted.sort_by_key(|(position, _)| *position);
        let message = format!(
            "Incorrect modifier order (should be '{}')",
            description(tree, &sorted)
        );
        let fix = emitter.emit_unless(
            self.careful && is_beside_comment(tree, node),
            tree.start(node),
            message,
        );
        if fix {
            for ((_, old), (_, new)) in modifiers.into_iter().zip(sorted) {
                let new = tree.copy(new);
                tree.replace(old, new);
            }
        }
        Ok(())
    }
}

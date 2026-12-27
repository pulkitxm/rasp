use crate::config::{CodeStyle, Config};
use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{
    BLOCK, CLASS, CLASS_BODY, CLASS_INITIALIZER, EQ, FUN, FUNCTION_LITERAL, KindSet, LBRACE,
    OBJECT_DECLARATION, OBJECT_LITERAL, PROPERTY, PROPERTY_ACCESSOR, RETURN_KEYWORD,
    VALUE_ARGUMENT, WHEN,
};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct BlankLineBeforeDeclarationRule {
    disabled: bool,
}

fn follows_opening_brace(tree: &Tree, node: Node, parent: Node) -> bool {
    tree.find_child(parent, LBRACE)
        .and_then(|brace| tree.next_code_sibling(brace))
        == Some(node)
}

fn is_first_in_block(tree: &Tree, node: Node, block: Node) -> bool {
    follows_opening_brace(tree, node, block)
        || (tree.is_kind(tree.parent(block), FUNCTION_LITERAL) && tree.first(block) == Some(node))
}

fn is_consecutive_property(tree: &Tree, node: Node) -> bool {
    let related = [PROPERTY, PROPERTY_ACCESSOR];
    tree.prev_code_sibling(node).is_some_and(|previous| {
        tree.is_any_kind(previous, &related) || tree.is_any_kind(tree.parent(previous), &related)
    })
}

fn is_allowed(tree: &Tree, node: Node) -> bool {
    let Some(parent) = tree.parent(node) else {
        return false;
    };
    let kind = tree.kind(node);
    match tree.kind(parent) {
        CLASS_BODY if follows_opening_brace(tree, node, parent) => return true,
        BLOCK if kind == PROPERTY || is_first_in_block(tree, node, parent) => return true,
        _ => {}
    }
    match kind {
        PROPERTY => tree.kind(parent) == WHEN || is_consecutive_property(tree, node),
        FUN => {
            tree.kind(parent) == VALUE_ARGUMENT
                || tree.is_any_kind(tree.prev_code_sibling(node), &[EQ, RETURN_KEYWORD])
        }
        OBJECT_DECLARATION => tree.kind(parent) == OBJECT_LITERAL,
        _ => false,
    }
}

impl Rule for BlankLineBeforeDeclarationRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[CLASS, CLASS_INITIALIZER, FUN, OBJECT_DECLARATION, PROPERTY])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.disabled = config.code_style == CodeStyle::IntellijIdea;
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if self.disabled {
            emitter.stop();
            return Ok(());
        }
        if !matches!(
            tree.kind(node),
            CLASS | CLASS_INITIALIZER | FUN | OBJECT_DECLARATION | PROPERTY
        ) || is_allowed(tree, node)
        {
            return Ok(());
        }
        let is_separated = tree
            .prev_leaf(node)
            .is_none_or(|leaf| tree.leaf_text(leaf).starts_with("\n\n"));
        if !is_separated
            && emitter.emit(
                tree.start(node),
                "Expected a blank line for this declaration",
            )
        {
            let indent = format!("\n{}", tree.indent(node));
            tree.upsert_white_space_before(node, &indent);
        }
        Ok(())
    }
}

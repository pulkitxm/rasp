use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{
    ANNOTATION_ENTRY, CLASS, CLASS_INITIALIZER, DESTRUCTURING_DECLARATION, ENUM_ENTRY, FUN,
    KindSet, OBJECT_DECLARATION, PROPERTY, PROPERTY_ACCESSOR, SCRIPT_INITIALIZER,
    SECONDARY_CONSTRUCTOR, TYPEALIAS,
};
use crate::tree::{Node, Tree};

const DECLARATIONS: KindSet = KindSet::new(&[
    CLASS,
    OBJECT_DECLARATION,
    FUN,
    PROPERTY,
    DESTRUCTURING_DECLARATION,
    TYPEALIAS,
    CLASS_INITIALIZER,
    SECONDARY_CONSTRUCTOR,
    ENUM_ENTRY,
    SCRIPT_INITIALIZER,
]);

#[derive(Default)]
pub struct SpacingBetweenDeclarationsWithAnnotationsRule;

pub(super) fn is_declaration(tree: &Tree, node: Node) -> bool {
    DECLARATIONS.contains(tree.kind(node))
}

fn is_declaration_or_accessor(tree: &Tree, node: Node) -> bool {
    is_declaration(tree, node) || tree.kind(node) == PROPERTY_ACCESSOR
}

fn is_blank_line(tree: &Tree, node: Node) -> bool {
    tree.is_white_space(node) && tree.leaf_text(node).matches('\n').count() > 1
}

fn has_blank_line_before(tree: &Tree, node: Node, previous: Node) -> bool {
    tree.leaves_before(node)
        .take_while(|leaf| !tree.is_code(*leaf) && *leaf != previous)
        .any(|leaf| is_blank_line(tree, leaf))
}

impl Rule for SpacingBetweenDeclarationsWithAnnotationsRule {
    fn kinds(&self) -> KindSet {
        DECLARATIONS.or(KindSet::new(&[PROPERTY_ACCESSOR]))
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if !is_declaration_or_accessor(tree, node) || !tree.has_modifier(node, ANNOTATION_ENTRY) {
            return Ok(());
        }
        let Some(previous) = tree
            .prev_code_sibling(node)
            .filter(|previous| is_declaration_or_accessor(tree, *previous))
        else {
            return Ok(());
        };
        if has_blank_line_before(tree, node, previous) {
            return Ok(());
        }
        let space = tree
            .prev_code_leaf(node)
            .and_then(|leaf| {
                tree.next_leaf_where(leaf, |leaf| tree.is_white_space_with_newline(leaf))
            })
            .or_crash()?;
        if emitter.emit(
            tree.start(space) + 1,
            "Declarations and declarations with annotations should have an empty space between.",
        ) {
            let text = format!("\n{}", tree.indent(node));
            tree.replace_text_with(space, &text);
        }
        Ok(())
    }
}

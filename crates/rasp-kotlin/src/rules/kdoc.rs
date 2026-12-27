use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{
    CLASS, ENUM_ENTRY, FILE, FUN, KDOC, KindSet, OBJECT_DECLARATION, PROPERTY,
    SECONDARY_CONSTRUCTOR, TYPEALIAS, VALUE_PARAMETER,
};
use crate::tree::{Node, Tree};

const DOCUMENTED: KindSet = KindSet::new(&[
    CLASS,
    ENUM_ENTRY,
    FUN,
    OBJECT_DECLARATION,
    PROPERTY,
    SECONDARY_CONSTRUCTOR,
    TYPEALIAS,
    VALUE_PARAMETER,
]);

#[derive(Default)]
pub struct KdocRule;

impl Rule for KdocRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[KDOC])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != KDOC {
            return Ok(());
        }
        let Some(parent) = tree.parent(node) else {
            return Ok(());
        };
        let kind = tree.kind(parent);
        if DOCUMENTED.contains(kind) {
            if tree.first(parent) != Some(node) {
                emitter.report(
                    tree.start(node),
                    format!(
                        "A KDoc is allowed only at start of '{}'",
                        kind.name().to_lowercase()
                    ),
                );
            }
        } else if kind == FILE {
            emitter.report(tree.start(node), "A dangling toplevel KDoc is not allowed");
        } else {
            emitter.report(
                tree.start(node),
                format!(
                    "A KDoc is not allowed inside '{}'",
                    kind.name().to_lowercase()
                ),
            );
        }
        Ok(())
    }
}

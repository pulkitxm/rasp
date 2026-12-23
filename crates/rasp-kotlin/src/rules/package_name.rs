use super::class_naming::is_camel_case;
use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{DOT_QUALIFIED_EXPRESSION, KindSet, PACKAGE_DIRECTIVE, REFERENCE_EXPRESSION};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct PackageNameRule;

impl Rule for PackageNameRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[PACKAGE_DIRECTIVE])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != PACKAGE_DIRECTIVE {
            return Ok(());
        }
        let Some(expression) = tree
            .first(node)
            .and_then(|first| tree.next_code_sibling(first))
            .filter(|name| {
                tree.is_any_kind(*name, &[DOT_QUALIFIED_EXPRESSION, REFERENCE_EXPRESSION])
            })
        else {
            return Ok(());
        };
        let name = tree.text(expression);
        if name.contains('_') {
            emitter.report(
                tree.start(expression),
                "Package name must not contain underscore",
            );
        } else if !name.split('.').all(is_camel_case) {
            emitter.report(
                tree.start(expression),
                "Package name contains a disallowed character",
            );
        }
        Ok(())
    }
}

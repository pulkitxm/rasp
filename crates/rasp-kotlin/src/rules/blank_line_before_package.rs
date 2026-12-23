use super::blank_line_between_when_conditions::contains_blank_line;
use crate::config::{CodeStyle, Config};
use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{IMPORT_LIST, KindSet, PACKAGE_DIRECTIVE};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct BlankLineBeforePackage {
    disabled: bool,
}

pub(super) fn add_blank_line_before(
    tree: &mut Tree,
    node: Node,
    emitter: &mut Emitter,
    message: &'static str,
) {
    let is_separated = tree
        .prev_leaf(node)
        .is_none_or(|leaf| contains_blank_line(tree, leaf));
    if !is_separated && emitter.emit(tree.start(node), message) {
        let indent = format!("\n{}", tree.indent(node));
        tree.upsert_white_space_before(node, &indent);
    }
}

impl Rule for BlankLineBeforePackage {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[PACKAGE_DIRECTIVE, IMPORT_LIST])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.disabled = config.code_style == CodeStyle::IntellijIdea;
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if self.disabled {
            emitter.stop();
            return Ok(());
        }
        match tree.kind(node) {
            PACKAGE_DIRECTIVE => {
                if tree.first(node).is_some() {
                    add_blank_line_before(
                        tree,
                        node,
                        emitter,
                        "Expected a blank line before the package statement",
                    );
                }
                emitter.stop();
            }
            IMPORT_LIST => emitter.stop(),
            _ => {}
        }
        Ok(())
    }
}

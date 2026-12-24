use super::blank_line_before_package::add_blank_line_before;
use crate::config::{CodeStyle, Config};
use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{FILE_ANNOTATION_LIST, IMPORT_LIST, KindSet, PACKAGE_DIRECTIVE};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct BlankLineBeforeFileAnnotation {
    disabled: bool,
}

impl Rule for BlankLineBeforeFileAnnotation {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[FILE_ANNOTATION_LIST, PACKAGE_DIRECTIVE, IMPORT_LIST])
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
            FILE_ANNOTATION_LIST => {
                add_blank_line_before(
                    tree,
                    node,
                    emitter,
                    "Expected a blank line before the file annotation(s)",
                );
                emitter.stop();
            }
            PACKAGE_DIRECTIVE | IMPORT_LIST => emitter.stop(),
            _ => {}
        }
        Ok(())
    }
}

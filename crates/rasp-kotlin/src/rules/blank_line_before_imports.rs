use super::blank_line_between_when_conditions::newlines;
use crate::config::{CodeStyle, Config};
use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{IMPORT_LIST, KindSet, PACKAGE_DIRECTIVE};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct BlankLineBeforeImports {
    careful: bool,
    disabled: bool,
}

impl Rule for BlankLineBeforeImports {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[PACKAGE_DIRECTIVE])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.careful = config.careful;
        self.disabled = config.code_style == CodeStyle::IntellijIdea;
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if self.disabled {
            emitter.stop();
            return Ok(());
        }
        if tree.kind(node) != PACKAGE_DIRECTIVE {
            return Ok(());
        }
        let space = tree
            .siblings(node)
            .take_while(|sibling| tree.kind(*sibling) != IMPORT_LIST)
            .find(|sibling| tree.is_white_space_with_newline(*sibling));
        let Some(space) = space.filter(|space| newlines(tree, *space) == 1) else {
            return Ok(());
        };
        emitter.hold(self.careful && tree.prev_code_leaf(space).is_none());
        let fix = emitter.emit(
            tree.start(space) + 1,
            "Expected a blank line before the import(s)",
        );
        emitter.hold(false);
        if fix {
            tree.replace_text_with(space, "\n\n");
        }
        Ok(())
    }
}

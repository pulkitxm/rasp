use super::blank_line_between_when_conditions::contains_blank_line;
use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{CLASS_BODY, KindSet};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct NoEmptyFirstLineInClassBodyRule {
    indent: String,
}

impl Rule for NoEmptyFirstLineInClassBodyRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[CLASS_BODY])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.indent = config.indent_config().indent;
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != CLASS_BODY {
            return Ok(());
        }
        let brace = tree.first(node).or_crash()?;
        if let Some(space) = tree.next_leaf(brace)
            && contains_blank_line(tree, space)
            && emitter.emit(
                tree.start(space) + 1,
                "Class body should not start with blank line",
            )
        {
            let indent = format!("{}{}", tree.indent(node), self.indent);
            tree.replace_text_with(space, &indent);
        }
        Ok(())
    }
}

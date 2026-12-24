use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::KindSet;
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct FinalNewlineRule {
    insert: bool,
}

impl Rule for FinalNewlineRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.insert = config.insert_final_newline();
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        emitter.stop();
        if !tree.is_root(node) || tree.is_empty(node) {
            return Ok(());
        }
        let last = tree.last_child_leaf_or_self(node);
        let has_newline = tree.is_white_space_with_newline(last);
        if self.insert
            && !has_newline
            && emitter.emit(tree.len(node) - 1, "File must end with a newline (\\n)")
        {
            let newline = tree.new_white_space("\n");
            tree.append(node, newline);
        } else if !self.insert
            && has_newline
            && emitter.emit(
                tree.start(last),
                "Redundant newline (\\n) at the end of file",
            )
        {
            tree.remove(last);
        }
        Ok(())
    }
}

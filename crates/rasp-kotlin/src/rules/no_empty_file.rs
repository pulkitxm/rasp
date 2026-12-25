use super::filename::base_name;
use super::no_single_line_block_comment::is_blank;
use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{IMPORT_LIST, KindSet, PACKAGE_DIRECTIVE, SCRIPT};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct NoEmptyFileRule {
    path: String,
}

fn has_content(tree: &Tree, node: Node) -> bool {
    match tree.kind(node) {
        PACKAGE_DIRECTIVE | IMPORT_LIST => false,
        SCRIPT => !tree.text(node).chars().all(is_blank),
        _ => tree.is_code(node),
    }
}

impl Rule for NoEmptyFileRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.path.clone_from(&config.file_path);
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.is_root(node) && !tree.children(node).any(|child| has_content(tree, child)) {
            let name = base_name(&self.path);
            emitter.report(0, format!("File '{name}' should not be empty"));
        }
        Ok(())
    }
}

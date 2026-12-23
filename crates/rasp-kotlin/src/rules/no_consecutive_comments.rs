use super::blank_line_between_when_conditions::contains_blank_line;
use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{BLOCK_COMMENT, EOL_COMMENT, KDOC_END, KDOC_START, Kind, KindSet};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct NoConsecutiveCommentsRule;

const fn description(kind: Kind) -> &'static str {
    match kind {
        EOL_COMMENT => "an EOL comment",
        BLOCK_COMMENT => "a block comment",
        _ => "a KDoc",
    }
}

impl Rule for NoConsecutiveCommentsRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[EOL_COMMENT, BLOCK_COMMENT, KDOC_START])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        let kind = tree.kind(node);
        if !matches!(kind, EOL_COMMENT | BLOCK_COMMENT | KDOC_START) {
            return Ok(());
        }
        let Some(previous) = tree
            .prev_leaf_where(node, |leaf| !tree.is_white_space(leaf))
            .map(|leaf| tree.kind(leaf))
        else {
            return Ok(());
        };
        let condition = match (previous, kind) {
            (KDOC_END, KDOC_START) | (BLOCK_COMMENT, BLOCK_COMMENT) => "",
            (KDOC_END, _) => ". Reversed order is allowed though when separated by a newline.",
            (EOL_COMMENT | BLOCK_COMMENT, _)
                if previous != kind
                    && !tree
                        .prev_leaf(node)
                        .is_some_and(|leaf| contains_blank_line(tree, leaf)) =>
            {
                " unless separated by a blank line"
            }
            _ => return Ok(()),
        };
        emitter.report(
            tree.start(node),
            format!(
                "{} may not be preceded by {}{condition}",
                description(kind),
                description(previous)
            ),
        );
        Ok(())
    }
}

use super::parameter_wrapping::{Declaration, DeclarationWrapping};
use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{
    CALL_EXPRESSION, COLON, DOT_QUALIFIED_EXPRESSION, EQ, KindSet, PROPERTY, TYPE_REFERENCE,
};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct PropertyWrappingRule {
    wrapping: Option<DeclarationWrapping>,
}

impl Rule for PropertyWrappingRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[PROPERTY])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.wrapping = Some(DeclarationWrapping::new(config));
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != PROPERTY {
            return Ok(());
        }
        self.wrapping.as_ref().or_crash()?.visit(
            tree,
            node,
            Declaration::Property,
            &[
                COLON,
                TYPE_REFERENCE,
                EQ,
                DOT_QUALIFIED_EXPRESSION,
                CALL_EXPRESSION,
            ],
            emitter,
        );
        Ok(())
    }
}

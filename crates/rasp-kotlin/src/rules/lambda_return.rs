use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{
    BLOCK, CALL_EXPRESSION, FUNCTION_LITERAL, IDENTIFIER, KindSet, LABEL, LABEL_QUALIFIER,
    LABELED_EXPRESSION, LAMBDA_ARGUMENT, LAMBDA_EXPRESSION, REFERENCE_EXPRESSION, RETURN,
};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct LambdaReturnRule;

fn last_return(tree: &Tree, literal: Node) -> Option<Node> {
    let block = tree.find_child(literal, BLOCK)?;
    tree.children(block)
        .filter(|child| tree.kind(*child) == RETURN)
        .last()
        .filter(|node| tree.next_code_sibling(*node).is_none())
}

fn label_name(tree: &Tree, qualifier: Node) -> Option<&str> {
    let label = tree.find_child(qualifier, LABEL)?;
    let identifier = tree.find_child(label, IDENTIFIER)?;
    Some(tree.leaf_text(identifier))
}

fn lambda_name(tree: &Tree, node: Node) -> Option<&str> {
    let lambda = tree.find_parent(node, LAMBDA_EXPRESSION)?;
    if tree.is_kind(tree.parent(lambda), LABELED_EXPRESSION) {
        return tree
            .prev_code_sibling(lambda)
            .filter(|label| tree.kind(*label) == LABEL_QUALIFIER)
            .and_then(|label| label_name(tree, label));
    }
    let argument = tree.find_parent(lambda, LAMBDA_ARGUMENT)?;
    let call = tree.find_parent(argument, CALL_EXPRESSION)?;
    let reference = tree.find_child(call, REFERENCE_EXPRESSION)?;
    let identifier = tree.find_child(reference, IDENTIFIER)?;
    Some(tree.leaf_text(identifier))
}

fn unnecessary_return(tree: &Tree, literal: Node) -> Option<(Node, Vec<Node>)> {
    let node = last_return(tree, literal)?;
    let label = tree.find_child(node, LABEL_QUALIFIER)?;
    let value: Vec<Node> = tree
        .siblings(label)
        .skip_while(|sibling| tree.is_white_space(*sibling))
        .collect();
    (!value.is_empty() && label_name(tree, label) == lambda_name(tree, node))
        .then_some((node, value))
}

impl Rule for LambdaReturnRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[FUNCTION_LITERAL])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) == FUNCTION_LITERAL
            && let Some((node, value)) = unnecessary_return(tree, node)
            && emitter.emit(tree.start(node), "Unnecessary return")
        {
            for sibling in value {
                tree.insert_before(node, sibling);
            }
            tree.remove(node);
        }
        Ok(())
    }
}

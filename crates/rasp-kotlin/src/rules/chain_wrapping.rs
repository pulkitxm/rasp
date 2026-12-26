use super::binary_expression_wrapping::Layout;
use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{
    ANDAND, AS_KEYWORD, AS_SAFE, COMMA, DIV, DIVEQ, DOT, ELSE_KEYWORD, ELVIS, EQ, EQEQ, EQEQEQ,
    EXCL, EXCLEQ, EXCLEQEQEQ, EXCLEXCL, GT, GTEQ, IDENTIFIER, IN_KEYWORD, IS_KEYWORD, KindSet,
    LBRACE, LPAR, LT, LTEQ, MINUS, MINUSEQ, MINUSMINUS, MUL, MULTEQ, NOT_IN, NOT_IS,
    OPERATION_REFERENCE, OROR, PERC, PERCEQ, PLUS, PLUSEQ, PLUSPLUS, PREFIX_EXPRESSION, RANGE,
    RANGE_UNTIL, SAFE_ACCESS,
};
use crate::tree::{Node, Tree};

const NEXT_LINE_TOKENS: KindSet = KindSet::new(&[DOT, SAFE_ACCESS, ELVIS]);
const PREFIX_TOKENS: KindSet = KindSet::new(&[PLUS, MINUS]);
const SAME_LINE_TOKENS: KindSet = KindSet::new(&[MUL, DIV, PERC, ANDAND, OROR]).or(PREFIX_TOKENS);
const BEFORE_SPREAD: KindSet = KindSet::new(&[
    LPAR,
    COMMA,
    LBRACE,
    ELSE_KEYWORD,
    AS_KEYWORD,
    AS_SAFE,
    IS_KEYWORD,
    IN_KEYWORD,
    DOT,
    PLUSPLUS,
    MINUSMINUS,
    EXCLEXCL,
    MUL,
    PLUS,
    MINUS,
    EXCL,
    DIV,
    PERC,
    LT,
    GT,
    LTEQ,
    GTEQ,
    EQEQEQ,
    EXCLEQEQEQ,
    EQEQ,
    EXCLEQ,
    ANDAND,
    OROR,
    SAFE_ACCESS,
    ELVIS,
    RANGE,
    RANGE_UNTIL,
    EQ,
    MULTEQ,
    DIVEQ,
    PERCEQ,
    PLUSEQ,
    MINUSEQ,
    NOT_IN,
    NOT_IS,
    IDENTIFIER,
]);

#[derive(Default)]
pub struct ChainWrappingRule {
    layout: Layout,
}

impl Rule for ChainWrappingRule {
    fn kinds(&self) -> KindSet {
        NEXT_LINE_TOKENS.or(SAME_LINE_TOKENS)
    }

    fn before_first_node(&mut self, config: &Config) {
        self.layout = Layout::new(config);
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        let kind = tree.kind(node);
        if NEXT_LINE_TOKENS.contains(kind) && !tree.is_part_of_comment(node) {
            self.move_to_next_line(tree, node, emitter);
        } else if SAME_LINE_TOKENS.contains(kind) && !tree.is_part_of_comment(node) {
            move_to_previous_line(tree, node, emitter)?;
        }
        Ok(())
    }
}

impl ChainWrappingRule {
    fn move_to_next_line(&self, tree: &mut Tree, node: Node, emitter: &mut Emitter) {
        let Some(before_next) = tree
            .next_code_leaf(node)
            .and_then(|leaf| tree.prev_leaf(leaf))
            .filter(|leaf| tree.is_white_space_with_newline(*leaf))
        else {
            return;
        };
        let is_elvis = tree.kind(node) == ELVIS;
        if is_elvis && is_followed_by_comment(tree, node) {
            return;
        }
        let message = format!("Line must not end with '{}'", tree.leaf_text(node));
        if !emitter.emit(tree.start(node), message) {
            return;
        }
        if is_elvis {
            let indent = self.layout.child_indent(tree, node);
            tree.upsert_white_space_before(node, &indent);
            tree.upsert_white_space_after(node, " ");
            return;
        }
        if tree.is_white_space(tree.prev_leaf(node))
            && let Some(next) = tree
                .next_leaf(node)
                .filter(|next| tree.is_white_space(*next))
        {
            tree.remove(next);
        }
        tree.remove(node);
        tree.insert_after(before_next, node);
    }
}

fn is_followed_by_comment(tree: &Tree, node: Node) -> bool {
    tree.leaves(node).next().is_some_and(|leaf| {
        tree.is_white_space_without_newline(leaf) || tree.is_part_of_comment(leaf)
    })
}

fn is_spread(tree: &Tree, node: Node) -> bool {
    tree.kind(node) == MUL
        && tree
            .prev_code_leaf(node)
            .is_some_and(|leaf| BEFORE_SPREAD.contains(tree.kind(leaf)))
}

fn is_prefix(tree: &Tree, node: Node) -> bool {
    PREFIX_TOKENS.contains(tree.kind(node))
        && tree.is_kind(
            tree.parent(node).and_then(|parent| tree.parent(parent)),
            PREFIX_EXPRESSION,
        )
}

fn move_to_previous_line(tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
    if is_spread(tree, node) || is_prefix(tree, node) {
        return Ok(());
    }
    let Some(previous) = tree
        .prev_leaf(node)
        .filter(|leaf| tree.is_white_space_with_newline(*leaf))
    else {
        return Ok(());
    };
    let message = format!("Line must not begin with '{}'", tree.leaf_text(node));
    if !emitter.emit(tree.start(node), message) {
        return Ok(());
    }
    let redundant_space = tree
        .next_leaf(node)
        .filter(|next| tree.is_white_space(*next))
        .map(|next| {
            if tree.is_white_space_with_newline(next) {
                previous
            } else {
                next
            }
        });
    let operation = tree
        .parent(node)
        .filter(|parent| tree.kind(*parent) == OPERATION_REFERENCE);
    if let Some(operation) = operation {
        let anchor = tree
            .prev_code_sibling(operation)
            .and_then(|sibling| tree.next(sibling));
        tree.remove(operation);
        if let Some(anchor) = anchor {
            tree.insert_before(anchor, operation);
        }
        tree.upsert_white_space_before(operation, " ");
    } else {
        let anchor = tree.prev_code_leaf(previous).or_crash()?;
        tree.remove(node);
        tree.insert_after(anchor, node);
        tree.upsert_white_space_after(anchor, " ");
    }
    if let Some(space) = redundant_space {
        tree.remove(space);
    }
    Ok(())
}

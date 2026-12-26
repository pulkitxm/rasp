use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{
    AT, BLOCK, CLASS_BODY, COLONCOLON, COMMA, DOT, EXCLEXCL, Kind, KindSet, LAMBDA_EXPRESSION,
    LBRACE, LBRACKET, LPAR, RANGE, RANGE_UNTIL, RBRACE, RBRACKET, RPAR, SAFE_ACCESS, SEMICOLON,
};
use crate::tree::{Node, Tree};

const ADJACENT_TO_RBRACE: &[Kind] = &[
    DOT,
    COMMA,
    RBRACKET,
    RPAR,
    SEMICOLON,
    SAFE_ACCESS,
    EXCLEXCL,
    LBRACKET,
    LPAR,
    COLONCOLON,
    RANGE,
    RANGE_UNTIL,
];

#[derive(Default)]
pub struct SpacingAroundCurlyRule {
    disabled: bool,
}

struct Spacing {
    before: bool,
    after: bool,
}

fn is_start_of_lambda(tree: &Tree, brace: Node) -> bool {
    let parent = tree.parent(brace);
    tree.is_kind(parent, LAMBDA_EXPRESSION)
        || tree.is_kind(
            parent.and_then(|parent| tree.parent(parent)),
            LAMBDA_EXPRESSION,
        )
}

fn move_comments_after_brace(tree: &mut Tree, brace: Node, space: Node) {
    let Some(parent) = tree.parent(brace) else {
        return;
    };
    let leaves: Vec<Node> = tree
        .leaves_before(space)
        .take_while(|leaf| !tree.is_code(*leaf))
        .collect();
    for leaf in leaves {
        let next = tree.next(brace);
        tree.add_child(parent, leaf, next);
    }
    tree.upsert_white_space_before(parent, " ");
    let Some(brace) = tree.find_child(parent, LBRACE) else {
        return;
    };
    if tree
        .next_leaf(brace)
        .is_some_and(|leaf| !tree.is_white_space(leaf))
    {
        tree.upsert_white_space_after(brace, " ");
    }
}

fn check_lbrace(tree: &mut Tree, brace: Node, emitter: &mut Emitter) -> Spacing {
    let prev = tree.prev_leaf(brace);
    let next = tree.next_leaf(brace);
    let spacing = Spacing {
        before: tree.is_white_space(prev)
            || tree.is_kind(prev, AT)
            || (tree.is_any_kind(prev, &[LPAR, LBRACKET]) && is_start_of_lambda(tree, brace)),
        after: tree.is_white_space(next) || tree.is_kind(next, RBRACE),
    };
    if let Some(space) = prev
        && tree.is_white_space_without_newline(space)
        && tree.is_any_kind(tree.prev_leaf(space), &[LPAR, AT])
        && emitter.emit(tree.start(brace), "Unexpected space before '{'")
    {
        tree.remove(space);
    }
    if let Some(space) = tree.prev_leaf(brace)
        && tree.is_white_space_with_newline(space)
        && tree.is_any_kind(tree.parent(brace), &[CLASS_BODY, BLOCK])
        && emitter.emit(tree.start(brace), "Unexpected newline before '{'")
    {
        let after_comment = tree
            .prev_leaf(space)
            .is_some_and(|leaf| tree.is_part_of_comment(leaf));
        if after_comment {
            move_comments_after_brace(tree, brace, space);
        } else {
            tree.replace_text_with(space, " ");
        }
    }
    spacing
}

fn check_rbrace(tree: &mut Tree, brace: Node, emitter: &mut Emitter) -> Spacing {
    let prev = tree.prev_leaf(brace);
    let next = tree.next_leaf(brace);
    let spacing = Spacing {
        before: tree.is_white_space(prev) || tree.is_kind(prev, LBRACE),
        after: next.is_none()
            || tree.is_white_space(next)
            || tree.is_any_kind(next, ADJACENT_TO_RBRACE),
    };
    if let Some(space) = next
        && tree.is_white_space_without_newline(space)
        && tree.is_any_kind(tree.next_leaf(space), ADJACENT_TO_RBRACE)
        && emitter.emit(tree.start(brace), "Unexpected space after '}'")
    {
        tree.remove(space);
    }
    spacing
}

impl Rule for SpacingAroundCurlyRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[LBRACE, RBRACE])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.disabled = config.indent_config().disabled;
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        let kind = tree.kind(node);
        if self.disabled || (kind != LBRACE && kind != RBRACE) || tree.is_part_of_string(node) {
            return Ok(());
        }
        let (brace, spacing) = if kind == LBRACE {
            ('{', check_lbrace(tree, node, emitter))
        } else {
            ('}', check_rbrace(tree, node, emitter))
        };
        let (offset, position) = match (spacing.before, spacing.after) {
            (true, true) => return Ok(()),
            (false, false) => (0, "around"),
            (false, true) => (0, "before"),
            (true, false) => (1, "after"),
        };
        let message = format!("Missing spacing {position} '{brace}'");
        if emitter.emit(tree.start(node) + offset, message) {
            if !spacing.before {
                tree.upsert_white_space_before(node, " ");
            }
            if !spacing.after {
                tree.upsert_white_space_after(node, " ");
            }
        }
        Ok(())
    }
}

use super::comment_wrapping::starts_trailing_comment;
use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{
    ANNOTATED_EXPRESSION, BLOCK, BODY, CLASS, CLASS_BODY, ENUM_KEYWORD, EOL_COMMENT, FILE, FOR,
    FUN, FUNCTION_LITERAL, IF, IMPORT_DIRECTIVE, KindSet, LAMBDA_EXPRESSION, LBRACE,
    OBJECT_KEYWORD, PROPERTY, RBRACE, SEMICOLON, THEN, WHILE,
};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct SemicolonRule {
    careful: bool,
}

fn is_last_or_before_rbrace(tree: &Tree, semicolon: Node) -> bool {
    tree.next_leaf(semicolon).is_none() || tree.is_kind(tree.next_code_leaf(semicolon), RBRACE)
}

fn is_followed_on_same_line(tree: &Tree, semicolon: Node) -> bool {
    !tree.is_white_space_with_newline(tree.next_leaf(semicolon))
}

fn lacks_body(tree: &Tree, node: Node) -> bool {
    let body = match tree.kind(node) {
        WHILE | FOR => BODY,
        IF => THEN,
        _ => return false,
    };
    tree.find_child(node, body)
        .and_then(|body| tree.first(body))
        .is_none()
}

fn separates_missing_enum_entries(tree: &Tree, semicolon: Node) -> bool {
    if is_last_or_before_rbrace(tree, semicolon) {
        return false;
    }
    tree.find_parent(semicolon, CLASS_BODY)
        .filter(|body| {
            tree.first(*body)
                .and_then(|first| tree.next_code_sibling(first))
                == Some(semicolon)
        })
        .and_then(|body| tree.find_parent(body, CLASS))
        .is_some_and(|class| tree.has_modifier(class, ENUM_KEYWORD))
}

fn is_before_lambda(tree: &Tree, semicolon: Node) -> bool {
    if let Some(annotated) = tree
        .next_code_sibling(semicolon)
        .filter(|next| tree.kind(*next) == ANNOTATED_EXPRESSION)
    {
        return tree
            .find_child(annotated, LAMBDA_EXPRESSION)
            .and_then(|lambda| tree.find_child(lambda, FUNCTION_LITERAL))
            .is_some_and(|literal| tree.has_child(literal, LBRACE));
    }
    tree.next_code_leaf(semicolon).is_some_and(|next| {
        tree.kind(next) == LBRACE && tree.is_kind(tree.parent(next), FUNCTION_LITERAL)
    })
}

fn is_redundant(tree: &Tree, semicolon: Node) -> bool {
    if let Some(previous) = tree.prev_code_leaf(semicolon)
        && (tree.kind(previous) == OBJECT_KEYWORD
            || tree
                .parent(previous)
                .is_some_and(|parent| lacks_body(tree, parent)))
    {
        return false;
    }
    if separates_missing_enum_entries(tree, semicolon) || is_before_lambda(tree, semicolon) {
        return false;
    }
    if is_last_or_before_rbrace(tree, semicolon) {
        return true;
    }
    let Some(parent) = tree.parent(semicolon) else {
        return false;
    };
    match tree.kind(parent) {
        IMPORT_DIRECTIVE | PROPERTY | FUN => tree.next_code_sibling(semicolon).is_none(),
        CLASS_BODY | FILE => true,
        BLOCK => {
            !tree.is_kind(tree.next_code_leaf(semicolon), LBRACE)
                || tree.is_white_space_with_newline(tree.next_leaf(semicolon))
        }
        _ => false,
    }
}

fn is_unnecessary(tree: &Tree, semicolon: Node) -> bool {
    let next = tree.next_leaf(semicolon);
    is_last_or_before_rbrace(tree, semicolon)
        || (tree.is_white_space_without_newline(next)
            && tree.is_kind(next.and_then(|next| tree.next_leaf(next)), EOL_COMMENT))
        || tree.prev_code_leaf(semicolon).is_none()
        || tree.is_kind(tree.prev_code_sibling(semicolon), LBRACE)
        || tree.is_white_space_with_newline(tree.prev(semicolon))
        || tree.is_white_space_with_newline(tree.next(semicolon))
}

fn remove_with_white_space(tree: &mut Tree, semicolon: Node) {
    let previous = tree
        .prev_leaf(semicolon)
        .filter(|leaf| tree.is_white_space(*leaf));
    let next = tree
        .next_leaf(semicolon)
        .filter(|leaf| tree.is_white_space(*leaf));
    let next_has_newline = tree.is_white_space_with_newline(next);
    if let Some(previous) = previous {
        if !tree.is_white_space_with_newline(previous) {
            tree.remove(previous);
        } else if let Some(next) = next {
            tree.remove(if next_has_newline { previous } else { next });
        }
    }
    if let Some(next) = next.filter(|_| next_has_newline) {
        let text = tree.leaf_text(next);
        if text.starts_with(' ') {
            let indent = text.rsplit_once('\n');
            let indent = indent.map_or_else(|| text.to_owned(), |(_, last)| format!("\n{last}"));
            tree.replace_text_with(next, &indent);
        }
    }
    tree.remove(semicolon);
}

fn replace_with_newline(tree: &mut Tree, semicolon: Node) -> Flow {
    if let Some(space) = tree
        .prev_leaf(semicolon)
        .filter(|leaf| tree.is_white_space_without_newline(*leaf))
    {
        tree.remove(space);
    }
    let previous = tree.prev_code_leaf(semicolon).or_crash()?;
    let indent = tree.indent(previous);
    tree.upsert_white_space_after(semicolon, &indent);
    tree.remove(semicolon);
    Ok(())
}

impl Rule for SemicolonRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[SEMICOLON])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.careful = config.careful;
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != SEMICOLON {
            return Ok(());
        }
        if is_redundant(tree, node) {
            if is_unnecessary(tree, node) {
                if emitter.emit(tree.start(node), "Unnecessary semicolon") {
                    remove_with_white_space(tree, node);
                }
            } else if is_followed_on_same_line(tree, node)
                && emitter.emit(tree.start(node), "Replace ';' with newline")
            {
                if self.careful && starts_trailing_comment(tree, tree.next_leaf(node)) {
                    tree.remove(node);
                } else {
                    replace_with_newline(tree, node)?;
                }
            }
        } else if is_followed_on_same_line(tree, node)
            && !tree.is_white_space_with_newline(tree.prev_leaf(node))
        {
            let fix = emitter.emit_unless(
                self.careful && starts_trailing_comment(tree, tree.next_leaf(node)),
                tree.start(node) + 1,
                "Missing newline after ';'",
            );
            if !fix {
                return Ok(());
            }
            let indent = tree.indent(node);
            tree.upsert_white_space_after(node, &indent);
        }
        Ok(())
    }
}

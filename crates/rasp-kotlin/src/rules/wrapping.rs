use crate::config::{Config, IndentConfig, IndentStyle, MAX_LINE_LENGTH_OFF};
use crate::engine::{Emitter, Rule};
use crate::ext::{Crash, Flow, OrCrash};
use crate::kind::{
    ANNOTATION, ARROW, BLOCK, CALL_EXPRESSION, CLOSING_QUOTE, COMMA, COMMENTS, CONDITION,
    DELEGATED_SUPER_TYPE_ENTRY, DESTRUCTURING_DECLARATION, DOT, EOL_COMMENT, FOR, FUN,
    FUNCTION_LITERAL, GT, Kind, KindSet, LAMBDA_EXPRESSION, LBRACE, LBRACKET,
    LITERAL_STRING_TEMPLATE_ENTRY, LONG_STRING_TEMPLATE_ENTRY, LPAR, LT, OBJECT_LITERAL, RBRACE,
    RBRACKET, RPAR, STRING_TEMPLATE, SUPER_TYPE_CALL_ENTRY, SUPER_TYPE_ENTRY, SUPER_TYPE_LIST,
    TYPE_ARGUMENT_LIST, TYPE_CONSTRAINT, TYPE_CONSTRAINT_LIST, TYPE_PARAMETER, TYPE_PARAMETER_LIST,
    TYPE_PROJECTION, VALUE_ARGUMENT, VALUE_ARGUMENT_LIST, VALUE_PARAMETER, VALUE_PARAMETER_LIST,
    WHEN_ENTRY, WHERE_KEYWORD,
};
use crate::tree::{Node, Tree};

use super::kdoc_delimiter::is_space;

pub struct WrappingRule {
    indent: IndentConfig,
    max_line_length: usize,
}

impl Default for WrappingRule {
    fn default() -> Self {
        Self {
            indent: IndentConfig::new(IndentStyle::Space, 4),
            max_line_length: MAX_LINE_LENGTH_OFF,
        }
    }
}

pub(super) fn parent_indent(tree: &Tree, node: Node) -> Flow<String> {
    let parent = tree.parent(node).or_crash()?;
    Ok(tree.indent(parent))
}

pub(super) fn sibling_indent(tree: &Tree, node: Node, config: &IndentConfig) -> Flow<String> {
    Ok(parent_indent(tree, node)? + &config.indent)
}

fn closing_kind(opening: Kind) -> Option<Kind> {
    match opening {
        LPAR => Some(RPAR),
        LBRACE => Some(RBRACE),
        LBRACKET => Some(RBRACKET),
        LT => Some(GT),
        _ => None,
    }
}

fn next_of_kind(tree: &Tree, node: Node, kind: Kind) -> Option<Node> {
    tree.siblings(node)
        .find(|sibling| tree.kind(*sibling) == kind)
}

fn follows_newline(tree: &Tree, node: Node) -> bool {
    tree.is_white_space_with_newline(tree.prev_leaf(node))
}

fn previous_outside_comment(tree: &Tree, node: Node) -> Option<Node> {
    tree.siblings_before(node)
        .find(|sibling| !tree.is_part_of_comment(*sibling))
}

fn has_line_break(tree: &Tree, node: Node) -> bool {
    tree.text_contains(node, '\n')
}

fn has_line_break_outside_lambda(tree: &Tree, node: Node) -> bool {
    let ignored = [LAMBDA_EXPRESSION, FUN];
    if tree.is_white_space_with_newline(node) {
        return true;
    }
    !ignored.contains(&tree.kind(node))
        && tree
            .children(node)
            .any(|child| !ignored.contains(&tree.kind(child)) && tree.text_contains(child, '\n'))
}

fn block_start(tree: &Tree, block: Node) -> Option<Node> {
    let start = if let Some(literal) = parent_literal(tree, block) {
        tree.find_child(literal, LBRACE)
    } else {
        let first = tree.first_child_leaf_or_self(block);
        if tree.kind(first) == LBRACE {
            Some(first)
        } else {
            tree.prev_code_sibling(first)
        }
    };
    start.filter(|start| tree.kind(*start) == LBRACE)
}

fn block_end(tree: &Tree, block: Node) -> Option<Node> {
    let end = if let Some(literal) = parent_literal(tree, block) {
        tree.find_child(literal, RBRACE)
    } else {
        let last = tree.last_child_leaf_or_self(block);
        if tree.kind(last) == RBRACE {
            Some(last)
        } else {
            tree.next_code_sibling(last)
        }
    };
    end.filter(|end| tree.kind(*end) == RBRACE)
}

fn parent_literal(tree: &Tree, block: Node) -> Option<Node> {
    tree.parent(block)
        .filter(|parent| tree.kind(*parent) == FUNCTION_LITERAL)
}

fn starts_special_block(tree: &Tree, lbrace: Node) -> bool {
    if tree.is_white_space_with_newline(tree.next_leaf(lbrace)) {
        return true;
    }
    let next = tree
        .leaves(lbrace)
        .find(|leaf| !tree.is_white_space_without_newline(*leaf));
    tree.is_kind(next, EOL_COMMENT)
        || (parent_literal(tree, lbrace).is_some()
            && tree.is_kind(tree.next_code_sibling(lbrace), VALUE_PARAMETER_LIST))
        || tree.is_part_of(lbrace, LONG_STRING_TEMPLATE_ENTRY)
}

fn is_longer_line(tree: &Tree, block: Node, limit: usize) -> bool {
    let on_line = |leaf: &Node| !tree.is_white_space_with_newline(*leaf);
    let before = tree.leaves_before(block).take_while(on_line);
    let after = tree
        .leaves_including_self(tree.first_child_leaf_or_self(block))
        .take_while(on_line);
    let mut length = 0;
    before.chain(after).any(|leaf| {
        length += tree.len(leaf);
        length > limit
    })
}

fn has_disallowed_newline(tree: &Tree, opening: Node, closing: Node) -> bool {
    tree.siblings(opening)
        .take_while(|sibling| *sibling != closing)
        .any(|sibling| {
            if tree.kind(sibling) == VALUE_ARGUMENT {
                has_line_break_outside_lambda(tree, sibling)
            } else {
                has_line_break(tree, sibling)
            }
        })
}

fn has_single_block_argument(tree: &Tree, opening: Node) -> bool {
    let mut arguments = tree
        .siblings(opening)
        .filter(|sibling| tree.kind(*sibling) == VALUE_ARGUMENT);
    let Some(argument) = arguments.next() else {
        return false;
    };
    arguments.next().is_none()
        && tree.is_any_kind(tree.first(argument), &[OBJECT_LITERAL, LAMBDA_EXPRESSION])
}

fn is_multiline_for_condition(tree: &Tree, opening: Node) -> Flow<bool> {
    let Some(parent) = tree
        .parent(opening)
        .filter(|parent| tree.kind(*parent) == FOR)
    else {
        return Ok(false);
    };
    let opening = if tree.kind(opening) == LPAR {
        opening
    } else {
        tree.find_child(parent, LPAR).or_crash()?
    };
    let stop = tree
        .siblings(opening)
        .find(|sibling| tree.kind(*sibling) == RPAR || tree.is_white_space_with_newline(*sibling));
    Ok(tree.is_kind(stop, RPAR))
}

fn is_followed_by_newline(tree: &Tree, node: Node) -> bool {
    let before_code = tree.next_code_leaf(node).and_then(|code| {
        tree.prev_leaf_where(code, |leaf| {
            !tree.is_part_of_comment(leaf)
                && !tree.is_white_space_without_newline(leaf)
                && !tree.is_empty(leaf)
        })
    });
    tree.is_white_space_with_newline(before_code)
}

fn is_followed_by_comment_on_same_line(tree: &Tree, node: Node) -> bool {
    tree.next_leaf_where(node, |leaf| !tree.is_white_space_without_newline(leaf))
        .is_some_and(|leaf| tree.is_part_of_comment(leaf))
}

fn requires_super_type_separation(tree: &Tree, list: Node) -> bool {
    let entries: Vec<Kind> = tree
        .children(list)
        .map(|child| tree.kind(child))
        .filter(|kind| {
            matches!(
                *kind,
                SUPER_TYPE_ENTRY | SUPER_TYPE_CALL_ENTRY | DELEGATED_SUPER_TYPE_ENTRY
            )
        })
        .collect();
    let Some((last, others)) = entries.split_last() else {
        return false;
    };
    let only_last_is_call =
        *last == SUPER_TYPE_CALL_ENTRY && others.iter().all(|kind| *kind == SUPER_TYPE_ENTRY);
    !others.is_empty() && !only_last_is_call && tree.text_contains(list, '\n')
}

fn is_last_destructuring_parameter(tree: &Tree, node: Node) -> bool {
    tree.kind(node) == VALUE_PARAMETER
        && tree.is_kind(tree.first(node), DESTRUCTURING_DECLARATION)
        && next_of_kind(tree, node, VALUE_PARAMETER).is_none()
}

fn needs_newline_after_comma(tree: &Tree, comma: Node) -> bool {
    let next = tree.next(comma);
    let after_next = next.and_then(|next| tree.next(next));
    !tree.is_white_space_with_newline(next)
        && !after_next.is_some_and(|node| COMMENTS.contains(tree.kind(node)))
}

fn move_comma_before_comment(tree: &mut Tree, comma: Node, comment: Node) -> Flow {
    let before = tree
        .prev_leaf(comment)
        .filter(|leaf| tree.is_white_space(*leaf))
        .unwrap_or(comment);
    let parent = tree.parent(comment).or_crash()?;
    if tree.parent(before) != Some(parent) {
        return Err(Crash);
    }
    let new_comma = tree.new_leaf(COMMA, ",");
    tree.add_child(parent, new_comma, Some(before));
    if let Some(space) = tree.next(comma).filter(|next| tree.is_white_space(*next)) {
        tree.remove(space);
    }
    tree.remove(comma);
    Ok(())
}

fn wrap_constraint_comma(tree: &mut Tree, comma: Node, emitter: &mut Emitter) -> Flow {
    let Some(space) = tree
        .prev(comma)
        .filter(|prev| tree.is_white_space_with_newline(*prev))
    else {
        return Ok(());
    };
    if emitter.emit(tree.start(comma), "No whitespace was expected before ','") {
        let comment = tree
            .prev_leaf(space)
            .filter(|leaf| tree.kind(*leaf) == EOL_COMMENT);
        if let Some(comment) = comment {
            move_comma_before_comment(tree, comma, comment)?;
        } else {
            tree.remove(space);
        }
    }
    Ok(())
}

fn is_trimmed_multiline_string(tree: &Tree, template: Node) -> bool {
    let is_multiline = tree
        .children(template)
        .any(|child| tree.kind(child) == LITERAL_STRING_TEMPLATE_ENTRY && tree.text(child) == "\n");
    is_multiline
        && tree
            .siblings(template)
            .find(|sibling| tree.kind(*sibling) != DOT)
            .filter(|sibling| tree.kind(*sibling) == CALL_EXPRESSION)
            .is_some_and(|call| matches!(&*tree.text(call), "trimIndent()" | "trimMargin()"))
}

fn wrap_closing_quote(tree: &mut Tree, node: Node, emitter: &mut Emitter) {
    let is_trimmed = tree.parent(node).is_some_and(|parent| {
        tree.kind(parent) == STRING_TEMPLATE && is_trimmed_multiline_string(tree, parent)
    });
    if !is_trimmed {
        return;
    }
    let is_on_own_line = tree.prev(node).is_none_or(|previous| {
        let text = tree.text(previous);
        text.rsplit('\n')
            .next()
            .is_none_or(|line| line.chars().all(is_space))
    });
    if !is_on_own_line && emitter.emit(tree.start(node), "Missing newline before \"\"\"") {
        let newline = tree.new_leaf(LITERAL_STRING_TEMPLATE_ENTRY, "\n");
        tree.insert_before(node, newline);
    }
}

fn must_be_followed_by_newline(tree: &Tree, arrow: Node) -> bool {
    let Some(next) = tree.next_code_sibling(arrow) else {
        return false;
    };
    let is_opening = |node: Node| closing_kind(tree.kind(node)).is_some();
    let opening = tree
        .next_leaf_where(next, |leaf| tree.is_white_space_with_newline(leaf))
        .and_then(|space| tree.prev_code_leaf(space))
        .and_then(|leaf| {
            if is_opening(leaf) {
                Some(leaf)
            } else {
                tree.prev_leaf_where(leaf, |leaf| is_opening(leaf) || leaf == arrow)
            }
        });
    if let Some(opening) = opening
        && let Some(closing) = closing_kind(tree.kind(opening))
    {
        return next_of_kind(tree, opening, closing).is_some();
    }
    !tree.text_contains(next, '\n')
}

fn require_newline_before(tree: &mut Tree, node: Node, indent: &str, emitter: &mut Emitter) {
    let message = format!("Missing newline before '{}'", tree.leaf_text(node));
    if emitter.emit(tree.start(node).saturating_sub(1), message) {
        tree.upsert_white_space_before(node, indent);
    }
}

fn require_newline_after(
    tree: &mut Tree,
    node: Node,
    indent: impl FnOnce(&Tree) -> String,
    emitter: &mut Emitter,
) {
    let message = format!("Missing newline after '{}'", tree.leaf_text(node));
    if emitter.emit(tree.start(node) + 1, message) {
        let indent = indent(tree);
        tree.upsert_white_space_after(node, &indent);
    }
}

fn wrap_block_end(tree: &mut Tree, block: Node, emitter: &mut Emitter) -> Flow {
    let Some(lbrace) = block_start(tree, block) else {
        return Ok(());
    };
    let Some(rbrace) = block_end(tree, block).filter(|rbrace| !follows_newline(tree, *rbrace))
    else {
        return Ok(());
    };
    if tree.has_newline_in_closed_range(lbrace, rbrace) {
        let indent = parent_indent(tree, block)?;
        require_newline_before(tree, rbrace, &indent, emitter);
    }
    Ok(())
}

impl WrappingRule {
    fn wrap_after(&self, tree: &mut Tree, node: Node, emitter: &mut Emitter) {
        let child_indent = |tree: &Tree| tree.indent(node) + &self.indent.indent;
        require_newline_after(tree, node, child_indent, emitter);
    }

    fn wrap_before_type(
        &self,
        tree: &mut Tree,
        node: Node,
        sibling: Node,
        emitter: &mut Emitter,
    ) -> Flow {
        let message = format!("A newline was expected before '{}'", tree.text(node));
        if emitter.emit(tree.start(node), message) {
            let indent = sibling_indent(tree, sibling, &self.indent)?;
            tree.upsert_white_space_before(node, &indent);
        }
        Ok(())
    }

    fn exceeds_max_line_length(&self, tree: &Tree, block: Node) -> bool {
        self.max_line_length != MAX_LINE_LENGTH_OFF
            && is_longer_line(tree, block, self.max_line_length)
            && tree.has_no_max_line_length_suppression(block)
    }

    fn wrap_block(&self, tree: &mut Tree, block: Node, emitter: &mut Emitter) {
        let Some(lbrace) = block_start(tree, block) else {
            return;
        };
        if starts_special_block(tree, lbrace) {
            return;
        }
        let first = tree.first_child_leaf_or_self(block);
        if tree.kind(first) != EOL_COMMENT
            && let Some(rbrace) = block_end(tree, block)
            && tree.has_newline_in_closed_range(lbrace, rbrace)
        {
            self.wrap_after(tree, lbrace, emitter);
        }
        if self.exceeds_max_line_length(tree, block) {
            self.wrap_after(tree, lbrace, emitter);
        }
    }

    fn wrap_parentheses(&self, tree: &mut Tree, opening: Node, emitter: &mut Emitter) -> Flow {
        let closing = closing_kind(tree.kind(opening))
            .and_then(|kind| next_of_kind(tree, opening, kind))
            .or_crash()?;
        if !has_disallowed_newline(tree, opening, closing)
            || (tree.kind(opening) == LBRACE
                && next_of_kind(tree, opening, VALUE_PARAMETER_LIST).is_some())
            || has_single_block_argument(tree, opening)
            || is_multiline_for_condition(tree, opening)?
        {
            return Ok(());
        }
        if !is_followed_by_newline(tree, opening) && !tree.is_kind(tree.next(opening), CONDITION) {
            self.wrap_after(tree, opening, emitter);
        }
        if !follows_newline(tree, closing) {
            let indent = parent_indent(tree, opening)?;
            require_newline_before(tree, closing, &indent, emitter);
        }
        Ok(())
    }

    fn wrap_super_types(&self, tree: &mut Tree, list: Node, emitter: &mut Emitter) -> Flow {
        if !requires_super_type_separation(tree, list) {
            return Ok(());
        }
        if !follows_newline(tree, list) {
            let colon = tree.prev_code_leaf(list).or_crash()?;
            let follows_wrapped_parenthesis = tree
                .prev_code_leaf(colon)
                .is_some_and(|leaf| tree.kind(leaf) == RPAR && follows_newline(tree, leaf));
            if !follows_newline(tree, colon) && !follows_wrapped_parenthesis {
                self.wrap_after(tree, colon, emitter);
            }
        }
        let mut child = tree.first(list);
        while let Some(current) = child {
            if tree.kind(current) == COMMA
                && !tree.is_white_space_with_newline(tree.next(current))
                && !is_followed_by_comment_on_same_line(tree, current)
            {
                require_newline_after(tree, current, |tree| tree.indent(list), emitter);
            }
            child = tree.next(current);
        }
        Ok(())
    }

    fn wrap_value(&self, tree: &mut Tree, value: Node, emitter: &mut Emitter) {
        let previous = tree
            .siblings_before(value)
            .find(|sibling| !tree.is_white_space(*sibling))
            .filter(|previous| tree.kind(*previous) == COMMA);
        if let Some(comma) = previous
            && !tree.is_white_space_with_newline(tree.next(comma))
        {
            self.wrap_after(tree, comma, emitter);
        }
        let next = tree
            .siblings(value)
            .find(|sibling| !tree.is_white_space(*sibling))
            .filter(|next| tree.kind(*next) == COMMA);
        if let Some(comma) = next
            && !is_last_destructuring_parameter(tree, value)
            && needs_newline_after_comma(tree, comma)
        {
            self.wrap_after(tree, comma, emitter);
        }
    }

    fn wrap_values(&self, tree: &mut Tree, list: Node, emitter: &mut Emitter) {
        let mut child = tree.first(list);
        while let Some(current) = child {
            let is_multiline = match tree.kind(current) {
                VALUE_ARGUMENT => has_line_break_outside_lambda(tree, current),
                VALUE_PARAMETER | ANNOTATION => has_line_break(tree, current),
                _ => false,
            };
            if is_multiline {
                self.wrap_value(tree, current, emitter);
            }
            child = tree.next(current);
        }
    }

    fn wrap_type_arguments(&self, tree: &mut Tree, list: Node, emitter: &mut Emitter) -> Flow {
        if !tree.text_contains(list, '\n') {
            return Ok(());
        }
        let mut child = tree.first(list);
        while let Some(current) = child {
            if tree.is_any_kind(current, &[TYPE_PROJECTION, TYPE_PARAMETER]) {
                let previous = previous_outside_comment(tree, current);
                if tree.is_kind(previous, LT) || tree.is_white_space_without_newline(previous) {
                    self.wrap_before_type(tree, current, list, emitter)?;
                }
            }
            child = tree.next(current);
        }
        if let Some(closing) = tree.find_child(list, GT) {
            let previous = previous_outside_comment(tree, closing);
            if !tree.is_white_space_with_newline(previous) {
                self.wrap_before_type(tree, closing, list, emitter)?;
            }
        }
        Ok(())
    }

    fn wrap_type_constraints(&self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        let list = next_of_kind(tree, node, TYPE_CONSTRAINT_LIST);
        if !tree.has_newline_in_closed_range(node, list.unwrap_or(node)) {
            return Ok(());
        }
        let previous = previous_outside_comment(tree, node);
        if tree.is_white_space_without_newline(previous) {
            self.wrap_before_type(tree, node, node, emitter)?;
        }
        let Some(list) = list else {
            return Ok(());
        };
        let mut child = tree.first(list);
        while let Some(current) = child {
            match tree.kind(current) {
                COMMA => wrap_constraint_comma(tree, current, emitter)?,
                TYPE_CONSTRAINT => {
                    let previous = previous_outside_comment(tree, current);
                    if tree.is_white_space_without_newline(previous) {
                        self.wrap_before_type(tree, current, list, emitter)?;
                    }
                }
                _ => {}
            }
            child = tree.next(current);
        }
        Ok(())
    }

    fn wrap_arrow(&self, tree: &mut Tree, arrow: Node, emitter: &mut Emitter) -> Flow {
        let parent = tree.parent(arrow).or_crash()?;
        let kind = tree.kind(parent);
        if !matches!(kind, FUNCTION_LITERAL | WHEN_ENTRY) || !tree.text_contains(parent, '\n') {
            return Ok(());
        }
        if kind == WHEN_ENTRY
            && (must_be_followed_by_newline(tree, arrow) || follows_newline(tree, arrow))
        {
            return Ok(());
        }
        let next = tree.next_code_leaf(arrow);
        if !next.is_some_and(|next| follows_newline(tree, next)) {
            self.wrap_after(tree, arrow, emitter);
        }
        if let Some(rbrace) = next_of_kind(tree, arrow, RBRACE)
            && !follows_newline(tree, rbrace)
        {
            let indent = tree.indent(arrow);
            require_newline_before(tree, rbrace, &indent, emitter);
        }
        Ok(())
    }
}

impl Rule for WrappingRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[
            BLOCK,
            LPAR,
            LBRACE,
            LBRACKET,
            SUPER_TYPE_LIST,
            VALUE_PARAMETER_LIST,
            VALUE_ARGUMENT_LIST,
            TYPE_ARGUMENT_LIST,
            TYPE_PARAMETER_LIST,
            WHERE_KEYWORD,
            ARROW,
            CLOSING_QUOTE,
        ])
    }

    fn kinds_after(&self) -> KindSet {
        KindSet::new(&[BLOCK])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.indent = config.indent_config();
        self.max_line_length = config.max_line_length();
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        match tree.kind(node) {
            BLOCK => self.wrap_block(tree, node, emitter),
            LPAR | LBRACE | LBRACKET => self.wrap_parentheses(tree, node, emitter)?,
            SUPER_TYPE_LIST => self.wrap_super_types(tree, node, emitter)?,
            VALUE_PARAMETER_LIST | VALUE_ARGUMENT_LIST => self.wrap_values(tree, node, emitter),
            TYPE_ARGUMENT_LIST | TYPE_PARAMETER_LIST => {
                self.wrap_type_arguments(tree, node, emitter)?;
            }
            WHERE_KEYWORD => self.wrap_type_constraints(tree, node, emitter)?,
            ARROW => self.wrap_arrow(tree, node, emitter)?,
            CLOSING_QUOTE => wrap_closing_quote(tree, node, emitter),
            _ => {}
        }
        Ok(())
    }

    fn after_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) == BLOCK {
            wrap_block_end(tree, node, emitter)?;
        }
        Ok(())
    }
}

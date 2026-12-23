use super::argument_list_wrapping::{indent_level, wrap_element};
use super::function_signature::{child_indent, has_annotated_parameter};
use crate::config::{CodeStyle, Config, IndentConfig, MAX_LINE_LENGTH_OFF};
use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{
    CALL_EXPRESSION, FUNCTION_LITERAL, FUNCTION_TYPE, KindSet, LPAR, NULLABLE_TYPE, RPAR,
    VALUE_ARGUMENT_LIST, VALUE_PARAMETER, VALUE_PARAMETER_LIST,
};
use crate::lines::Until;
use crate::tree::{Node, Tree, utf16_len};

#[derive(Default)]
pub struct ParameterListWrappingRule {
    settings: Option<Settings>,
}

struct Settings {
    official: bool,
    indent: IndentConfig,
    max_line_length: usize,
}

fn is_function_type_with_parameters(tree: &Tree, nullable: Node) -> bool {
    tree.find_child(nullable, FUNCTION_TYPE)
        .and_then(|function| tree.find_child(function, VALUE_PARAMETER_LIST))
        .is_some_and(|list| tree.has_child(list, VALUE_PARAMETER))
}

fn starts_on_line_of_preceding_call(tree: &Tree, list: Node) -> bool {
    let start = tree.first_child_leaf_or_self(list);
    let Some(closing) = tree
        .parent(list)
        .filter(|parent| tree.kind(*parent) == FUNCTION_LITERAL)
        .and_then(|literal| tree.prev_code_leaf(literal))
    else {
        return false;
    };
    let is_call = tree.parent(closing).is_some_and(|arguments| {
        tree.kind(arguments) == VALUE_ARGUMENT_LIST
            && tree.is_kind(tree.parent(arguments), CALL_EXPRESSION)
    });
    is_call
        && !tree
            .leaves(closing)
            .take_while(|leaf| *leaf != start)
            .any(|leaf| tree.is_white_space_with_newline(leaf))
}

fn is_preceded_by_comment(tree: &Tree, list: Node) -> bool {
    tree.prev_leaf_where(list, |leaf| !tree.is_white_space(leaf))
        .and_then(|leaf| tree.prev_leaf(leaf))
        .is_some_and(|leaf| tree.is_part_of_comment(leaf))
}

fn unwrap_list(tree: &mut Tree, list: Node, opening: Node, emitter: &mut Emitter) {
    if tree.is_kind(tree.parent(list), FUNCTION_TYPE) {
        return;
    }
    if let Some(space) = tree
        .prev_leaf(list)
        .filter(|leaf| tree.is_white_space_with_newline(*leaf))
        && emitter.emit(tree.start(opening), "Unnecessary newline before '('")
    {
        tree.remove(space);
    }
}

impl Settings {
    fn visit_nullable_type(&self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if !is_function_type_with_parameters(tree, node)
            || tree.column(node) - 1 + tree.len(node) <= self.max_line_length
            || !tree.has_no_max_line_length_suppression(node)
        {
            return Ok(());
        }
        if let Some(opening) = tree
            .find_child(node, LPAR)
            .filter(|opening| !tree.is_white_space_with_newline(tree.next_leaf(*opening)))
            && emitter.emit(
                tree.start(opening) + 1,
                "Expected new line before function type as it does not fit on a single line",
            )
        {
            let indent = child_indent(tree, &self.indent, node);
            tree.upsert_white_space_after(opening, &indent);
        }
        if let Some(closing) = tree
            .find_child(node, RPAR)
            .filter(|closing| !tree.is_white_space_with_newline(tree.prev_leaf(*closing)))
            && emitter.emit(
                tree.start(closing),
                "Expected new line after function type as it does not fit on a single line",
            )
        {
            let parent = tree.parent(node).or_crash()?;
            let indent = tree.indent(parent);
            tree.upsert_white_space_before(closing, &indent);
        }
        Ok(())
    }

    fn needs_wrapping(&self, tree: &Tree, list: Node) -> Flow<bool> {
        let is_empty = tree
            .first(list)
            .and_then(|first| tree.next(first))
            .is_some_and(|second| tree.kind(second) == RPAR);
        if is_empty {
            return Ok(false);
        }
        if self.official {
            if has_annotated_parameter(tree, list) {
                return Ok(true);
            }
            if starts_on_line_of_preceding_call(tree, list) {
                return Ok(false);
            }
        } else if tree.is_kind(tree.parent(list), FUNCTION_LITERAL) {
            return Ok(false);
        }
        Ok(tree.text_contains(list, '\n') || self.exceeds_line(tree, list)?)
    }

    fn exceeds_line(&self, tree: &Tree, list: Node) -> Flow<bool> {
        if self.max_line_length == MAX_LINE_LENGTH_OFF
            || !tree.has_no_max_line_length_suppression(list)
        {
            return Ok(false);
        }
        let after_line = || {
            tree.next_leaf_where(list, |leaf| tree.is_white_space_with_newline(leaf))
                .and_then(|leaf| tree.next_leaf(leaf))
        };
        if let Some(opening) = tree.line_opening(list)
            && let Some(line) = tree.leaf_text(opening).strip_prefix('\n')
        {
            let ktlint_sees_no_line = tree.prev_leaf(opening).is_none() && after_line().is_none();
            return Ok(!ktlint_sees_no_line
                && !line.contains('\n')
                && tree.exceeds_line(list, Until::LineEnd, false, self.max_line_length)?);
        }
        let stop = after_line();
        let leaves = tree
            .drop_trailing_eol_comment(tree.leaves_on_line(list))
            .take_while(|leaf| tree.prev_leaf(*leaf) != stop);
        let text = tree.joined_text(leaves);
        let text = text.split_once('\n').map_or(&*text, |(_, after)| after);
        let line = text.split('\n').next().unwrap_or(text);
        Ok(utf16_len(line) > self.max_line_length)
    }

    fn visit_list(&self, tree: &mut Tree, list: Node, emitter: &mut Emitter) -> Flow {
        if is_preceded_by_comment(tree, list) {
            emitter.report(
                tree.start(list),
                "Parameter list should not be preceded by a comment",
            );
            return Ok(());
        }
        if !self.needs_wrapping(tree, list)? {
            return Ok(());
        }
        let children: Vec<Node> = tree.children(list).collect();
        for child in children {
            let (extra, message) = match tree.kind(child) {
                LPAR => {
                    unwrap_list(tree, list, child, emitter);
                    continue;
                }
                VALUE_PARAMETER => (1, "Parameter should start on a newline"),
                RPAR => (0, "Missing newline before ')'"),
                _ => continue,
            };
            let level = indent_level(tree, &self.indent, list)? + extra;
            let indent = format!("\n{}", self.indent.indent.repeat(level));
            let space = tree.prev_leaf(child);
            wrap_element(tree, child, space, &indent, message, emitter);
        }
        Ok(())
    }
}

impl Rule for ParameterListWrappingRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[NULLABLE_TYPE, VALUE_PARAMETER_LIST])
    }

    fn before_first_node(&mut self, config: &Config) {
        let indent = config.indent_config();
        self.settings = (!indent.disabled).then(|| Settings {
            official: config.code_style == CodeStyle::KtlintOfficial,
            indent,
            max_line_length: config.max_line_length(),
        });
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        let Some(settings) = &self.settings else {
            return Ok(());
        };
        match tree.kind(node) {
            NULLABLE_TYPE => settings.visit_nullable_type(tree, node, emitter),
            VALUE_PARAMETER_LIST => settings.visit_list(tree, node, emitter),
            _ => Ok(()),
        }
    }
}

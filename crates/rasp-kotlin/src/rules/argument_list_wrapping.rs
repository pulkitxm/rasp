use std::cell::Cell;

use super::function_signature::minimum_count;
use crate::config::{Config, IndentConfig};
use crate::engine::{Emitter, Rule};
use crate::ext::{Crash, Flow, OrCrash};
use crate::kind::{
    BINARY_EXPRESSION, COLLECTION_LITERAL_EXPRESSION, DO_KEYWORD, DOT_QUALIFIED_EXPRESSION, EQ,
    FOR_KEYWORD, FUNCTION_LITERAL, IF_KEYWORD, KindSet, LPAR, OBJECT_KEYWORD, OPERATION_REFERENCE,
    RPAR, TRY_KEYWORD, TYPE_ARGUMENT_LIST, VALUE_ARGUMENT, VALUE_ARGUMENT_LIST, WHEN_KEYWORD,
    WHILE_KEYWORD, WHITE_SPACE,
};
use crate::lines::Until;
use crate::tree::{Node, Tree};

const MAXIMUM_ARGUMENTS: &str =
    "ktlint_argument_list_wrapping_ignore_when_parameter_count_greater_or_equal_than";
const CONTROL_FLOW: KindSet = KindSet::new(&[
    IF_KEYWORD,
    WHEN_KEYWORD,
    TRY_KEYWORD,
    OBJECT_KEYWORD,
    FOR_KEYWORD,
    WHILE_KEYWORD,
    DO_KEYWORD,
]);

#[derive(Default)]
pub struct ArgumentListWrappingRule {
    settings: Option<Settings>,
}

#[derive(Clone, Copy)]
struct Followed {
    version: u64,
    list: Node,
    keyword: bool,
}

struct Settings {
    indent: IndentConfig,
    max_line_length: usize,
    maximum_arguments: usize,
    followed: Cell<Option<Followed>>,
}

pub(super) fn indent_level(tree: &Tree, indent: &IndentConfig, node: Node) -> Flow<usize> {
    let text = tree.indent_without_newline(node);
    if indent.disabled
        || !text
            .chars()
            .all(|character| matches!(character, ' ' | '\t'))
    {
        return Err(Crash);
    }
    Ok(indent.indent_level_from(&text))
}

pub(super) fn wrap_element(
    tree: &mut Tree,
    node: Node,
    space: Option<Node>,
    indent: &str,
    message: &'static str,
    emitter: &mut Emitter,
) {
    if tree.is_white_space_with_newline(space) || !emitter.emit(tree.start(node), message) {
        return;
    }
    if let Some(space) = space.filter(|space| tree.is_white_space(*space)) {
        tree.replace_text_with(space, indent);
    } else {
        let space = tree.new_white_space(indent);
        tree.insert_before(node, space);
    }
}

fn contains_newline_outside_lambda(tree: &Tree, node: Node) -> bool {
    tree.children(node).any(|child| match tree.kind(child) {
        WHITE_SPACE | COLLECTION_LITERAL_EXPRESSION => tree.has_line_break(child),
        VALUE_ARGUMENT => tree
            .children(child)
            .any(|part| contains_newline_outside_lambda(tree, part)),
        _ => false,
    })
}

fn has_wrapped_type_arguments(tree: &Tree, call: Node) -> bool {
    tree.find_child(call, TYPE_ARGUMENT_LIST)
        .is_some_and(|arguments| {
            tree.children(arguments)
                .any(|child| tree.is_white_space_with_newline(child))
        })
}

fn is_dot_qualified_assignment(tree: &Tree, call: Node) -> Flow<bool> {
    let Some(binary) = tree
        .parent(call)
        .filter(|parent| tree.kind(*parent) == BINARY_EXPRESSION)
    else {
        return Ok(false);
    };
    let left = tree.first(binary).or_crash()?;
    Ok(tree.kind(left) == DOT_QUALIFIED_EXPRESSION
        && tree
            .find_child(binary, OPERATION_REFERENCE)
            .is_some_and(|operation| tree.is_kind(tree.first(operation), EQ)))
}

fn space_before_argument(tree: &Tree, argument: Node) -> Option<Node> {
    let previous = tree.prev_leaf(argument);
    let mut leaf = previous;
    while let Some(current) = leaf.filter(|leaf| !tree.is_code(*leaf)) {
        if tree.is_white_space_with_newline(current) {
            return Some(current);
        }
        leaf = tree.prev_leaf(current);
    }
    previous
}

impl Settings {
    fn follows_control_flow_keyword(&self, tree: &Tree, list: Node) -> bool {
        let version = tree.version();
        let known = self
            .followed
            .get()
            .filter(|known| known.version == version)
            .map(|known| (tree.first_child_leaf_or_self(known.list), known));
        let start = tree.first_child_leaf_or_self(list);
        let mut leaf = Some(start);
        let keyword = loop {
            let Some(current) = leaf else {
                break false;
            };
            if let Some((_, known)) = known.filter(|(first, _)| *first == current) {
                break known.keyword;
            }
            if current != start {
                if tree.is_white_space_with_newline(current) {
                    break false;
                }
                if CONTROL_FLOW.contains(tree.kind(current)) {
                    break true;
                }
            }
            leaf = tree.prev_leaf_any(current);
        };
        self.followed.set(Some(Followed {
            version,
            list,
            keyword,
        }));
        keyword
    }

    fn needs_wrapping(&self, tree: &Tree, list: Node) -> Flow<bool> {
        let is_empty = tree
            .first(list)
            .and_then(|first| tree.next(first))
            .is_some_and(|second| tree.kind(second) == RPAR);
        if is_empty || tree.is_kind(tree.parent(list), FUNCTION_LITERAL) {
            return Ok(false);
        }
        let count = tree
            .children(list)
            .filter(|child| tree.kind(*child) == VALUE_ARGUMENT)
            .count();
        if count > self.maximum_arguments {
            return Ok(false);
        }
        Ok(contains_newline_outside_lambda(tree, list) || self.exceeds_line(tree, list)?)
    }

    fn exceeds_line(&self, tree: &Tree, list: Node) -> Flow<bool> {
        if tree.has_line_break(list) || !tree.has_no_max_line_length_suppression(list) {
            return Ok(false);
        }
        let closing = tree.find_child(list, RPAR);
        tree.exceeds_line(list, Until::Leaf(closing), true, self.max_line_length)
    }

    fn intended_indent(&self, tree: &Tree, list: Node, child: Node) -> Flow<String> {
        let call = tree.parent(list);
        let outdented = match call {
            Some(call) => {
                has_wrapped_type_arguments(tree, call) || is_dot_qualified_assignment(tree, call)?
            }
            None => false,
        };
        let level = indent_level(tree, &self.indent, list)?
            + usize::from(self.follows_control_flow_keyword(tree, list))
            + usize::from(tree.kind(child) == VALUE_ARGUMENT);
        let level = level.saturating_sub(usize::from(outdented));
        Ok(format!("\n{}", self.indent.indent.repeat(level)))
    }

    fn wrap(&self, tree: &mut Tree, list: Node, child: Node, emitter: &mut Emitter) -> Flow {
        let message = match tree.kind(child) {
            LPAR => {
                if let Some(space) = tree
                    .prev_leaf(child)
                    .filter(|leaf| tree.is_white_space_with_newline(*leaf))
                    && emitter.emit(tree.start(child), "Unnecessary newline before '('")
                {
                    tree.remove(space);
                }
                return Ok(());
            }
            VALUE_ARGUMENT => {
                "Argument should be on a separate line (unless all arguments can fit a single line)"
            }
            RPAR => "Missing newline before ')'",
            _ => return Ok(()),
        };
        let indent = self.intended_indent(tree, list, child)?;
        let space = space_before_argument(tree, child);
        wrap_element(tree, child, space, &indent, message, emitter);
        Ok(())
    }
}

impl Rule for ArgumentListWrappingRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[VALUE_ARGUMENT_LIST])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.settings =
            minimum_count(config, MAXIMUM_ARGUMENTS, usize::MAX, 8).map(|maximum_arguments| {
                Settings {
                    indent: config.indent_config(),
                    max_line_length: config.max_line_length(),
                    maximum_arguments,
                    followed: Cell::new(None),
                }
            });
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        let settings = self.settings.as_ref().or_crash()?;
        if settings.indent.disabled
            || tree.kind(node) != VALUE_ARGUMENT_LIST
            || !settings.needs_wrapping(tree, node)?
        {
            return Ok(());
        }
        let children: Vec<Node> = tree.children(node).collect();
        for child in children {
            settings.wrap(tree, node, child, emitter)?;
        }
        Ok(())
    }
}

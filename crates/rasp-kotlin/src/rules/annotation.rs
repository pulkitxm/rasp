use super::binary_expression_wrapping::{Layout, parent_indent};
use crate::config::{CodeStyle, Config};
use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{
    ANNOTATED_EXPRESSION, ANNOTATION, ANNOTATION_ENTRY, ANNOTATION_TARGET, CLASS, COLON,
    CONSTRUCTOR_CALLEE, CONSTRUCTOR_KEYWORD, FILE_ANNOTATION_LIST, GT, IDENTIFIER, KindSet,
    LAMBDA_EXPRESSION, MODIFIER_LIST, OPERATION_REFERENCE, REFERENCE_EXPRESSION, RPAR,
    TYPE_ARGUMENT_LIST, TYPE_PROJECTION, TYPE_REFERENCE, USER_TYPE, VALUE_ARGUMENT,
    VALUE_ARGUMENT_LIST, VALUE_PARAMETER,
};
use crate::tree::{Node, Tree};

const UNWRAPPED_ANNOTATIONS_PROPERTY: &str =
    "ktlint_annotation_handle_annotations_with_parameters_same_as_annotations_without_parameters";

#[derive(Default)]
pub struct AnnotationRule {
    layout: Layout,
    official: bool,
    unwrapped: Vec<String>,
}

impl Rule for AnnotationRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[
            FILE_ANNOTATION_LIST,
            ANNOTATED_EXPRESSION,
            MODIFIER_LIST,
            ANNOTATION,
            ANNOTATION_ENTRY,
            TYPE_ARGUMENT_LIST,
        ])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.layout = Layout::new(config);
        self.official = config.code_style == CodeStyle::KtlintOfficial;
        self.unwrapped = match config.comma_separated(UNWRAPPED_ANNOTATIONS_PROPERTY) {
            Some(names) => names,
            None if config.has(UNWRAPPED_ANNOTATIONS_PROPERTY) => vec!["unset".to_owned()],
            None => Vec::new(),
        };
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        match tree.kind(node) {
            FILE_ANNOTATION_LIST => {
                self.visit_annotation_list(tree, node, emitter)?;
                separate_file_annotations(tree, node, emitter);
            }
            ANNOTATED_EXPRESSION | MODIFIER_LIST => {
                self.visit_annotation_list(tree, node, emitter)?;
            }
            ANNOTATION => separate_annotation_array(tree, node, emitter)?,
            ANNOTATION_ENTRY => separate_annotation_entry(tree, node, emitter)?,
            TYPE_ARGUMENT_LIST => self.visit_type_argument_list(tree, node, emitter),
            _ => {}
        }
        Ok(())
    }
}

pub(super) fn annotation_name(tree: &Tree, entry: Node) -> Option<&str> {
    let callee = tree.find_child(entry, CONSTRUCTOR_CALLEE)?;
    let reference = tree.find_child(callee, TYPE_REFERENCE)?;
    let user_type = tree.find_child(reference, USER_TYPE)?;
    let name = tree.find_child(user_type, REFERENCE_EXPRESSION)?;
    tree.find_child(name, IDENTIFIER)
        .map(|identifier| tree.leaf_text(identifier))
}

fn entries(tree: &Tree, list: Node) -> impl Iterator<Item = Node> + '_ {
    tree.children(list)
        .filter(|child| tree.kind(*child) == ANNOTATION_ENTRY)
}

fn follows_entry_on_same_line(tree: &Tree, node: Node) -> bool {
    tree.siblings_before(node)
        .take_while(|sibling| !tree.is_white_space_with_newline(*sibling))
        .any(|sibling| tree.kind(sibling) == ANNOTATION_ENTRY)
}

fn precedes_entry_on_same_line(tree: &Tree, node: Node) -> bool {
    tree.siblings(node)
        .take_while(|sibling| !tree.is_white_space_with_newline(*sibling))
        .any(|sibling| tree.kind(sibling) == ANNOTATION_ENTRY)
}

fn has_receiver_target(tree: &Tree, entry: Node) -> bool {
    tree.find_child(entry, ANNOTATION_TARGET)
        .is_some_and(|target| tree.text(target) == "receiver")
}

fn follows_closing_parenthesis_of_class_parameters(tree: &Tree, leaf: Node) -> bool {
    if !tree.is_kind(tree.parent(leaf), CLASS) {
        return false;
    }
    tree.prev_code_sibling(leaf)
        .filter(|colon| tree.kind(*colon) == COLON)
        .and_then(|colon| tree.prev_code_leaf(colon))
        .filter(|rpar| tree.kind(*rpar) == RPAR)
        .is_some_and(|rpar| tree.is_white_space_with_newline(tree.prev_leaf(rpar)))
}

fn leaf_before_next_code(tree: &Tree, node: Node) -> Option<Node> {
    tree.next_code_leaf(tree.last_child_leaf_or_self(node))
        .and_then(|leaf| tree.prev_leaf(leaf))
        .filter(|leaf| !tree.is_white_space_with_newline(*leaf))
}

impl AnnotationRule {
    fn is_wrapped(&self, tree: &Tree, entry: Node) -> bool {
        tree.has_child(entry, VALUE_ARGUMENT_LIST)
            && !self.unwrapped.iter().any(|name| name == "*")
            && !annotation_name(tree, entry)
                .is_some_and(|name| self.unwrapped.iter().any(|unwrapped| unwrapped == name))
    }

    fn precedes_constructor(&self, tree: &Tree, list: Node) -> bool {
        self.official
            && tree.has_child(list, ANNOTATION_ENTRY)
            && tree.is_kind(tree.next_code_sibling(list), CONSTRUCTOR_KEYWORD)
    }

    fn should_wrap(&self, tree: &Tree, list: Node) -> bool {
        let Some(first) = tree.find_child(list, ANNOTATION_ENTRY) else {
            return false;
        };
        if tree.kind(list) == ANNOTATED_EXPRESSION
            && tree.is_kind(tree.next_code_sibling(first), LAMBDA_EXPRESSION)
        {
            return false;
        }
        let in_value = tree.is_any_kind(tree.parent(list), &[VALUE_PARAMETER, VALUE_ARGUMENT]);
        if !in_value
            && (entries(tree, list)
                .any(|entry| self.is_wrapped(tree, entry) && !has_receiver_target(tree, entry))
                || entries(tree, list)
                    .last()
                    .is_some_and(|last| follows_entry_on_same_line(tree, last)))
        {
            return true;
        }
        self.precedes_constructor(tree, list)
    }

    fn visit_annotation_list(&self, tree: &mut Tree, list: Node, emitter: &mut Emitter) -> Flow {
        if !self.should_wrap(tree, list) {
            return Ok(());
        }
        let is_expression = tree.kind(list) == ANNOTATED_EXPRESSION;
        let indent = if is_expression {
            self.layout.sibling_indent(tree, list)?
        } else if self.precedes_constructor(tree, list) {
            self.layout
                .sibling_indent(tree, tree.parent(list).or_crash()?)?
        } else {
            parent_indent(tree, list)?
        };
        self.wrap_before_entries(tree, list, &indent, emitter);
        wrap_after_last_entry(tree, list, &indent, emitter);
        if is_expression {
            wrap_after_annotated_expression(tree, list, emitter);
        }
        Ok(())
    }

    fn wrap_before_entries(
        &self,
        tree: &mut Tree,
        list: Node,
        indent: &str,
        emitter: &mut Emitter,
    ) {
        let entries: Vec<Node> = entries(tree, list).collect();
        let wraps_all = entries.iter().any(|entry| self.is_wrapped(tree, *entry));
        let count = if wraps_all { entries.len() } else { 1 };
        for (index, entry) in entries.into_iter().take(count).enumerate() {
            let Some(leaf) = tree
                .prev_leaf(entry)
                .filter(|leaf| !tree.is_white_space_with_newline(*leaf))
            else {
                continue;
            };
            if index == 0
                && self.official
                && follows_closing_parenthesis_of_class_parameters(tree, leaf)
            {
                continue;
            }
            if emitter.emit(tree.start(leaf), "Expected newline before annotation") {
                let text = tree.leaf_text(leaf);
                let before = text.rsplit_once('\n').map_or("", |(before, _)| before);
                let text = format!("{before}{indent}");
                tree.upsert_white_space_before(leaf, &text);
            }
        }
    }

    fn visit_type_argument_list(&self, tree: &mut Tree, list: Node, emitter: &mut Emitter) {
        let projections: Vec<Node> = tree
            .children(list)
            .filter(|child| tree.kind(*child) == TYPE_PROJECTION)
            .collect();
        let wraps = projections.iter().any(|projection| {
            tree.find_child(*projection, TYPE_REFERENCE)
                .and_then(|reference| tree.find_child(reference, MODIFIER_LIST))
                .is_some_and(|modifiers| self.should_wrap(tree, modifiers))
        });
        if !wraps {
            return;
        }
        for projection in projections {
            let offset = tree.start(projection).saturating_sub(1);
            self.wrap_type_argument(tree, list, projection, offset, emitter);
        }
        if let Some(gt) = tree.find_child(list, GT) {
            let offset = tree.start(gt);
            self.wrap_type_argument(tree, list, gt, offset, emitter);
        }
    }

    fn wrap_type_argument(
        &self,
        tree: &mut Tree,
        list: Node,
        node: Node,
        offset: usize,
        emitter: &mut Emitter,
    ) {
        if !tree.is_white_space_with_newline(tree.prev_leaf(node))
            && emitter.emit(offset, "Expected newline")
        {
            let indent = self.layout.child_indent(tree, list);
            tree.upsert_white_space_before(node, &indent);
        }
    }
}

fn wrap_after_last_entry(tree: &mut Tree, list: Node, indent: &str, emitter: &mut Emitter) {
    let leaf = entries(tree, list)
        .last()
        .and_then(|entry| leaf_before_next_code(tree, entry));
    if let Some(leaf) = leaf
        && emitter.emit(tree.start(leaf), "Expected newline after last annotation")
    {
        tree.upsert_white_space_after(leaf, indent);
    }
}

fn wrap_after_annotated_expression(tree: &mut Tree, node: Node, emitter: &mut Emitter) {
    if tree.is_kind(tree.next_code_sibling(node), OPERATION_REFERENCE) {
        return;
    }
    if let Some(leaf) = leaf_before_next_code(tree, node)
        && emitter.emit(tree.start(leaf), "Expected newline")
    {
        let indent = tree.indent(node);
        tree.upsert_white_space_before(leaf, &indent);
    }
}

fn separate_annotation_entry(tree: &mut Tree, entry: Node, emitter: &mut Emitter) -> Flow {
    let Some(parent) = tree.parent(entry) else {
        return Ok(());
    };
    if !tree.has_line_break(parent) || !follows_entry_on_same_line(tree, entry) {
        return Ok(());
    }
    let first = tree.find_child(parent, ANNOTATION_ENTRY);
    let follows_newline = tree
        .siblings_before(entry)
        .take_while(|sibling| Some(*sibling) != first)
        .any(|sibling| tree.is_white_space_with_newline(sibling));
    let precedes_entry_on_other_line = tree
        .siblings(entry)
        .skip_while(|sibling| !tree.is_white_space_with_newline(*sibling))
        .any(|sibling| tree.kind(sibling) == ANNOTATION_ENTRY);
    if (follows_newline || precedes_entry_on_other_line)
        && emitter.emit(
            tree.start(entry),
            "All annotations should either be on a single line or all annotations should be on a separate line",
        )
    {
        let indent = parent_indent(tree, entry)?;
        tree.upsert_white_space_before(tree.first_child_leaf_or_self(entry), &indent);
    }
    Ok(())
}

fn separate_file_annotations(tree: &mut Tree, list: Node, emitter: &mut Emitter) {
    let Some(code) = tree.next_code_leaf(tree.last_child_leaf_or_self(list)) else {
        return;
    };
    let is_separated = tree
        .prev_leaf_where(code, |leaf| tree.is_white_space(leaf))
        .is_some_and(|space| tree.leaf_text(space) == "\n\n");
    if !is_separated
        && emitter.emit(
            tree.start(code),
            "File annotations should be separated from file contents with a blank line",
        )
    {
        tree.upsert_white_space_before(code, "\n\n");
    }
}

fn separate_annotation_array(tree: &mut Tree, array: Node, emitter: &mut Emitter) -> Flow {
    if !precedes_entry_on_same_line(tree, array) && !follows_entry_on_same_line(tree, array) {
        return Ok(());
    }
    if emitter.emit(
        tree.start(array),
        "@[...] style annotations should be on a separate line from other annotations.",
    ) {
        let parent = tree.parent(array).or_crash()?;
        let before = tree
            .parent(parent)
            .and_then(|declaration| tree.prev(declaration))
            .map(|node| tree.text(node))
            .unwrap_or_default();
        let indent = before.rsplit_once('\n').map_or(&*before, |(_, last)| last);
        let indent = format!("\n{indent}");
        let precedes_entry = tree
            .siblings(array)
            .any(|sibling| tree.kind(sibling) == ANNOTATION_ENTRY);
        if precedes_entry {
            tree.upsert_white_space_after(array, &indent);
        } else {
            tree.upsert_white_space_before(array, &indent);
        }
    }
    Ok(())
}

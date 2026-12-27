use super::class_naming::{
    is_backticked, is_camel_case, is_keyword, is_letter_or_digit, is_lower, is_name,
    without_backticks,
};
use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{
    ANNOTATION, ANNOTATION_ENTRY, CALL_EXPRESSION, COLON, CONSTRUCTOR_CALLEE,
    DOT_QUALIFIED_EXPRESSION, FUN, FUN_KEYWORD, IDENTIFIER, IMPORT_DIRECTIVE, KT_EXPRESSION,
    KindSet, MODIFIER_LIST, OVERRIDE_KEYWORD, REFERENCE_EXPRESSION, TYPE_REFERENCE, USER_TYPE,
    VALUE_PARAMETER_LIST,
};
use crate::tree::{Node, Tree};

const IGNORED_ANNOTATIONS: &str = "ktlint_function_naming_ignore_when_annotated_with";
const TEST_LIBRARIES: &[&str] = &[
    "io.kotest",
    "junit.framework",
    "kotlin.test",
    "org.junit",
    "org.testng",
];

#[derive(Default)]
pub struct FunctionNamingRule {
    is_test_class: bool,
    ignored_annotations: Vec<String>,
}

fn is_plain(name: &str) -> bool {
    !name.starts_with(|character: char| character.is_numeric())
        && name
            .chars()
            .all(|character| character == '_' || character.is_alphanumeric())
}

fn import_path(tree: &Tree, import: Node) -> Option<String> {
    let reference =
        tree.find_child_in(import, &[REFERENCE_EXPRESSION, DOT_QUALIFIED_EXPRESSION])?;
    let names: Vec<&str> = tree
        .descendants(reference)
        .filter(|node| tree.kind(*node) == IDENTIFIER)
        .map(|identifier| {
            let quoted = tree.leaf_text(identifier);
            let name = without_backticks(quoted);
            if is_plain(name) { name } else { quoted }
        })
        .collect();
    Some(names.join("."))
}

fn imports_test_library(tree: &Tree, import: Node) -> bool {
    import_path(tree, import).is_some_and(|path| {
        TEST_LIBRARIES
            .iter()
            .any(|library| path.starts_with(library))
    })
}

fn return_type(tree: &Tree, function: Node) -> Option<Node> {
    let colon = tree.find_child(function, COLON)?;
    tree.siblings(colon)
        .find(|sibling| tree.kind(*sibling) == TYPE_REFERENCE)
}

fn return_type_name(tree: &Tree, reference: Node) -> Option<String> {
    let name = tree
        .find_child(reference, USER_TYPE)
        .and_then(|user_type| tree.find_child(user_type, REFERENCE_EXPRESSION))?;
    Some(tree.text(name).into_owned())
}

fn called_name(tree: &Tree, function: Node) -> Option<String> {
    let name = tree
        .children(function)
        .find(|child| KT_EXPRESSION.contains(tree.kind(*child)))
        .filter(|body| tree.kind(*body) == CALL_EXPRESSION)
        .and_then(|call| tree.find_child(call, REFERENCE_EXPRESSION))
        .and_then(|reference| tree.find_child(reference, IDENTIFIER))?;
    Some(tree.leaf_text(name).to_owned())
}

fn is_factory_method(tree: &Tree, function: Node, name: &str) -> bool {
    let expected = match return_type(tree, function) {
        Some(reference) => return_type_name(tree, reference),
        None => called_name(tree, function),
    };
    expected.is_some_and(|expected| expected == without_backticks(name))
}

fn is_test_name(name: &str) -> bool {
    is_backticked(name)
        || is_name(name, is_lower, |character| {
            character == '_' || is_letter_or_digit(character)
        })
}

fn is_anonymous(tree: &Tree, function: Node) -> bool {
    tree.find_child(function, FUN_KEYWORD)
        .and_then(|keyword| tree.next_code_sibling(keyword))
        .is_some_and(|next| tree.kind(next) == VALUE_PARAMETER_LIST)
}

fn annotation_name(tree: &Tree, entry: Node) -> Option<&str> {
    [
        CONSTRUCTOR_CALLEE,
        TYPE_REFERENCE,
        USER_TYPE,
        REFERENCE_EXPRESSION,
        IDENTIFIER,
    ]
    .into_iter()
    .try_fold(entry, |node, kind| tree.find_child(node, kind))
    .map(|identifier| tree.leaf_text(identifier))
}

impl FunctionNamingRule {
    fn has_ignored_annotation(&self, tree: &Tree, list: Node) -> bool {
        tree.children(list).any(|child| match tree.kind(child) {
            ANNOTATION => self.has_ignored_annotation(tree, child),
            ANNOTATION_ENTRY => annotation_name(tree, child)
                .is_some_and(|name| self.ignored_annotations.iter().any(|other| other == name)),
            _ => false,
        })
    }

    fn is_allowed(&self, tree: &Tree, function: Node, name: &str) -> bool {
        is_camel_case(name)
            || (self.is_test_class && is_test_name(name))
            || is_keyword(name)
            || is_anonymous(tree, function)
            || is_factory_method(tree, function, name)
            || tree.has_modifier(function, OVERRIDE_KEYWORD)
            || tree
                .find_child(function, MODIFIER_LIST)
                .is_some_and(|modifiers| self.has_ignored_annotation(tree, modifiers))
    }
}

impl Rule for FunctionNamingRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[IMPORT_DIRECTIVE, FUN])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.ignored_annotations =
            config
                .comma_separated(IGNORED_ANNOTATIONS)
                .unwrap_or_else(|| {
                    if config.has(IGNORED_ANNOTATIONS) {
                        vec!["unset".to_owned()]
                    } else {
                        Vec::new()
                    }
                });
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        let kind = tree.kind(node);
        if kind == IMPORT_DIRECTIVE {
            self.is_test_class = self.is_test_class || imports_test_library(tree, node);
        }
        if kind == FUN
            && let Some(identifier) = tree.find_child(node, IDENTIFIER)
            && !self.is_allowed(tree, node, tree.leaf_text(identifier))
        {
            emitter.report(
                tree.start(identifier),
                "Function name should start with a lowercase letter (except factory methods) and use camel case",
            );
        }
        Ok(())
    }
}

use std::sync::LazyLock;

use regex::Regex;

use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{
    ANDAND, BINARY_EXPRESSION, BOOLEAN_CONSTANT, CALL_EXPRESSION, CALLABLE_REFERENCE_EXPRESSION,
    CHARACTER_CONSTANT, CLASS_LITERAL_EXPRESSION, CLOSING_QUOTE, DOT_QUALIFIED_EXPRESSION, ELVIS,
    EQEQ, EQEQEQ, EXCLEQ, EXCLEQEQEQ, FLOAT_CONSTANT, GT, GTEQ, INTEGER_CONSTANT, IS_EXPRESSION,
    KindSet, LAMBDA_EXPRESSION, LITERAL_STRING_TEMPLATE_ENTRY, LONG_STRING_TEMPLATE_ENTRY,
    LONG_TEMPLATE_ENTRY_START, LT, LTEQ, OBJECT_LITERAL, OROR, PARENTHESIZED, POSTFIX_EXPRESSION,
    PROPERTY, REFERENCE_EXPRESSION, SHORT_STRING_TEMPLATE_ENTRY, STRING_TEMPLATE, SUPER_EXPRESSION,
    THIS_EXPRESSION,
};
use crate::tree::{Node, Tree};

static SIMPLE_NAME: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^(?:_|[\p{L}\p{Nd}&&[\x{0}-\x{FFFF}]]*)$").ok());

#[derive(Default)]
pub struct StringTemplateRule {
    careful: bool,
}

impl Rule for StringTemplateRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[LONG_STRING_TEMPLATE_ENTRY])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.careful = config.careful;
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != LONG_STRING_TEMPLATE_ENTRY {
            return Ok(());
        }
        self.remove_redundant_to_string(tree, node, emitter)?;
        check_redundant_braces(tree, node, emitter)
    }
}

pub fn is_never_null(tree: &Tree, node: Node) -> bool {
    let mut parts = tree.children(node).filter(|child| tree.is_code(*child));
    match tree.kind(node) {
        BOOLEAN_CONSTANT
        | CALLABLE_REFERENCE_EXPRESSION
        | CHARACTER_CONSTANT
        | CLASS_LITERAL_EXPRESSION
        | FLOAT_CONSTANT
        | INTEGER_CONSTANT
        | IS_EXPRESSION
        | LAMBDA_EXPRESSION
        | OBJECT_LITERAL
        | STRING_TEMPLATE => true,
        PARENTHESIZED => parts.nth(1).is_some_and(|inner| is_never_null(tree, inner)),
        POSTFIX_EXPRESSION => tree.last(node).is_some_and(|last| tree.text(last) == "!!"),
        BINARY_EXPRESSION => {
            let (_, operator, right) = (parts.next(), parts.next(), parts.next());
            let operator = operator.and_then(|operator| tree.first(operator));
            match operator.map(|operator| tree.kind(operator)) {
                Some(
                    ANDAND | EQEQ | EQEQEQ | EXCLEQ | EXCLEQEQEQ | GT | GTEQ | LT | LTEQ | OROR,
                ) => true,
                Some(ELVIS) => right.is_some_and(|right| is_never_null(tree, right)),
                _ => false,
            }
        }
        _ => false,
    }
}

impl StringTemplateRule {
    fn remove_redundant_to_string(
        &self,
        tree: &mut Tree,
        node: Node,
        emitter: &mut Emitter,
    ) -> Flow {
        let Some(expression) = tree.find_child(node, DOT_QUALIFIED_EXPRESSION) else {
            return Ok(());
        };
        let mut parts = tree
            .children(expression)
            .filter(|child| tree.is_code(*child));
        let receiver = parts.next().or_crash()?;
        let dot = parts.next().or_crash()?;
        let selector = parts.next().or_crash()?;
        if parts.next().is_some() {
            return None.or_crash();
        }
        drop(parts);
        if tree.kind(receiver) == SUPER_EXPRESSION
            || tree.kind(selector) != CALL_EXPRESSION
            || tree.text(selector) != "toString()"
        {
            return Ok(());
        }
        emitter.hold(self.careful && !is_never_null(tree, receiver));
        let fix = emitter.emit(
            tree.start(dot),
            "Redundant '.toString()' call in string template",
        );
        emitter.hold(false);
        if !fix {
            return Ok(());
        }
        tree.insert_before(expression, receiver);
        tree.remove(expression);
        remove_braces(tree, node)
    }
}

fn check_redundant_braces(tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
    if !is_simple(tree, node) {
        return Ok(());
    }
    let expression = tree
        .children(node)
        .find(|child| tree.kind(*child) != LONG_TEMPLATE_ENTRY_START);
    if !tree.is_any_kind(expression, &[REFERENCE_EXPRESSION, THIS_EXPRESSION]) {
        return Ok(());
    }
    let Some(next) = tree.next(node) else {
        return Ok(());
    };
    let separated = match tree.kind(next) {
        CLOSING_QUOTE => true,
        LITERAL_STRING_TEMPLATE_ENTRY => {
            let first = tree.text(next).chars().next().or_crash()?;
            !is_simple_name(first.encode_utf8(&mut [0; 4]))
        }
        _ => false,
    };
    if !separated {
        return Ok(());
    }
    let previous = tree.prev(node).or_crash()?;
    if emitter.emit(tree.start(previous) + 2, "Redundant curly braces") {
        remove_braces(tree, node)?;
    }
    Ok(())
}

fn remove_braces(tree: &mut Tree, node: Node) -> Flow {
    if !is_simple(tree, node) {
        return Ok(());
    }
    let expression = tree
        .first(node)
        .and_then(|start| tree.next(start))
        .or_crash()?;
    let text = format!("val foo = \"${}\"", tree.text(expression));
    let short = tree
        .create_from_text(&text)
        .and_then(|block| tree.find_child(block, PROPERTY))
        .and_then(|property| tree.find_child(property, STRING_TEMPLATE))
        .and_then(|template| tree.find_child(template, SHORT_STRING_TEMPLATE_ENTRY))
        .or_crash()?;
    tree.parent(node).or_crash()?;
    tree.replace(node, short);
    Ok(())
}

fn is_simple(tree: &Tree, node: Node) -> bool {
    let text = tree.text(node);
    text.strip_prefix("${")
        .and_then(|rest| rest.strip_suffix('}'))
        .is_some_and(is_simple_name)
}

fn is_simple_name(text: &str) -> bool {
    SIMPLE_NAME.as_ref().is_some_and(|name| name.is_match(text))
}

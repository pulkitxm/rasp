use std::collections::HashMap;
use std::rc::Rc;

use super::string_template_indent::{
    RAW_QUOTES, has_mixed_margin, has_newline_entry, is_blank, is_followed_by, split_margin,
};
use crate::config::{CodeStyle, Config, Defaults, IndentConfig, IndentStyle};
use crate::engine::{Emitter, Rule};
use crate::ext::{Crash, Flow, OrCrash};
use crate::kind::{
    ANNOTATED_EXPRESSION, ANNOTATION, ANNOTATION_ENTRY, ARRAY_ACCESS_EXPRESSION, ARROW,
    BINARY_EXPRESSION, BINARY_WITH_TYPE, BLOCK, BLOCK_COMMENT, BODY, CALL_EXPRESSION, CATCH, CLASS,
    CLOSING_QUOTE, COLON, CONDITION, CONSTRUCTOR_DELEGATION_CALL, CONSTRUCTOR_KEYWORD,
    CONTEXT_PARAMETER_LIST, DELEGATED_SUPER_TYPE_ENTRY, DESTRUCTURING_DECLARATION,
    DOT_QUALIFIED_EXPRESSION, ELSE, ELVIS, EQ, FILE, FINALLY, FOR, FUN, FUNCTION_LITERAL,
    IDENTIFIER, IF, IS_EXPRESSION, KDOC, KDOC_END, KDOC_LEADING_ASTERISK, KDOC_START, LBRACE,
    LBRACKET, LITERAL_STRING_TEMPLATE_ENTRY, LONG_STRING_TEMPLATE_ENTRY, LPAR, MODIFIER_LIST,
    NULLABLE_TYPE, OBJECT_DECLARATION, OPEN_QUOTE, OPERATION_REFERENCE, PARENTHESIZED,
    POSTFIX_EXPRESSION, PREFIX_EXPRESSION, PRIMARY_CONSTRUCTOR, PROPERTY, PROPERTY_ACCESSOR,
    RBRACE, RBRACKET, REGULAR_STRING_PART, RETURN_KEYWORD, RPAR, SAFE_ACCESS_EXPRESSION,
    SECONDARY_CONSTRUCTOR, STRING_TEMPLATE, SUPER_TYPE_LIST, THEN, TRY, TYPE_ARGUMENT_LIST,
    TYPE_CONSTRAINT_LIST, TYPE_PARAMETER_LIST, TYPE_REFERENCE, TYPEALIAS, USER_TYPE,
    VALUE_ARGUMENT, VALUE_ARGUMENT_LIST, VALUE_PARAMETER, VALUE_PARAMETER_LIST, WHEN, WHEN_ENTRY,
    WHERE_KEYWORD, WHILE, WHITE_SPACE,
};
use crate::tree::{Node, Tree, utf16_len};

const KDOC_CONTINUATION: &str = " ";
const TYPE_CONSTRAINT_CONTINUATION: &str = "      ";

struct Context {
    from: Node,
    to: Node,
    base: Rc<str>,
    first: Rc<str>,
    child: Rc<str>,
    last: Rc<str>,
    activated: bool,
}

struct Span {
    from: Node,
    to: Node,
    base: Option<Rc<str>>,
    first: Option<Rc<str>>,
    child: Option<Rc<str>>,
    last: Option<Rc<str>>,
    activated: bool,
}

impl Span {
    const fn between(from: Node, to: Node) -> Self {
        Self {
            from,
            to,
            base: None,
            first: None,
            child: None,
            last: None,
            activated: false,
        }
    }

    fn of(tree: &Tree, node: Node) -> Self {
        Self::between(node, tree.last_child_leaf_or_self(node))
    }

    fn base(mut self, indent: impl Into<Rc<str>>) -> Self {
        self.base = Some(indent.into());
        self
    }

    fn first(mut self, indent: impl Into<Rc<str>>) -> Self {
        self.first = Some(indent.into());
        self
    }

    fn child(mut self, indent: impl Into<Rc<str>>) -> Self {
        self.child = Some(indent.into());
        self
    }

    fn flat(self) -> Self {
        self.child("")
    }

    fn flat_end(mut self) -> Self {
        self.last = Some(Rc::default());
        self
    }

    const fn activated(mut self) -> Self {
        self.activated = true;
        self
    }
}

#[derive(Default)]
pub struct IndentationRule {
    code_style: CodeStyle,
    config: Option<IndentConfig>,
    step: Rc<str>,
    indent_arrow_on_new_line: bool,
    indent_explicit_constructor: bool,
    contexts: Vec<Context>,
    conditions: HashMap<Node, bool>,
}

impl Rule for IndentationRule {
    fn before_first_node(&mut self, config: &Config) {
        self.code_style = config.code_style;
        self.indent_arrow_on_new_line = config.boolean(
            "ij_kotlin_indent_before_arrow_on_new_line",
            &Defaults::all(false),
        );
        self.indent_explicit_constructor = config.boolean(
            "ktlint_indent_explicit_constructor",
            &Defaults {
                invalid: true,
                official: true,
                intellij: false,
                android: false,
            },
        );
        let indent = config.indent_config();
        self.step = Rc::from(indent.indent.as_str());
        self.config = Some(indent).filter(|indent| !indent.disabled);
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if self.config.is_none() {
            emitter.stop();
            return Ok(());
        }
        match tree.kind(node) {
            FILE => {
                self.visit_root(tree, node, emitter);
                Ok(())
            }
            WHITE_SPACE => self.visit_white_space(tree, node, emitter),
            LITERAL_STRING_TEMPLATE_ENTRY => self.visit_literal_entry(tree, node, emitter),
            _ => self.open_contexts(tree, node),
        }
    }

    fn after_visit(&mut self, tree: &mut Tree, node: Node, _: &mut Emitter) -> Flow {
        let leaf = tree.is_leaf(node);
        while let Some(context) = self.contexts.last() {
            let ends = context.to == node || (!leaf && tree.is_inside(context.to, node));
            if !ends {
                break;
            }
            self.contexts.pop();
        }
        Ok(())
    }

    fn after_last_node(&mut self, _: &mut Tree, _: &mut Emitter) -> Flow {
        if self.contexts.is_empty() {
            Ok(())
        } else {
            Err(Crash)
        }
    }
}

impl IndentationRule {
    fn is_official(&self) -> bool {
        self.code_style == CodeStyle::KtlintOfficial
    }

    fn current_indent(&self) -> Flow<Rc<str>> {
        let context = self.contexts.last().or_crash()?;
        if context.activated && !context.child.is_empty() {
            Ok(Rc::from(format!("{}{}", context.base, context.child)))
        } else {
            Ok(Rc::clone(&context.base))
        }
    }

    fn open(&mut self, span: Span) -> Flow {
        let base = match span.base {
            Some(base) => base,
            None => self.current_indent()?,
        };
        let child = span.child.unwrap_or_else(|| Rc::clone(&self.step));
        self.contexts.push(Context {
            from: span.from,
            to: span.to,
            base,
            first: span.first.unwrap_or_else(|| Rc::clone(&child)),
            last: span.last.unwrap_or_else(|| Rc::clone(&child)),
            child,
            activated: span.activated,
        });
        Ok(())
    }

    fn open_and_step_back(&mut self, tree: &Tree, span: Span) -> Flow<Node> {
        let from = span.from;
        self.open(span)?;
        tree.prev_code_leaf(from).or_crash()
    }

    fn activate(&mut self) {
        if let Some(context) = self.contexts.last_mut() {
            context.activated = true;
        }
    }

    fn visit_root(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) {
        if let Some(leaf) = tree.next_leaf(node)
            && tree.is_white_space_without_newline(leaf)
            && emitter.emit(tree.start(node), "Unexpected indentation")
        {
            tree.remove(leaf);
        }
        self.contexts.push(Context {
            from: node,
            to: tree.last_child_leaf_or_self(node),
            base: Rc::default(),
            first: Rc::default(),
            child: Rc::default(),
            last: Rc::default(),
            activated: true,
        });
    }

    fn open_contexts(&mut self, tree: &Tree, node: Node) -> Flow {
        match tree.kind(node) {
            CONTEXT_PARAMETER_LIST
            | LONG_STRING_TEMPLATE_ENTRY
            | STRING_TEMPLATE
            | VALUE_ARGUMENT_LIST => self.open(Span::of(tree, node).flat_end()),
            SUPER_TYPE_LIST => self.visit_super_type_list(tree, node),
            VALUE_ARGUMENT => self.visit_value_argument(tree, node),
            SECONDARY_CONSTRUCTOR => self.visit_secondary_constructor(tree, node),
            PARENTHESIZED => self.visit_parenthesized(tree, node),
            TYPE_ARGUMENT_LIST | TYPE_PARAMETER_LIST => self.visit_type_list(tree, node),
            BINARY_WITH_TYPE | USER_TYPE | IS_EXPRESSION | PREFIX_EXPRESSION
            | POSTFIX_EXPRESSION => self.open(Span::of(tree, node)),
            DELEGATED_SUPER_TYPE_ENTRY | ANNOTATED_EXPRESSION | TYPE_REFERENCE => {
                self.open(Span::of(tree, node).flat())
            }
            IF => self.visit_if(tree, node),
            LBRACE => self.visit_left_brace(tree, node),
            VALUE_PARAMETER_LIST if !tree.is_kind(tree.parent(node), FUNCTION_LITERAL) => {
                self.open(Span::of(tree, node).flat_end())
            }
            LPAR => self.visit_left_parenthesis(tree, node),
            VALUE_PARAMETER => self.visit_value_parameter(tree, node),
            FUN => self.visit_function(tree, node),
            CLASS => self.visit_class(tree, node),
            OBJECT_DECLARATION => self.visit_object(tree, node),
            BINARY_EXPRESSION => self.visit_binary_expression(tree, node),
            DOT_QUALIFIED_EXPRESSION | SAFE_ACCESS_EXPRESSION => self.visit_chain(tree, node),
            IDENTIFIER => self.visit_identifier(tree, node),
            WHEN => self.visit_when(tree, node),
            WHEN_ENTRY => self.visit_when_entry(tree, node),
            WHERE_KEYWORD => self.visit_where(tree, node),
            KDOC => self.visit_kdoc(tree, node),
            PROPERTY_ACCESSOR | TYPEALIAS => self.visit_property_accessor(tree, node),
            FOR | WHILE => self.visit_loop(tree, node),
            LBRACKET => self.visit_left_bracket(tree, node),
            NULLABLE_TYPE => self.visit_nullable_type(tree, node),
            DESTRUCTURING_DECLARATION => self.visit_destructuring(tree, node),
            TRY => self.visit_try(tree, node),
            _ => Ok(()),
        }
    }

    fn visit_super_type_list(&mut self, tree: &Tree, node: Node) -> Flow {
        let after_comment = tree
            .siblings_before(node)
            .find(|sibling| !tree.is_white_space(*sibling))
            .is_some_and(|sibling| tree.is_part_of_comment(sibling));
        if after_comment || !self.is_official() {
            return Ok(());
        }
        let multiline_constructor = tree
            .parent(node)
            .filter(|parent| tree.kind(*parent) == CLASS)
            .and_then(|class| tree.find_child(class, PRIMARY_CONSTRUCTOR))
            .is_some_and(|constructor| tree.text_contains(constructor, '\n'));
        if multiline_constructor {
            self.open(Span::of(tree, node).activated())?;
        }
        Ok(())
    }

    fn visit_value_argument(&mut self, tree: &Tree, node: Node) -> Flow {
        if self.code_style == CodeStyle::IntellijIdea {
            return Ok(());
        }
        self.open(Span::of(tree, node).flat_end())
    }

    fn visit_secondary_constructor(&mut self, tree: &Tree, node: Node) -> Flow {
        let Some(delegation) = tree.find_child(node, CONSTRUCTOR_DELEGATION_CALL) else {
            return Ok(());
        };
        let from = skip_annotations_and_comments(tree, node);
        let to = self.open_and_step_back(tree, Span::of(tree, delegation))?;
        if Some(from) != tree.next_leaf(node) {
            self.open(Span::between(node, to).flat())?;
        }
        Ok(())
    }

    fn visit_parenthesized(&mut self, tree: &Tree, node: Node) -> Flow {
        if self.is_official() {
            return self.open(Span::of(tree, node).flat_end());
        }
        let grandparent = tree.parent(node).and_then(|parent| tree.parent(parent));
        if tree.is_kind(grandparent, IF) {
            return Ok(());
        }
        self.open(Span::of(tree, node))
    }

    fn visit_type_list(&mut self, tree: &Tree, node: Node) -> Flow {
        let span = Span::of(tree, node);
        self.open(if self.is_official() {
            span.flat_end()
        } else {
            span
        })
    }

    fn visit_if(&mut self, tree: &Tree, node: Node) -> Flow {
        let mut to = tree.last_child_leaf_or_self(node);
        if let Some(from) = tree.find_child(node, ELSE) {
            to = self.open_and_step_back(tree, Span::between(from, to))?;
        }
        if let Some(from) = tree
            .find_child(node, THEN)
            .and_then(|then| tree.next_leaf(tree.last_child_leaf_or_self(then)))
        {
            to = self.open_and_step_back(tree, Span::between(from, to).flat())?;
        }
        if let Some(from) = tree
            .find_child(node, RPAR)
            .and_then(|parenthesis| tree.next_code_leaf(parenthesis))
        {
            to = self.open_and_step_back(tree, Span::between(from, to))?;
        }
        self.open(Span::between(node, to).flat_end())
    }

    fn visit_left_brace(&mut self, tree: &Tree, node: Node) -> Flow {
        let end = tree
            .siblings(node)
            .find(|sibling| tree.kind(*sibling) == RBRACE)
            .or_crash()?;
        self.open(Span::between(node, end).first("").flat_end())?;
        let Some(arrow) = tree
            .parent(node)
            .filter(|parent| tree.kind(*parent) == FUNCTION_LITERAL)
            .and_then(|literal| tree.find_child(literal, ARROW))
        else {
            return Ok(());
        };
        self.open(Span::between(arrow, end).flat_end())?;
        let last = tree.prev_code_leaf(arrow).or_crash()?;
        let indent = self.lambda_parameter_indent(tree, node);
        self.open(Span::between(node, last).child(indent))
    }

    fn lambda_parameter_indent(&self, tree: &Tree, brace: Node) -> String {
        let on_new_line = tree
            .find_parent(brace, FUNCTION_LITERAL)
            .and_then(|literal| tree.find_child(literal, VALUE_PARAMETER_LIST))
            .is_some_and(|parameters| {
                tree.siblings_before(parameters)
                    .any(|sibling| tree.text_contains(sibling, '\n'))
            });
        if on_new_line {
            return self.step.repeat(if self.is_official() { 1 } else { 2 });
        }
        match tree.parent(brace) {
            Some(literal) if tree.is_part_of(brace, CALL_EXPRESSION) => {
                let width: usize = tree
                    .leaves_before(literal)
                    .take_while(|leaf| !tree.is_white_space_with_newline(*leaf))
                    .map(|leaf| tree.len(leaf))
                    .sum();
                " ".repeat(width + 2)
            }
            _ => self.step.repeat(2),
        }
    }

    fn visit_left_parenthesis(&mut self, tree: &Tree, node: Node) -> Flow {
        let Some(condition) = tree
            .next_code_sibling(node)
            .filter(|sibling| tree.kind(*sibling) == CONDITION)
        else {
            return Ok(());
        };
        let from = tree.next_leaf(node).or_crash()?;
        let base = format!("{}{}", self.current_indent()?, self.step);
        self.open(
            Span::between(from, tree.last_child_leaf_or_self(condition))
                .base(base)
                .flat(),
        )
    }

    fn visit_value_parameter(&mut self, tree: &Tree, node: Node) -> Flow {
        let mut to = tree.last_child_leaf_or_self(node);
        if let Some(from) = tree.find_child(node, EQ) {
            to = self.open_and_step_back(tree, Span::between(from, to))?;
        }
        if self.is_official()
            && let Some(from) = tree.find_child(node, COLON)
        {
            to = self.open_and_step_back(tree, Span::between(from, to))?;
        }
        let from = skip_annotations_and_comments(tree, node);
        let first_on_same_line = Some(from) != tree.first(node)
            && !tree
                .siblings_before(node)
                .any(|sibling| tree.is_white_space_with_newline(sibling))
            && tree
                .parent(node)
                .and_then(|parent| tree.find_child(parent, VALUE_PARAMETER))
                == Some(node);
        if !first_on_same_line {
            return self.open(Span::between(node, to).flat());
        }
        self.open(Span::between(from, to))?;
        tree.prev_leaf_where(from, |leaf| !tree.is_white_space(leaf))
            .or_crash()?;
        Ok(())
    }

    fn visit_function(&mut self, tree: &Tree, node: Node) -> Flow {
        let mut to = comment_after_body_expression(tree, node)
            .unwrap_or_else(|| tree.last_child_leaf_or_self(node));
        if let Some(from) = tree
            .find_child(node, EQ)
            .or_else(|| tree.find_child(node, BLOCK))
        {
            to = self.open_and_step_back(tree, Span::between(from, to))?;
        }
        if let Some(keyword) = tree.find_child(node, WHERE_KEYWORD) {
            to = self.open_type_constraints(tree, keyword)?;
        }
        if let Some(reference) = tree.find_child(node, TYPE_REFERENCE) {
            let from = preceding_comments_and_white_space(tree, reference);
            to = self.open_and_step_back(tree, Span::between(from, to))?;
        }
        self.open(Span::between(node, to).flat())
    }

    fn open_type_constraints(&mut self, tree: &Tree, keyword: Node) -> Flow<Node> {
        let constraints = tree
            .next_code_sibling(keyword)
            .filter(|sibling| tree.kind(*sibling) == TYPE_CONSTRAINT_LIST)
            .or_crash()?;
        let child = if tree.is_white_space_with_newline(tree.prev_leaf(keyword)) {
            Rc::clone(&self.step)
        } else {
            let parent = tree.parent(keyword).or_crash()?;
            let indent = tree.indent_without_newline(parent).len();
            Rc::from(" ".repeat((tree.column(keyword) - 1).saturating_sub(indent)))
        };
        let from = preceding_comments_and_white_space(tree, keyword);
        let to = tree.last_child_leaf_or_self(constraints);
        self.open_and_step_back(tree, Span::between(from, to).child(child))
    }

    fn visit_class(&mut self, tree: &Tree, node: Node) -> Flow {
        let mut to = tree.last_child_leaf_or_self(node);
        if let Some(keyword) = tree.find_child(node, WHERE_KEYWORD) {
            to = self.open_type_constraints(tree, keyword)?;
        }
        let explicit_constructor = tree
            .find_child(node, PRIMARY_CONSTRUCTOR)
            .filter(|constructor| tree.has_child(*constructor, CONSTRUCTOR_KEYWORD))
            .filter(|_| self.indent_explicit_constructor);
        if let Some(constructor) = explicit_constructor {
            let from = preceding_comments_and_white_space(tree, constructor);
            to = self.open_and_step_back(tree, Span::between(from, to))?;
        } else if let Some(super_types) = tree.find_child(node, SUPER_TYPE_LIST) {
            to = self.open_super_types(tree, super_types)?;
        }
        self.open(Span::between(node, to).flat())
    }

    fn open_super_types(&mut self, tree: &Tree, super_types: Node) -> Flow<Node> {
        let from = preceding_comments_and_white_space(tree, super_types);
        let to = tree.last_child_leaf_or_self(super_types);
        self.open_and_step_back(tree, Span::between(from, to))
    }

    fn visit_object(&mut self, tree: &Tree, node: Node) -> Flow {
        let mut to = tree.last_child_leaf_or_self(node);
        if let Some(super_types) = tree.find_child(node, SUPER_TYPE_LIST) {
            to = self.open_super_types(tree, super_types)?;
        }
        self.open(Span::between(node, to).flat())
    }

    fn is_wrapped_in_condition(&mut self, tree: &Tree, node: Node) -> bool {
        let is_wrapped = match tree.parent(node) {
            Some(parent) if tree.kind(parent) == BINARY_EXPRESSION => {
                self.conditions.get(&parent).copied().unwrap_or_default()
            }
            parent => tree.is_kind(parent, CONDITION),
        };
        _ = self.conditions.insert(node, is_wrapped);
        is_wrapped
    }

    fn visit_binary_expression(&mut self, tree: &Tree, node: Node) -> Flow {
        let operation = tree.find_child(node, OPERATION_REFERENCE);
        if self.is_wrapped_in_condition(tree, node) {
            let condition = self
                .contexts
                .iter()
                .rfind(|context| tree.kind(context.from) != BINARY_EXPRESSION)
                .or_crash()?;
            let (base, child) = (Rc::clone(&condition.base), Rc::clone(&condition.child));
            let to = tree.last_child_leaf_or_self(node);
            self.open(
                Span::between(operation.or_crash()?, to)
                    .base(base)
                    .child(child),
            )?;
            return self.open(Span::of(tree, tree.first(node).or_crash()?));
        }
        if tree.is_kind(tree.parent(node), BINARY_EXPRESSION) && !is_elvis(tree, operation) {
            return Ok(());
        }
        self.open(Span::of(tree, node))
    }

    fn visit_chain(&mut self, tree: &Tree, node: Node) -> Flow {
        let parent = tree.parent(node);
        if self.is_official()
            && tree.kind(node) == DOT_QUALIFIED_EXPRESSION
            && let Some(parent) = parent
            && tree.kind(parent) == ARRAY_ACCESS_EXPRESSION
            && let Some(call) = tree.parent(parent)
            && tree.kind(call) == CALL_EXPRESSION
        {
            return self.open(Span::between(parent, tree.last_child_leaf_or_self(call)));
        }
        if !is_elvis(tree, tree.prev_code_sibling(node))
            && tree.is_any_kind(parent, &[DOT_QUALIFIED_EXPRESSION, SAFE_ACCESS_EXPRESSION])
        {
            return Ok(());
        }
        self.open(Span::of(tree, node))
    }

    fn visit_identifier(&mut self, tree: &Tree, node: Node) -> Flow {
        let Some(property) = tree
            .parent(node)
            .filter(|parent| tree.kind(*parent) == PROPERTY)
        else {
            return Ok(());
        };
        self.open(Span::between(node, tree.last_child_leaf_or_self(property)))
    }

    fn visit_when(&mut self, tree: &Tree, node: Node) -> Flow {
        let mut to = tree.last_child_leaf_or_self(node);
        if let Some(from) = tree.find_child(node, LPAR) {
            let end = tree.find_child(node, RPAR).or_crash()?;
            to = self.open_and_step_back(tree, Span::between(from, end).flat_end())?;
        }
        self.open(Span::between(node, to))
    }

    fn visit_when_entry(&mut self, tree: &Tree, node: Node) -> Flow {
        let Some(arrow) = tree.find_child(node, ARROW) else {
            return Ok(());
        };
        let last = tree.last_child_leaf_or_self(node);
        let line_break = tree
            .siblings_before(arrow)
            .find(|sibling| !tree.is_part_of_comment(*sibling))
            .filter(|sibling| tree.is_white_space_with_newline(*sibling))
            .filter(|_| self.indent_arrow_on_new_line);
        if let Some(line_break) = line_break
            && !self.is_official()
            && tree.is_kind(tree.next_code_sibling(arrow), BLOCK)
        {
            let step = Rc::clone(&self.step);
            return self.open(Span::between(line_break, last).first(step).flat());
        }
        let after_arrow = tree.next_leaf(arrow).or_crash()?;
        self.open(Span::between(after_arrow, last))?;
        let to = match line_break {
            Some(line_break) => tree.prev_leaf(line_break).or_crash()?,
            None => arrow,
        };
        self.open(Span::between(node, to).flat())
    }

    fn visit_where(&mut self, tree: &Tree, node: Node) -> Flow {
        let Some(constraints) = tree
            .next_code_sibling(node)
            .filter(|sibling| tree.kind(*sibling) == TYPE_CONSTRAINT_LIST)
        else {
            return Ok(());
        };
        if let Some(leaf) = tree.prev_leaf(node)
            && !tree.is_white_space_with_newline(leaf)
        {
            self.activate();
        }
        self.open(
            Span::between(node, tree.last_child_leaf_or_self(constraints))
                .child(TYPE_CONSTRAINT_CONTINUATION),
        )
    }

    fn visit_kdoc(&mut self, tree: &Tree, node: Node) -> Flow {
        if tree.is_kind(tree.next_code_sibling(node), SUPER_TYPE_LIST) {
            return Ok(());
        }
        let Some(from) = tree
            .find_child(node, KDOC_START)
            .and_then(|start| tree.next_leaf(start))
        else {
            return Ok(());
        };
        self.open(Span::between(from, tree.last_child_leaf_or_self(node)).child(KDOC_CONTINUATION))
    }

    fn visit_property_accessor(&mut self, tree: &Tree, node: Node) -> Flow {
        let mut to = tree.last_child_leaf_or_self(node);
        if let Some(from) = tree.find_child(node, EQ) {
            to = self.open_and_step_back(tree, Span::between(from, to))?;
        }
        self.open(Span::between(node, to).flat())
    }

    fn visit_loop(&mut self, tree: &Tree, node: Node) -> Flow {
        if let Some(body) = tree.find_child(node, BODY)
            && !tree.is_kind(tree.next_code_leaf(body), LBRACE)
        {
            self.open(Span::between(body, tree.last_child_leaf_or_self(node)))?;
        }
        if let Some(condition) = tree.find_child(node, CONDITION) {
            self.open(Span::of(tree, condition))?;
        }
        Ok(())
    }

    fn visit_left_bracket(&mut self, tree: &Tree, node: Node) -> Flow {
        let Some(end) = tree
            .parent(node)
            .filter(|parent| self.is_official() || tree.kind(*parent) != ANNOTATION)
            .and_then(|parent| tree.find_child(parent, RBRACKET))
        else {
            return Ok(());
        };
        self.open(Span::between(node, end).first("").flat_end())
    }

    fn visit_nullable_type(&mut self, tree: &Tree, node: Node) -> Flow {
        let mut to = tree.last_child_leaf_or_self(node);
        if let Some(from) = tree.find_child(node, RPAR) {
            to = self.open_and_step_back(tree, Span::between(from, to).flat())?;
        }
        self.open(Span::between(node, to))
    }

    fn visit_destructuring(&mut self, tree: &Tree, node: Node) -> Flow {
        let mut to = tree.last_child_leaf_or_self(node);
        if let Some(from) = tree.find_child(node, EQ) {
            to = self.open_and_step_back(tree, Span::between(from, to))?;
        }
        if tree.has_child(node, RPAR) {
            self.open(Span::between(node, to).flat_end())?;
        }
        Ok(())
    }

    fn visit_try(&mut self, tree: &Tree, node: Node) -> Flow {
        let mut to = tree.last_child_leaf_or_self(node);
        for kind in [FINALLY, CATCH] {
            if let Some(from) = tree.find_child(node, kind) {
                to = self.open_and_step_back(tree, Span::between(from, to).flat())?;
            }
        }
        self.open(Span::between(node, to).flat_end())
    }

    fn visit_white_space(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if !tree.text_contains(node, '\n') {
            return Ok(());
        }
        self.activate();
        let next = tree.next_leaf(node);
        if keeps_position_zero(tree, node, next) {
            return Ok(());
        }
        let normalized = self.normalized_indent(tree, node, next, emitter)?;
        let expected = self.expected_indent(tree, node, next)?;
        let (lines, actual) = split_last_line(tree.leaf_text(node));
        if actual == normalized && normalized == expected {
            return Ok(());
        }
        let text = format!("{lines}\n{expected}");
        if normalized == expected
            || emitter.emit(
                tree.end(node).saturating_sub(utf16_len(actual)),
                format!(
                    "Unexpected indentation ({}) (should be {})",
                    normalized.len(),
                    expected.len()
                ),
            )
        {
            tree.replace_text_with(node, &text);
        }
        Ok(())
    }

    fn expected_indent(&self, tree: &Tree, node: Node, next: Option<Node>) -> Flow<String> {
        let context = self.contexts.last().or_crash()?;
        let first = tree.first_child_leaf_or_self(context.from);
        let step = if node == first || next == Some(first) {
            &context.first
        } else if node == context.to || next == Some(context.to) {
            &context.last
        } else {
            &context.child
        };
        Ok(format!("{}{step}", context.base))
    }

    fn normalized_indent(
        &self,
        tree: &Tree,
        node: Node,
        next: Option<Node>,
        emitter: &mut Emitter,
    ) -> Flow<String> {
        let config = self.config.as_ref().or_crash()?;
        let (_, indent) = split_last_line(tree.leaf_text(node));
        match config.style {
            IndentStyle::Space => {
                if indent.contains('\t')
                    && emitter.emit(
                        tree.end(node).saturating_sub(utf16_len(indent)),
                        "Unexpected tab character(s)",
                    )
                {
                    return normalize(config, indent);
                }
            }
            IndentStyle::Tab => {
                let trailing = expected_trailing_spaces(tree, node, next);
                let spaces = indent.rsplit('\t').next().unwrap_or(indent);
                let rest = indent.strip_suffix(trailing).unwrap_or(indent);
                if spaces > trailing
                    && rest.contains(' ')
                    && emitter.emit(
                        (tree.end(node) + trailing.len()).saturating_sub(utf16_len(spaces)),
                        "Unexpected space character(s)",
                    )
                {
                    return Ok(normalize(config, rest)? + trailing);
                }
            }
        }
        Ok(indent.to_owned())
    }

    fn visit_literal_entry(&self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if !tree.is_kind(tree.next_code_sibling(node), CLOSING_QUOTE) {
            return Ok(());
        }
        let expected = self.current_indent()?;
        let template = tree
            .parent(node)
            .filter(|parent| tree.kind(*parent) == STRING_TEMPLATE)
            .or_crash()?;
        self.visit_closing_quotes(tree, template, &expected, emitter)
    }

    fn visit_closing_quotes(
        &self,
        tree: &mut Tree,
        template: Node,
        expected: &str,
        emitter: &mut Emitter,
    ) -> Flow {
        let trimmed = is_followed_by(tree, template, "trimIndent()")
            || is_followed_by(tree, template, "trimMargin()");
        if !trimmed || !has_newline_entry(tree, template) {
            return Ok(());
        }
        let mixed = has_mixed_margin(
            tree.text(template)
                .split('\n')
                .filter(|line| !line.starts_with(RAW_QUOTES) && !line.ends_with(RAW_QUOTES)),
        );
        if mixed {
            let _ = emitter.emit(
                tree.start(template),
                "Indentation of multiline string should not contain both tab(s) and space(s)",
            );
            return Ok(());
        }
        let expected = self.closing_quotes_indent(tree, template, expected);
        let mut child = tree.first(template);
        while let Some(current) = child {
            fix_closing_quotes(tree, current, &expected, emitter)?;
            child = tree.next(current);
        }
        Ok(())
    }

    fn closing_quotes_indent(&self, tree: &Tree, template: Node, expected: &str) -> String {
        if self.is_official()
            && (tree.is_kind(tree.prev_code_leaf(template), RETURN_KEYWORD)
                || is_function_body_expression(tree, template))
        {
            return tree.indent_without_newline(template) + &self.step;
        }
        if is_line_feed(tree, tree.prev_leaf(template)) {
            return String::new();
        }
        expected.to_owned()
    }
}

fn split_last_line(text: &str) -> (&str, &str) {
    text.rsplit_once('\n').unwrap_or((text, text))
}

fn normalize(config: &IndentConfig, indent: &str) -> Flow<String> {
    if indent.bytes().all(|byte| matches!(byte, b' ' | b'\t')) {
        Ok(config.to_normalized_indent(indent))
    } else {
        Err(Crash)
    }
}

fn is_line_feed(tree: &Tree, leaf: Option<Node>) -> bool {
    leaf.is_some_and(|leaf| tree.text(leaf) == "\n")
}

fn keeps_position_zero(tree: &Tree, node: Node, next: Option<Node>) -> bool {
    let Some(next) = next else {
        return false;
    };
    let at_position_zero = tree.leaf_text(node).ends_with('\n');
    if tree.is_part_of_comment(next) {
        return at_position_zero
            || (tree.kind(next) == BLOCK_COMMENT && tree.text_contains(next, '\n'));
    }
    at_position_zero && tree.kind(next) == OPEN_QUOTE && tree.leaf_text(next) == RAW_QUOTES
}

fn expected_trailing_spaces(tree: &Tree, node: Node, next: Option<Node>) -> &'static str {
    if tree.is_any_kind(next, &[KDOC_LEADING_ASTERISK, KDOC_END]) {
        KDOC_CONTINUATION
    } else if tree.is_kind(tree.parent(node), TYPE_CONSTRAINT_LIST) {
        TYPE_CONSTRAINT_CONTINUATION
    } else {
        ""
    }
}

fn is_elvis(tree: &Tree, node: Option<Node>) -> bool {
    node.is_some_and(|node| {
        tree.kind(node) == OPERATION_REFERENCE && tree.is_kind(tree.first(node), ELVIS)
    })
}

fn skip_annotations_and_comments(tree: &Tree, node: Node) -> Node {
    tree.find_child(node, MODIFIER_LIST)
        .and_then(|modifiers| {
            tree.children(modifiers)
                .find(|child| tree.is_code(*child) && tree.kind(*child) != ANNOTATION_ENTRY)
                .or_else(|| tree.next_code_sibling(modifiers))
        })
        .or_else(|| tree.children(node).find(|child| tree.is_code(*child)))
        .unwrap_or(node)
}

fn preceding_comments_and_white_space(tree: &Tree, node: Node) -> Node {
    let mut from = node;
    while let Some(leaf) = tree.prev_leaf(from) {
        if tree.is_code(leaf) {
            break;
        }
        from = leaf;
    }
    from
}

fn is_blank_line(tree: &Tree, node: Node) -> bool {
    tree.is_white_space(node) && tree.leaf_text(node).matches('\n').nth(1).is_some()
}

fn comment_after_body_expression(tree: &Tree, function: Node) -> Option<Node> {
    if !tree.has_child(function, EQ) {
        return None;
    }
    let next = tree.next(function)?;
    if is_blank_line(tree, next) {
        return None;
    }
    tree.siblings(next)
        .take_while(|sibling| {
            !tree.is_code(*sibling)
                && !is_blank_line(tree, *sibling)
                && !tree.is_kind(tree.next(*sibling), RBRACE)
        })
        .last()
        .filter(|sibling| tree.is_part_of_comment(*sibling))
}

fn is_function_body_expression(tree: &Tree, template: Node) -> bool {
    let separated = tree
        .prev_leaf(template)
        .is_none_or(|leaf| !tree.is_white_space(leaf) || tree.leaf_text(leaf) == " ");
    separated
        && tree
            .prev_code_leaf(template)
            .filter(|leaf| tree.kind(*leaf) == EQ)
            .is_some_and(|leaf| tree.is_kind(tree.parent(leaf), FUN))
}

fn fix_closing_quotes(tree: &mut Tree, node: Node, expected: &str, emitter: &mut Emitter) -> Flow {
    let text = tree.text(node);
    let before_quotes = tree.kind(node) == CLOSING_QUOTE
        || (is_blank(&text) && tree.is_kind(tree.next_code_sibling(node), CLOSING_QUOTE));
    if !before_quotes || !is_line_feed(tree, tree.prev_leaf(node)) {
        return Ok(());
    }
    let (indent, content) = if text == "\n" {
        ("", "")
    } else {
        split_margin(&text, usize::MAX)
    };
    if indent == expected {
        return Ok(());
    }
    let fixed = format!("{expected}{content}");
    if !emitter.emit(
        tree.start(node),
        "Unexpected indent of multiline string closing quotes",
    ) {
        return Ok(());
    }
    if let Some(first) = tree.first(node) {
        if !tree.is_leaf_element(first) {
            return Err(Crash);
        }
        tree.replace_text_with(first, &fixed);
    } else {
        let leaf = tree.new_leaf(REGULAR_STRING_PART, expected);
        tree.insert_before(node, leaf);
    }
    Ok(())
}

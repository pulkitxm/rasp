use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

use crate::attachment::{Side, Sides, find_sides};
use crate::budget::{Budget, Limit};
use crate::kind::{
    ANNOTATED_EXPRESSION, ANNOTATION, ANNOTATION_ENTRY, ANNOTATION_TARGET, BLOCK, BLOCK_COMMENT,
    BY_KEYWORD, CALL_EXPRESSION, CATCH, CLASS, CLASS_BODY, CLASS_INITIALIZER, CLOSING_QUOTE, COLON,
    COMMA, COMMENTS, CONSTRUCTOR_CALLEE, DOT, DOT_QUALIFIED_EXPRESSION, EOL_COMMENT, EQ,
    EXPECT_KEYWORD, FILE, FILE_ANNOTATION_LIST, FINALLY, FOR_KEYWORD, FUN, FUNCTION_LITERAL,
    IDENTIFIER, IMPORT_ALIAS, IMPORT_DIRECTIVE, IMPORT_LIST, KDOC, LABEL, LABEL_QUALIFIER,
    LABELED_EXPRESSION, LAMBDA_ARGUMENT, LBRACE, LITERAL_STRING_TEMPLATE_ENTRY,
    LONG_STRING_TEMPLATE_ENTRY, LONG_TEMPLATE_ENTRY_END, LONG_TEMPLATE_ENTRY_START, LPAR,
    MODIFIER_LIST, MUL, OBJECT_DECLARATION, OPEN_QUOTE, OPERATION_REFERENCE, PACKAGE_DIRECTIVE,
    PERCEQ, PRIMARY_CONSTRUCTOR, PROPERTY, PROPERTY_ACCESSOR, RBRACE, REFERENCE_EXPRESSION, RETURN,
    RETURN_KEYWORD, RPAR, SAFE_ACCESS, SCRIPT, SECONDARY_CONSTRUCTOR, SEMICOLON,
    SHORT_STRING_TEMPLATE_ENTRY, SHORT_TEMPLATE_ENTRY_START, STRING_TEMPLATE,
    SUPER_TYPE_CALL_ENTRY, SUPER_TYPE_LIST, THROW, TRY, TYPE_REFERENCE, VALUE_ARGUMENT,
    VALUE_ARGUMENT_LIST, WHEN, WHITE_SPACE,
};
use crate::protection::{ALL_RULES, Source, Suppression, keeps_suppressions};
use crate::rules::ktlint_suppression::is_plain_directive;
use crate::rules::string_template::is_never_null;
use crate::tree::{Node, Tree};

const MOST_TRIM_CALL: usize = 1024;

#[derive(Clone, Copy)]
struct Comment {
    before: usize,
    anchor: u64,
    text: u64,
    side: Option<Side>,
    at: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Change {
    pub what: &'static str,
    pub parted: Vec<usize>,
}

impl From<&'static str> for Change {
    fn from(what: &'static str) -> Self {
        Self {
            what,
            parted: Vec::new(),
        }
    }
}

impl Comment {
    fn is_kept(self, other: Self) -> bool {
        let is_beside_its_item = match (self.side, other.side) {
            (Some(side), Some(other)) => side == other,
            _ => true,
        };
        is_beside_its_item
            && (self.before, self.anchor, self.text) == (other.before, other.anchor, other.text)
    }
}

#[derive(Default)]
struct Meaning {
    code: Vec<u64>,
    leaves: usize,
    line: usize,
    imports: Vec<String>,
    comments: Vec<Comment>,
    sides: Sides,
    suppressions: Vec<Suppression>,
    owners: Vec<(Node, usize)>,
    modifiers: Modifiers,
    disabled: HashMap<String, Vec<usize>>,
    repeated: Vec<(usize, usize)>,
    budget: Budget,
}

struct Part {
    rank: (u8, u64),
    code: u64,
    comments: Vec<Comment>,
}

#[derive(Default)]
struct Modifiers {
    first: usize,
    end: usize,
    last_on_line: Option<u64>,
}

fn hash(value: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

fn is_code(tree: &Tree, node: Node) -> bool {
    !tree.is_white_space(node) && !COMMENTS.contains(tree.kind(node))
}

fn label(tree: &Tree, owner: Node) -> Option<&str> {
    let label = tree.find_child(owner, LABEL)?;
    Some(tree.leaf_text(tree.find_child(label, IDENTIFIER)?))
}

fn lambda_label(tree: &Tree, literal: Node) -> Option<&str> {
    let lambda = tree.parent(literal)?;
    let parent = tree.parent(lambda)?;
    if tree.kind(parent) == LABELED_EXPRESSION {
        return label(tree, tree.find_child(parent, LABEL_QUALIFIER)?);
    }
    let argument = Some(parent)
        .filter(|parent| matches!(tree.kind(*parent), LAMBDA_ARGUMENT | VALUE_ARGUMENT))?;
    let call = tree
        .parents(argument)
        .find(|parent| tree.kind(*parent) != VALUE_ARGUMENT_LIST)
        .filter(|call| tree.kind(*call) == CALL_EXPRESSION)?;
    let callee = tree.find_child(call, REFERENCE_EXPRESSION)?;
    Some(tree.leaf_text(tree.find_child(callee, IDENTIFIER)?))
}

fn is_in_expect_class(tree: &Tree, node: Node) -> bool {
    tree.parents(node)
        .filter(|parent| matches!(tree.kind(*parent), CLASS | OBJECT_DECLARATION))
        .any(|class| tree.has_modifier(class, EXPECT_KEYWORD))
}

fn annotation_name(tree: &Tree, entry: Node) -> Option<Cow<'_, str>> {
    tree.find_child(entry, CONSTRUCTOR_CALLEE)
        .map(|name| tree.text(name))
}

fn is_suppress(tree: &Tree, entry: Node) -> bool {
    matches!(
        annotation_name(tree, entry).as_deref(),
        Some("Suppress" | "SuppressWarnings" | "kotlin.Suppress")
    )
}

fn comment_content(text: &str) -> &str {
    text.strip_prefix("//").unwrap_or_else(|| {
        let text = text.strip_prefix("/*").unwrap_or(text);
        text.strip_suffix("*/").unwrap_or(text)
    })
}

fn is_block_directive(tree: &Tree, node: Node) -> bool {
    tree.kind(node) == BLOCK_COMMENT && is_plain_directive(comment_content(&tree.text(node)))
}

fn hash_words(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    for word in text.split_whitespace() {
        word.hash(&mut hasher);
    }
    hasher.finish()
}

fn hash_documentation(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    "documentation".hash(&mut hasher);
    for line in text.lines() {
        let line = line.trim_start();
        let line = line.strip_prefix('*').unwrap_or(line);
        for word in line.split_whitespace() {
            word.hash(&mut hasher);
        }
    }
    hasher.finish()
}

fn without_white_space(text: &str) -> String {
    text.split_whitespace().collect()
}

fn margin(call: &str) -> Option<&str> {
    let argument = call.strip_prefix("trimMargin(")?.strip_suffix(')')?.trim();
    if argument.is_empty() {
        return Some("|");
    }
    argument
        .strip_prefix('"')?
        .strip_suffix('"')
        .filter(|prefix| !prefix.is_empty() && !prefix.contains(['$', '\\', '"']))
}

const fn is_kotlin_space(char: char) -> bool {
    matches!(char, '\u{1c}'..='\u{1f}') || (char.is_whitespace() && char != '\u{85}')
}

fn is_blank(line: &str) -> bool {
    line.chars().all(is_kotlin_space)
}

fn trim_call(tree: &Tree, string: Node) -> Option<Node> {
    let parent = tree
        .parent(string)
        .filter(|parent| tree.kind(*parent) == DOT_QUALIFIED_EXPRESSION)?;
    tree.last(parent).filter(|call| {
        tree.len(*call) < MOST_TRIM_CALL
            && matches!(
                tree.leaf_text(tree.first_child_leaf_or_self(*call)),
                "trimIndent" | "trimMargin"
            )
    })
}

fn trimmed(text: &str, call: &str) -> Option<String> {
    let is_indent = without_white_space(call) == "trimIndent()";
    let lines: Vec<&str> = text.split('\n').collect();
    let last = lines.len().saturating_sub(1);
    let has_value = text.contains('\0');
    let indent = lines
        .iter()
        .filter(|_| !has_value)
        .filter(|line| !is_blank(line))
        .map(|line| {
            line.chars()
                .take_while(|char| is_kotlin_space(*char))
                .count()
        })
        .min()
        .unwrap_or(0);
    let margin = if is_indent { None } else { Some(margin(call)?) };
    let mut out = Vec::new();
    for (at, line) in lines.into_iter().enumerate() {
        if (at == 0 || at == last) && is_blank(line) {
            continue;
        }
        out.push(match margin {
            None => line.chars().skip(indent).collect(),
            Some(prefix) => line
                .trim_start_matches(is_kotlin_space)
                .strip_prefix(prefix)
                .unwrap_or(line)
                .to_owned(),
        });
    }
    Some(out.join("\n"))
}

fn returned(tree: &Tree, node: Node) -> Option<Node> {
    tree.children(node)
        .filter(|child| is_code(tree, *child))
        .last()
        .filter(|child| !matches!(tree.kind(*child), RETURN_KEYWORD | LABEL_QUALIFIER))
}

fn returns_a_value(tree: &Tree, function: Node) -> bool {
    let name = tree
        .find_child(function, IDENTIFIER)
        .map(|name| tree.leaf_text(name));
    let mut open: Vec<Node> = tree.children(function).collect();
    while let Some(node) = open.pop() {
        if tree.kind(node) == FUN {
            continue;
        }
        let leaves_function = tree.kind(node) == RETURN
            && tree
                .find_child(node, LABEL_QUALIFIER)
                .is_none_or(|qualifier| label(tree, qualifier) == name);
        if leaves_function && returned(tree, node).is_some() {
            return true;
        }
        open.extend(tree.children(node));
    }
    false
}

struct Redundant {
    value: Node,
    is_body: bool,
}

fn is_statement_end(tree: &Tree, node: Option<Node>) -> bool {
    node.is_none_or(|node| matches!(tree.kind(node), LBRACE | RBRACE))
}

fn neighbour(tree: &Tree, siblings: impl Iterator<Item = Node>) -> Option<Node> {
    let mut siblings = siblings;
    siblings.find(|sibling| is_code(tree, *sibling) && tree.kind(*sibling) != SEMICOLON)
}

fn is_last(tree: &Tree, node: Node) -> bool {
    is_statement_end(tree, neighbour(tree, tree.siblings(node)))
}

fn is_only(tree: &Tree, node: Node) -> bool {
    is_last(tree, node) && is_statement_end(tree, neighbour(tree, tree.siblings_before(node)))
}

fn only_suppresses(tree: &Tree, node: Node) -> bool {
    tree.kind(node) == ANNOTATED_EXPRESSION
        && tree.children(node).all(|child| match tree.kind(child) {
            ANNOTATION => false,
            ANNOTATION_ENTRY => is_suppress(tree, child),
            _ => true,
        })
}

fn suppressed_statement(tree: &Tree, node: Node) -> Node {
    tree.parents(node)
        .take_while(|parent| only_suppresses(tree, *parent))
        .last()
        .unwrap_or(node)
}

fn unsuppressed(tree: &Tree, statement: Node) -> Node {
    let mut node = statement;
    while only_suppresses(tree, node)
        && let Some(inner) = tree
            .children(node)
            .find(|child| is_code(tree, *child) && tree.kind(*child) != ANNOTATION_ENTRY)
    {
        node = inner;
    }
    node
}

fn redundant_return(tree: &Tree, node: Node) -> Option<Redundant> {
    let statement = suppressed_statement(tree, node);
    let block = tree
        .parent(statement)
        .filter(|block| tree.kind(*block) == BLOCK)?;
    let owner = tree.parent(block)?;
    let is_body = tree.kind(owner) == FUN;
    let redundant = match (tree.kind(owner), tree.find_child(node, LABEL_QUALIFIER)) {
        (FUN, None) => is_only(tree, statement),
        (FUNCTION_LITERAL, Some(qualifier)) => {
            let name = label(tree, qualifier);
            name.is_some() && name == lambda_label(tree, owner) && is_last(tree, statement)
        }
        _ => false,
    };
    let value = returned(tree, node).filter(|_| redundant)?;
    Some(Redundant { value, is_body })
}

fn ends_scope(tree: &Tree, brace: Node) -> bool {
    let Some(parent) = tree.parent(brace) else {
        return false;
    };
    match tree.kind(parent) {
        CLASS_BODY => !is_empty_body(tree, parent),
        FUNCTION_LITERAL | WHEN => true,
        BLOCK => match tree.parent(parent).map(|owner| tree.kind(owner)) {
            Some(FUN) => neighbour(tree, tree.siblings_before(brace)).is_none_or(|last| {
                !matches!(tree.kind(unsuppressed(tree, last)), RETURN | THROW)
                    || !is_only(tree, last)
            }),
            Some(
                CATCH
                | CLASS_INITIALIZER
                | FINALLY
                | PROPERTY_ACCESSOR
                | SECONDARY_CONSTRUCTOR
                | TRY,
            ) => true,
            _ => false,
        },
        _ => false,
    }
}

fn string_of_call(tree: &Tree, node: Node) -> Option<Node> {
    let mut children = tree
        .children(node)
        .filter(|child| !tree.is_white_space(*child));
    let (receiver, dot, call) = (children.next()?, children.next()?, children.next()?);
    let is_redundant = tree.kind(node) == DOT_QUALIFIED_EXPRESSION
        && children.next().is_none()
        && tree.kind(dot) == DOT
        && tree.len(call) < MOST_TRIM_CALL
        && without_white_space(&tree.text(call)) == "toString()"
        && is_never_null(tree, receiver);
    is_redundant.then_some(receiver)
}

impl Meaning {
    fn push(&mut self, leaf: impl Hash) {
        self.code.push(hash(leaf));
        self.leaves += 1;
    }

    fn sorted(&mut self, tree: &Tree, node: Node) {
        let first = self.leaves;
        let mut parts: Vec<Part> = Vec::new();
        self.modifiers = Modifiers {
            first,
            end: first,
            last_on_line: None,
        };
        for child in tree.children(node) {
            let (code, comment, leaves) = (self.code.len(), self.comments.len(), self.leaves);
            self.visit(tree, child);
            let code = self.code.split_off(code);
            if code.is_empty() {
                continue;
            }
            let code = hash(code);
            let mut comments = self.comments.split_off(comment);
            for comment in &mut comments {
                let inside = comment.before.wrapping_sub(leaves);
                comment.anchor = hash((code, comment.anchor, inside));
                comment.before = first;
            }
            let rank = match tree.kind(child) {
                ANNOTATION | ANNOTATION_TARGET => (0, code),
                ANNOTATION_ENTRY => (0, hash(annotation_name(tree, child))),
                _ if tree.is_leaf_element(child) => (2, code),
                _ => (1, 0),
            };
            parts.push(Part {
                rank,
                code,
                comments,
            });
            self.modifiers = Modifiers {
                first,
                end: self.leaves,
                last_on_line: Some(code),
            };
        }
        parts.sort_by_key(|part| part.rank);
        for part in parts {
            self.code.push(part.code);
            self.comments.extend(part.comments);
        }
    }

    fn property(&mut self, tree: &Tree, node: Node) {
        self.code.push(hash(PROPERTY.name()));
        let mut name_end = None;
        for child in tree.children(node) {
            let first = self.comments.len();
            self.visit(tree, child);
            match tree.kind(child) {
                IDENTIFIER => name_end = Some(self.leaves),
                WHITE_SPACE | COLON | TYPE_REFERENCE | EQ => {}
                kind if COMMENTS.contains(kind) => {
                    for comment in self.comments.iter_mut().skip(first) {
                        comment.before = name_end.unwrap_or(comment.before);
                    }
                }
                _ => name_end = None,
            }
        }
        self.code.push(0);
    }

    fn string(&mut self, tree: &Tree, node: Node) {
        let mut literal = String::new();
        for child in tree.children(node) {
            match tree.kind(child) {
                OPEN_QUOTE | CLOSING_QUOTE => {}
                LITERAL_STRING_TEMPLATE_ENTRY => tree.write_text(child, &mut literal),
                _ => {
                    literal.push('\0');
                    self.visit(tree, child);
                }
            }
        }
        if literal.contains('\n') {
            self.line = self.leaves;
        }
        let trimmed = trim_call(tree, node).and_then(|call| trimmed(&literal, &tree.text(call)));
        self.push(trimmed.unwrap_or(literal));
    }

    fn template(&mut self, tree: &Tree, node: Node) {
        self.code.push(hash("template"));
        for child in tree.children(node) {
            if !matches!(
                tree.kind(child),
                LONG_TEMPLATE_ENTRY_START | LONG_TEMPLATE_ENTRY_END | SHORT_TEMPLATE_ENTRY_START
            ) {
                self.visit(tree, string_of_call(tree, child).unwrap_or(child));
            }
        }
    }

    fn expression_body(&mut self, tree: &Tree, body: Node) {
        if tree.kind(body) != THROW {
            self.code.push(hash("expression body"));
        }
    }

    fn function(&mut self, tree: &Tree, node: Node) {
        let mut skip = None;
        let mut returns_unit = !tree.has_child(node, COLON) && !tree.has_child(node, EQ);
        let body = tree
            .find_child(node, EQ)
            .and_then(|equals| tree.next_code_sibling(equals));
        for child in tree.children(node) {
            let kind = tree.kind(child);
            if kind == COLON {
                skip = tree.next_code_sibling(child).filter(|next| {
                    tree.kind(*next) == TYPE_REFERENCE
                        && tree.text(*next) == "Unit"
                        && body.map_or_else(
                            || tree.has_child(node, BLOCK) && !returns_a_value(tree, node),
                            |body| tree.kind(body) == THROW,
                        )
                });
                if skip.is_some() {
                    returns_unit = true;
                    continue;
                }
            }
            if kind == EQ {
                if let Some(body) = body {
                    self.expression_body(tree, body);
                }
            } else if Some(child) != skip {
                self.visit(tree, child);
            }
        }
        self.code.push(u64::from(returns_unit));
    }

    fn returns(&mut self, tree: &Tree, node: Node) {
        let Some(Redundant { value, is_body }) = redundant_return(tree, node) else {
            self.composite(tree, node);
            return;
        };
        if is_body {
            self.expression_body(tree, value);
        }
        for child in tree.children(node) {
            if child == value || !is_code(tree, child) {
                self.visit(tree, child);
            }
        }
    }

    fn suppress(&mut self, owner: Node, rule: String, is_expression: bool) {
        self.owners.push((owner, self.suppressions.len()));
        self.suppressions.push(Suppression {
            rule,
            source: if is_expression {
                Source::Expression
            } else {
                Source::Declaration
            },
            start: 0,
            end: 0,
        });
    }

    fn suppressed(&mut self, tree: &Tree, node: Node, owner: Node) -> Option<Vec<String>> {
        if !is_suppress(tree, node) {
            return None;
        }
        let comments = tree
            .descendants(node)
            .filter(|part| COMMENTS.contains(tree.kind(*part)));
        for comment in comments {
            self.comment(tree, comment);
        }
        let arguments = tree
            .find_child(node, VALUE_ARGUMENT_LIST)
            .into_iter()
            .flat_map(|list| tree.children(list))
            .filter(|child| tree.kind(*child) == VALUE_ARGUMENT);
        let is_expression = tree.kind(owner) == ANNOTATED_EXPRESSION;
        let mut others = Vec::new();
        let mut has_positional_rule = false;
        let mut has_name = false;
        for argument in arguments {
            let text = without_white_space(&tree.text(argument));
            let value = text.strip_prefix("names=");
            let list = value
                .unwrap_or(&text)
                .strip_prefix('[')
                .and_then(|list| list.strip_suffix(']'));
            has_name |= value.is_some();
            for id in list.unwrap_or(&text).split(',').filter(|id| !id.is_empty()) {
                if id.starts_with("\"ktlint") {
                    has_positional_rule |= value.is_none();
                    self.suppress(owner, rule_name(id), is_expression);
                } else {
                    others.push(id.to_owned());
                }
            }
        }
        if has_name && has_positional_rule {
            others.push("name next to a value".to_owned());
        }
        others.sort_unstable();
        Some(others)
    }

    fn annotation(&mut self, tree: &Tree, node: Node) {
        let owner = tree
            .parents(node)
            .find(|parent| {
                !matches!(
                    tree.kind(*parent),
                    ANNOTATION | FILE_ANNOTATION_LIST | MODIFIER_LIST
                )
            })
            .unwrap_or(node);
        let Some(others) = self.suppressed(tree, node, owner) else {
            self.composite(tree, node);
            return;
        };
        if !others.is_empty() {
            let target = tree
                .find_child(node, ANNOTATION_TARGET)
                .map(|target| tree.text(target));
            self.push(("Suppress", target, others));
        }
    }

    fn count_suppress(&mut self, tree: &Tree, owner: Node) {
        let entries = tree
            .children(owner)
            .flat_map(|child| {
                let is_list = tree.kind(child) == ANNOTATION;
                let nested = is_list.then(|| tree.children(child));
                std::iter::once(child).chain(nested.into_iter().flatten())
            })
            .filter(|entry| tree.kind(*entry) == ANNOTATION_ENTRY && is_suppress(tree, *entry))
            .count();
        if entries > 1 {
            self.repeated.push((self.leaves, entries));
        }
    }

    fn annotated(&mut self, tree: &Tree, node: Node) {
        self.count_suppress(tree, node);
        for child in tree.children(node) {
            if tree.kind(child) != ANNOTATION_ENTRY {
                self.visit(tree, child);
                continue;
            }
            match self.suppressed(tree, child, node) {
                None => self.visit(tree, child),
                Some(others) => {
                    for other in others {
                        self.suppress(node, other, true);
                    }
                }
            }
        }
    }

    fn super_types(&mut self, tree: &Tree, node: Node) {
        self.code.push(hash("SUPER_TYPE_LIST"));
        let mut calls = Vec::new();
        let mut others = Vec::new();
        let mut is_after_call = false;
        let mut has_other = false;
        let mut is_in_order = true;
        for child in tree.children(node) {
            if is_code(tree, child) && tree.kind(child) != COMMA {
                is_after_call = tree.kind(child) == SUPER_TYPE_CALL_ENTRY;
                is_in_order &= !(is_after_call && has_other);
                has_other |= !is_after_call;
            }
            if is_after_call {
                calls.push(child);
            } else {
                others.push(child);
            }
        }
        for child in calls.into_iter().chain(others) {
            self.visit(tree, child);
        }
        self.code.push(0);
        self.modifiers = Modifiers {
            first: self.leaves,
            end: self.leaves,
            last_on_line: (!is_in_order).then_some(1),
        };
    }

    fn side(&mut self, tree: &Tree, comment: Node) -> Option<Side> {
        if tree.kind(comment) == KDOC {
            return None;
        }
        if !self.sides.contains_key(&comment) {
            find_sides(tree, comment, &mut self.sides, &mut self.budget);
        }
        self.sides.get(&comment).copied().flatten()
    }

    fn comment(&mut self, tree: &Tree, node: Node) {
        let text = tree.text(node);
        let content = comment_content(&text);
        if tree.kind(node) == KDOC || !is_plain_directive(content) {
            let side = self.side(tree, node);
            let modifiers = &self.modifiers;
            let is_beside = modifiers.end == self.leaves;
            self.comments.push(Comment {
                before: if is_beside {
                    modifiers.first
                } else {
                    self.leaves
                },
                anchor: modifiers.last_on_line.filter(|_| is_beside).unwrap_or(0),
                text: if tree.kind(node) == KDOC {
                    hash_documentation(content)
                } else {
                    hash_words(content)
                },
                side,
                at: tree.start(node),
            });
        } else {
            self.directive(tree, node, content.trim());
        }
        if text.contains('\n') {
            self.line = self.leaves;
        }
    }

    fn directive(&mut self, tree: &Tree, node: Node, text: &str) {
        let is_line = tree.kind(node) == EOL_COMMENT;
        let Some(rules) = text.strip_prefix("ktlint-disable") else {
            let rules = text.strip_prefix("ktlint-enable").unwrap_or(text).trim();
            for index in self.disabled.remove(rules).unwrap_or_default() {
                if let Some(directive) = self.suppressions.get_mut(index) {
                    directive.end = self.leaves;
                }
            }
            return;
        };
        if is_line && tree.is_white_space_with_newline(tree.prev_leaf(node)) {
            return;
        }
        let mut names: Vec<String> = rules.split_whitespace().map(rule_name).collect();
        if names.is_empty() {
            names.push(ALL_RULES.to_owned());
        }
        for rule in names {
            if !is_line {
                let open = self.disabled.entry(rules.trim().to_owned()).or_default();
                open.push(self.suppressions.len());
            }
            self.suppressions.push(Suppression {
                rule,
                source: Source::Directive { at: self.leaves },
                start: if is_line { self.line } else { self.leaves },
                end: if is_line { self.leaves } else { usize::MAX },
            });
        }
    }

    fn composite(&mut self, tree: &Tree, node: Node) {
        self.code.push(hash(tree.kind(node).name()));
        self.children(tree, node);
        self.code.push(0);
    }

    fn children(&mut self, tree: &Tree, node: Node) {
        for child in tree.children(node) {
            self.visit(tree, child);
        }
    }

    fn comments_in(&mut self, tree: &Tree, node: Node) {
        for child in tree.children(node).filter(|child| !is_code(tree, *child)) {
            self.visit(tree, child);
        }
    }

    fn memory(&self) -> usize {
        self.code.capacity() * size_of::<u64>()
            + self.comments.capacity() * size_of::<Comment>()
            + self.sides.capacity() * size_of::<(Node, Option<Side>)>()
            + self.suppressions.capacity() * size_of::<Suppression>()
    }

    fn visit(&mut self, tree: &Tree, node: Node) {
        let memory = self.memory();
        if self.budget.step(|| memory).is_err() {
            return;
        }
        let start = self.leaves;
        self.enter(tree, node);
        while let Some((owner, index)) = self.owners.pop_if(|(owner, _)| *owner == node) {
            if let Some(suppression) = self.suppressions.get_mut(index) {
                suppression.start = start;
                suppression.end = if tree.kind(owner) == FILE {
                    usize::MAX
                } else {
                    self.leaves
                };
            }
        }
    }

    fn enter(&mut self, tree: &Tree, node: Node) {
        match tree.kind(node) {
            WHITE_SPACE => {
                if tree.text_contains(node, '\n') {
                    self.line = self.leaves;
                    if !tree
                        .next_leaf(node)
                        .is_some_and(|next| is_block_directive(tree, next))
                    {
                        self.modifiers.last_on_line = None;
                    }
                }
            }
            RBRACE => self.leaves += usize::from(ends_scope(tree, node)),
            LBRACE => self.modifiers.last_on_line = None,
            COMMA | SEMICOLON => {}
            COLON | DOT | EQ | OPERATION_REFERENCE | SAFE_ACCESS => {
                let leaves = self.leaves;
                self.code(tree, node);
                self.leaves = leaves;
            }
            kind if COMMENTS.contains(kind) => self.comment(tree, node),
            BLOCK | FILE | IMPORT_LIST | SCRIPT => self.children(tree, node),
            ANNOTATED_EXPRESSION => self.annotated(tree, node),
            SUPER_TYPE_LIST => self.super_types(tree, node),
            CLASS_BODY if is_empty_body(tree, node) => self.children(tree, node),
            VALUE_ARGUMENT_LIST if is_redundant_list(tree, node) => self.comments_in(tree, node),
            PRIMARY_CONSTRUCTOR if is_default_constructor(tree, node) => {}
            MODIFIER_LIST | FILE_ANNOTATION_LIST => {
                self.count_suppress(tree, node);
                self.sorted(tree, node);
            }
            ANNOTATION => self.sorted(tree, node),
            ANNOTATION_ENTRY => self.annotation(tree, node),
            IMPORT_DIRECTIVE => self.import(tree, node),
            STRING_TEMPLATE => self.string(tree, node),
            LONG_STRING_TEMPLATE_ENTRY | SHORT_STRING_TEMPLATE_ENTRY => self.template(tree, node),
            RETURN => self.returns(tree, node),
            PROPERTY => self.property(tree, node),
            FUN => {
                self.code.push(hash("FUN"));
                self.function(tree, node);
                self.code.push(0);
            }
            _ => self.code(tree, node),
        }
    }

    fn code(&mut self, tree: &Tree, node: Node) {
        if tree.is_leaf_element(node) {
            self.push((tree.kind(node).name(), tree.leaf_text(node)));
        } else if !tree.is_empty(node) {
            self.composite(tree, node);
        }
    }

    fn import(&mut self, tree: &Tree, node: Node) {
        let text = import_text(tree, node);
        let first = self.comments.len();
        for comment in tree
            .descendants(node)
            .filter(|child| COMMENTS.contains(tree.kind(*child)))
        {
            self.comment(tree, comment);
        }
        for comment in self.comments.iter_mut().skip(first) {
            comment.anchor = hash(&text);
        }
        self.imports.push(text);
    }

    fn of(tree: &Tree, budget: &mut Budget) -> Result<Self, Limit> {
        let mut meaning = Self {
            budget: *budget,
            ..Self::default()
        };
        meaning.visit(tree, tree.root());
        meaning.sides = Sides::new();
        meaning.imports.sort_unstable();
        meaning.imports.dedup();
        meaning
            .comments
            .sort_by_key(|comment| (comment.before, comment.anchor));
        budget.join(&meaning.budget)?;
        budget.check(meaning.memory())?;
        Ok(meaning)
    }
}

fn import_text(tree: &Tree, node: Node) -> String {
    let mut text = String::new();
    for leaf in tree
        .descendants(node)
        .filter(|child| tree.is_leaf_element(*child))
    {
        if tree.kind(leaf) == SEMICOLON || !is_code(tree, leaf) {
            continue;
        }
        text.push(' ');
        text.push_str(tree.leaf_text(leaf).trim_matches('`'));
    }
    text
}

fn rule_name(text: &str) -> String {
    let id = text.trim_matches('"');
    let id = id.strip_prefix("ktlint:").unwrap_or(id);
    let id = id
        .strip_prefix("standard:")
        .or_else(|| id.strip_prefix("experimental:"))
        .unwrap_or(id);
    id.to_owned()
}

fn is_empty_body(tree: &Tree, node: Node) -> bool {
    tree.children(node).all(|child| {
        !is_code(tree, child) || matches!(tree.kind(child), LBRACE | RBRACE | SEMICOLON)
    })
}

fn is_default_constructor(tree: &Tree, node: Node) -> bool {
    let empty = tree
        .descendants(node)
        .filter(|child| tree.is_leaf(*child) && !tree.is_white_space(*child))
        .all(|child| matches!(tree.kind(child), LPAR | RPAR));
    empty
        && tree.parent(node).is_some_and(|class| {
            !is_in_expect_class(tree, node)
                && tree
                    .find_child(class, CLASS_BODY)
                    .is_none_or(|body| !tree.has_child(body, SECONDARY_CONSTRUCTOR))
        })
}

fn is_redundant_list(tree: &Tree, node: Node) -> bool {
    tree.children(node)
        .all(|child| !is_code(tree, child) || matches!(tree.kind(child), LPAR | RPAR))
        && tree
            .next_code_sibling(node)
            .is_some_and(|next| tree.kind(next) == LAMBDA_ARGUMENT)
}

const LOOP_OPERATORS: &[&str] = &["next", "hasNext"];

fn import_names(tree: &Tree, node: Node) -> (Option<String>, Option<String>) {
    let names: Vec<&str> = tree
        .descendants(node)
        .filter(|leaf| tree.kind(*leaf) == IDENTIFIER)
        .map(|leaf| tree.leaf_text(leaf).trim_matches('`'))
        .collect();
    let mut names = names.into_iter().rev().map(str::to_owned);
    let name = names.next();
    let owner = names.next().filter(|_| !tree.has_child(node, IMPORT_ALIAS));
    (name, owner)
}

type Uses<'a> = HashMap<&'a str, HashSet<Option<&'a str>>>;

fn uses<'a>(tree: &'a Tree, budget: &mut Budget) -> Result<Uses<'a>, Limit> {
    let plain = |leaf: Node| tree.leaf_text(leaf).trim_matches('`');
    let mut uses = Uses::new();
    let code = tree
        .children(tree.root())
        .filter(|child| !matches!(tree.kind(*child), IMPORT_LIST | PACKAGE_DIRECTIVE))
        .flat_map(|child| tree.descendants(child))
        .filter(|node| tree.is_leaf_element(*node));
    for leaf in code {
        budget.step(|| 0)?;
        match tree.kind(leaf) {
            FOR_KEYWORD => {
                for name in LOOP_OPERATORS {
                    uses.entry(name).or_default().insert(None);
                }
            }
            PERCEQ => _ = uses.entry("remAssign").or_default().insert(None),
            BY_KEYWORD => _ = uses.entry("provideDelegate").or_default().insert(None),
            IDENTIFIER
                if tree.is_any_kind(
                    tree.parent(leaf),
                    &[REFERENCE_EXPRESSION, OPERATION_REFERENCE],
                ) =>
            {
                let owner = tree
                    .prev_code_leaf(leaf)
                    .filter(|dot| tree.kind(*dot) == DOT)
                    .and_then(|dot| tree.prev_code_leaf(dot))
                    .map(plain);
                uses.entry(plain(leaf)).or_default().insert(owner);
            }
            _ => {}
        }
    }
    Ok(uses)
}

fn drops_used_import(before: &Tree, kept: &[String], budget: &mut Budget) -> Result<bool, Limit> {
    let uses = uses(before, budget)?;
    let imports = before
        .children(before.root())
        .filter(|list| before.kind(*list) == IMPORT_LIST)
        .flat_map(|list| before.children(list))
        .filter(|node| before.kind(*node) == IMPORT_DIRECTIVE);
    for import in imports {
        budget.step(|| 0)?;
        if kept.binary_search(&import_text(before, import)).is_ok() {
            continue;
        }
        let is_used = match import_names(before, import) {
            _ if before.has_child(import, MUL) => true,
            (Some(name), owner) => uses.get(name.as_str()).is_some_and(|owners| {
                owners
                    .iter()
                    .any(|used| used.is_none() || *used != owner.as_deref())
            }),
            (None, _) => true,
        };
        if is_used {
            return Ok(true);
        }
    }
    Ok(false)
}

fn keeps_comments(before: &[Comment], after: &[Comment]) -> bool {
    before.len() == after.len()
        && before
            .iter()
            .zip(after)
            .all(|(before, after)| before.is_kept(*after))
}

fn parted_from_next_item(before: &[Comment], after: &[Comment]) -> Vec<usize> {
    before
        .iter()
        .zip(after)
        .filter(|(before, after)| {
            before.side == Some(Side::ItemAfter) && after.side == Some(Side::ItemBefore)
        })
        .map(|(before, _)| before.at)
        .collect()
}

fn changes_a_comment(before: &[Comment], after: &[Comment]) -> bool {
    let texts = |comments: &[Comment]| {
        let mut texts: Vec<u64> = comments.iter().map(|comment| comment.text).collect();
        texts.sort_unstable();
        texts
    };
    texts(before) != texts(after)
}

pub fn difference(
    before_tree: &Tree,
    after_tree: &Tree,
    budget: &mut Budget,
) -> Result<Option<Change>, Limit> {
    let held = before_tree.memory() + after_tree.memory();
    let mut first = budget.holding(held);
    let before = Meaning::of(before_tree, &mut first)?;
    let mut second = budget.holding(held + before.memory());
    let after = Meaning::of(after_tree, &mut second)?;
    let adds_import = || {
        let is_known = |import: &String| before.imports.binary_search(import).is_ok();
        !after.imports.iter().all(is_known)
    };
    if before.code != after.code {
        return Ok(Some("change what the code in this file does".into()));
    }
    if !keeps_comments(&before.comments, &after.comments) {
        if changes_a_comment(&before.comments, &after.comments) {
            return Ok(Some("change the text of a comment in this file".into()));
        }
        return Ok(Some(Change {
            what: "move a comment of this file to other code",
            parted: parted_from_next_item(&before.comments, &after.comments),
        }));
    }
    if before.repeated != after.repeated
        || !keeps_suppressions(&before.suppressions, &after.suppressions)
    {
        return Ok(Some("change what this file suppresses".into()));
    }
    if before.imports != after.imports
        && (adds_import() || drops_used_import(before_tree, &after.imports, budget)?)
    {
        return Ok(Some("remove an import this file uses".into()));
    }
    budget.check(held)?;
    Ok(None)
}

#[cfg(test)]
mod tests;

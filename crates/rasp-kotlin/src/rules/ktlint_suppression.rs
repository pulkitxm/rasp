use std::collections::{BTreeSet, HashSet};

use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{
    ANNOTATED_EXPRESSION, ANNOTATION, ANNOTATION_ENTRY, BINARY_EXPRESSION, BLOCK, BLOCK_COMMENT,
    CALL_EXPRESSION, CLASS, CLASS_INITIALIZER, COLLECTION_LITERAL_EXPRESSION, COMMA,
    CONSTRUCTOR_CALLEE, ENUM_ENTRY, EOL_COMMENT, FILE, FILE_ANNOTATION_LIST, FUN, FUNCTION_LITERAL,
    IDENTIFIER, IMPORT_LIST, KT_DECLARATION, KT_EXPRESSION, Kind, KindSet, LAMBDA_EXPRESSION,
    LITERAL_STRING_TEMPLATE_ENTRY, MODIFIER_LIST, PACKAGE_DIRECTIVE, PRIMARY_CONSTRUCTOR, PROPERTY,
    PROPERTY_ACCESSOR, REFERENCE_EXPRESSION, SECONDARY_CONSTRUCTOR, STRING_TEMPLATE,
    TYPE_ARGUMENT_LIST, TYPE_PARAMETER, TYPE_PARAMETER_LIST, TYPE_PROJECTION, TYPE_REFERENCE,
    USER_TYPE, VALUE_ARGUMENT, VALUE_ARGUMENT_LIST, VALUE_PARAMETER, VALUE_PARAMETER_LIST,
};
use crate::parser::parse;
use crate::rules;
use crate::tree::{Node, Tree, utf16_len};

const ALL_RULES: &str = "\"ktlint\"";
const LISTS: &[Kind] = &[
    TYPE_ARGUMENT_LIST,
    TYPE_PARAMETER_LIST,
    VALUE_ARGUMENT_LIST,
    VALUE_PARAMETER_LIST,
];
const LIST_ELEMENTS: &[Kind] = &[
    TYPE_PROJECTION,
    TYPE_PARAMETER,
    VALUE_ARGUMENT,
    VALUE_PARAMETER,
];

#[derive(Default)]
pub struct KtlintSuppressionRule {
    careful: bool,
    only: Option<Vec<String>>,
    bounds: Option<Bounds>,
    kept: HashSet<String>,
}

struct Bounds {
    leading: HashSet<Node>,
    trailing: HashSet<Node>,
}

fn is_header(tree: &Tree, leaf: Node) -> bool {
    tree.parents(leaf).any(|parent| {
        matches!(
            tree.kind(parent),
            PACKAGE_DIRECTIVE | IMPORT_LIST | FILE_ANNOTATION_LIST | MODIFIER_LIST
        )
    })
}

fn bounds(tree: &Tree) -> Bounds {
    let (mut leading, mut trailing, mut in_body) = (HashSet::new(), HashSet::new(), false);
    for leaf in tree.leaves_including_self(tree.first_child_leaf_or_self(tree.root())) {
        if tree.is_part_of_comment(leaf) {
            if !in_body {
                _ = leading.insert(leaf);
            }
            _ = trailing.insert(leaf);
        } else if !tree.is_white_space(leaf) && !tree.is_empty(leaf) {
            trailing.clear();
            in_body = in_body || !is_header(tree, leaf);
        }
    }
    Bounds { leading, trailing }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Disable,
    Enable,
}

impl Action {
    const fn id(self) -> &'static str {
        match self {
            Self::Disable => "ktlint-disable",
            Self::Enable => "ktlint-enable",
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
enum Change {
    Valid(String),
    Invalid(String, usize),
}

struct Directive {
    node: Node,
    before: usize,
    action: Action,
    rules: String,
}

fn qualified(id: &str) -> String {
    let id = id.strip_prefix("ktlint:").unwrap_or(id);
    let (set, rule) = id.split_once(':').unwrap_or(("standard", id));
    let set = if set == "experimental" {
        "standard"
    } else {
        set
    };
    format!("{set}:{rule}")
}

fn unquoted(text: &str) -> &str {
    text.strip_prefix('"')
        .and_then(|text| text.strip_suffix('"'))
        .unwrap_or(text)
}

fn fully_qualified(id: &str) -> String {
    match id {
        ALL_RULES | "ktlint" => ALL_RULES.to_owned(),
        _ => format!("\"ktlint:{}\"", qualified(unquoted(id))),
    }
}

fn is_ktlint_id(text: &str) -> bool {
    text.strip_prefix('"')
        .unwrap_or(text)
        .starts_with("ktlint:")
}

fn directive(tree: &Tree, node: Node) -> Option<Directive> {
    let text = match tree.kind(node) {
        EOL_COMMENT | BLOCK_COMMENT => tree.leaf_text(node),
        _ => return None,
    };
    let content = if tree.kind(node) == EOL_COMMENT {
        text.strip_prefix("//").unwrap_or(text)
    } else {
        let text = text.strip_prefix("/*").unwrap_or(text);
        text.strip_suffix("*/").unwrap_or(text)
    }
    .trim();
    let (action, rules) = directive_action(content)?;
    let (before, _) = text.split_once(action.id())?;
    Some(Directive {
        node,
        before: utf16_len(before),
        action,
        rules: rules.to_owned(),
    })
}

fn directive_action(text: &str) -> Option<(Action, &str)> {
    [Action::Disable, Action::Enable]
        .into_iter()
        .find_map(|action| Some((action, text.strip_prefix(action.id())?)))
}

fn is_rule(id: &str) -> bool {
    !id.starts_with("internal:") && rules::all().iter().any(|definition| definition.id == id)
}

fn names_only_rules(words: &str) -> bool {
    words
        .split_whitespace()
        .all(|word| is_rule(&qualified(word)))
}

pub fn is_plain_directive(text: &str) -> bool {
    let text = text.trim();
    directive_action(text).is_some_and(|(_, rules)| names_only_rules(rules))
}

fn is_top_level(tree: &Tree, node: Node) -> bool {
    tree.kind(node) == FILE || tree.is_kind(tree.parent(node), FILE)
}

fn is_suppressible(tree: &Tree, node: Node) -> bool {
    tree.is_any_kind(tree.parent(node), &[CLASS, FUN, PROPERTY])
}

fn is_file_annotation(tree: &Tree, node: Node) -> bool {
    is_top_level(tree, node)
        || (tree.kind(node) == BLOCK_COMMENT
            && is_suppressible(tree, node)
            && tree
                .parent(node)
                .is_some_and(|parent| is_top_level(tree, parent)))
}

impl Directive {
    fn offset(&self, tree: &Tree) -> usize {
        tree.start(self.node) + self.before
    }

    fn matching_enable(&self, tree: &Tree) -> Option<Node> {
        let anchor = if is_suppressible(tree, self.node) {
            tree.parent(self.node)?
        } else {
            self.node
        };
        tree.siblings(anchor).find(|sibling| {
            directive(tree, *sibling)
                .is_some_and(|other| other.action == Action::Enable && other.rules == self.rules)
        })
    }

    fn promoted(&self, tree: &Tree) -> bool {
        if is_file_annotation(tree, self.node) {
            return false;
        }
        let matching = self.matching_enable(tree);
        if is_suppressible(tree, self.node) {
            let next = tree.parent(self.node).and_then(|parent| {
                tree.siblings(parent)
                    .find(|sibling| !tree.is_white_space(*sibling))
            });
            return matching != next;
        }
        tree.is_any_kind(tree.parent(self.node), LISTS)
            && matching.is_some_and(|enable| {
                tree.siblings_before(enable)
                    .take_while(|sibling| *sibling != self.node)
                    .filter(|sibling| LIST_ELEMENTS.contains(&tree.kind(*sibling)))
                    .count()
                    > 1
            })
    }
}

#[derive(Debug)]
pub enum Kept {
    Owner(Node),
    From,
    Until,
}

pub fn kept(tree: &Tree, node: Node) -> Option<(Kept, String)> {
    let found = directive(tree, node)?;
    let kept = match (tree.kind(node) == BLOCK_COMMENT, found.action) {
        (true, _) if !is_file_annotation(tree, node) => return None,
        (true, Action::Disable) => Kept::From,
        (true, Action::Enable) => Kept::Until,
        (false, Action::Enable) => return None,
        (false, Action::Disable) => {
            let previous = tree.prev_leaf(node)?;
            let covers_file = !tree.is_white_space_with_newline(Some(previous))
                && (is_top_level(tree, node)
                    || target(tree, node, false).is_ok_and(|target| tree.kind(target) == FILE));
            if !covers_file {
                return None;
            }
            let is_outermost = |owner: &Node| {
                tree.parent(*owner)
                    .is_some_and(|parent| matches!(tree.kind(parent), FILE | IMPORT_LIST))
            };
            let code = tree.prev_code_leaf(node)?;
            Kept::Owner(
                std::iter::once(code)
                    .chain(tree.parents(code))
                    .find(is_outermost)?,
            )
        }
    };
    Some((kept, found.rules))
}

pub fn valid_rules(words: &str) -> Option<BTreeSet<String>> {
    let rules: BTreeSet<String> = words
        .split_whitespace()
        .map(qualified)
        .filter(|id| is_rule(id))
        .collect();
    (!rules.is_empty() || words.trim().is_empty()).then_some(rules)
}

fn remove_preceding_white_space(tree: &mut Tree, node: Node) {
    if let Some(previous) = tree
        .prev_leaf(node)
        .filter(|leaf| tree.is_white_space(*leaf))
    {
        tree.remove(previous);
    }
}

fn remove_directive(tree: &mut Tree, node: Node, careful: bool) {
    let is_between_words = careful
        && tree
            .prev_leaf(node)
            .zip(tree.next_leaf(node))
            .is_some_and(|(before, after)| tree.is_glued(before, after));
    if is_between_words {
        let space = tree.new_white_space(" ");
        tree.replace(node, space);
    } else {
        tree.remove(node);
    }
}

pub fn remove_space_before_comment(tree: &mut Tree, node: Node) -> bool {
    let space = tree.next_leaf(node).filter(|next| {
        tree.is_white_space_with_newline(tree.prev_leaf(node))
            && tree.is_white_space(*next)
            && !tree.is_white_space_with_newline(*next)
            && tree
                .next_leaf(*next)
                .is_some_and(|leaf| tree.is_part_of_comment(leaf))
    });
    if let Some(space) = space {
        tree.remove(space);
    }
    space.is_some()
}

fn inspect_parent(tree: &Tree, node: Node, force_file: bool) -> bool {
    let kind = tree.kind(node);
    let parent = tree.parent(node).map(|parent| tree.kind(parent));
    let parent_is = |set: bool| parent.is_some() && set;
    force_file
        || matches!(
            kind,
            CLASS_INITIALIZER
                | BINARY_EXPRESSION
                | BLOCK
                | PRIMARY_CONSTRUCTOR
                | FUNCTION_LITERAL
                | LAMBDA_EXPRESSION
        )
        || parent == Some(STRING_TEMPLATE)
        || (KT_EXPRESSION.contains(kind)
            && parent_is(parent.is_some_and(|parent| {
                KT_EXPRESSION.contains(parent)
                    && parent != BLOCK
                    && !KT_DECLARATION.contains(parent)
            })))
        || (!KT_DECLARATION.contains(kind) && !KT_EXPRESSION.contains(kind))
}

fn target(tree: &Tree, node: Node, force_file: bool) -> Flow<Node> {
    let mut current = node;
    let mut binary = false;
    let mut stop = !force_file && is_top_level(tree, node);
    while !stop && inspect_parent(tree, current, force_file) {
        if tree.kind(current) == BINARY_EXPRESSION {
            binary = true;
        }
        let Some(parent) = tree.parent(current) else {
            break;
        };
        stop = LIST_ELEMENTS.contains(&tree.kind(current)) && !binary;
        if !stop {
            let ignorable = LISTS.contains(&tree.kind(parent))
                && (tree.kind(current) == COMMA
                    || tree.is_white_space(current)
                    || tree.is_part_of_comment(current));
            current = if ignorable {
                tree.next_code_sibling(current)
                    .map(|next| tree.first_child_leaf_or_self(next))
                    .and_then(|leaf| tree.parent(leaf))
                    .or_crash()?
            } else {
                parent
            };
        }
    }
    Ok(current)
}

fn annotation_name(tree: &Tree, node: Node) -> Option<&'static str> {
    if !matches!(tree.kind(node), ANNOTATION | ANNOTATION_ENTRY) {
        return None;
    }
    let name = [
        CONSTRUCTOR_CALLEE,
        TYPE_REFERENCE,
        USER_TYPE,
        REFERENCE_EXPRESSION,
        IDENTIFIER,
    ]
    .into_iter()
    .try_fold(node, |node, kind| tree.find_child(node, kind))?;
    ["Suppress", "SuppressWarnings"]
        .into_iter()
        .find(|known| tree.leaf_text(name) == *known)
}

fn existing(tree: &Tree, annotation: Node) -> BTreeSet<String> {
    let (list, kind) = match tree.find_descendant(annotation, COLLECTION_LITERAL_EXPRESSION) {
        Some(list) => (Some(list), STRING_TEMPLATE),
        None => (
            tree.find_child(annotation, VALUE_ARGUMENT_LIST),
            VALUE_ARGUMENT,
        ),
    };
    list.map_or_default(|list| {
        tree.children(list)
            .filter(|child| tree.kind(*child) == kind)
            .map(|child| tree.text(child).into_owned())
            .collect()
    })
}

fn joined(suppressions: &BTreeSet<String>) -> String {
    let texts: Vec<&str> = suppressions.iter().map(String::as_str).collect();
    texts.join(", ")
}

fn file_annotation(tree: &mut Tree, name: &str, suppressions: &BTreeSet<String>) -> Flow<Node> {
    let other = parse(&format!("@file:{name}({})", joined(suppressions)), false);
    let list = other.first(other.root()).or_crash()?;
    Ok(tree.import(&other, list))
}

fn modifier_annotation(
    tree: &mut Tree,
    name: &str,
    suppressions: &BTreeSet<String>,
) -> Flow<(Node, Node)> {
    let snippet = tree
        .create_from_text(&format!(
            "@{name}({})\nfun foo() {{}}",
            joined(suppressions)
        ))
        .or_crash()?;
    let function = tree.find_child(snippet, FUN).or_crash()?;
    let list = tree.find_child(function, MODIFIER_LIST).or_crash()?;
    let entry = tree.find_child(list, ANNOTATION_ENTRY).or_crash()?;
    Ok((list, entry))
}

fn create_annotation(
    tree: &mut Tree,
    node: Node,
    name: &str,
    suppressions: &BTreeSet<String>,
) -> Flow {
    match tree.kind(node) {
        FILE => {
            let annotation = file_annotation(tree, name, suppressions)?;
            if let Some(package) = tree.find_child(node, PACKAGE_DIRECTIVE) {
                tree.insert_before(package, annotation);
                let indent = format!("\n{}", tree.indent(node));
                let space = tree.new_white_space(&indent);
                tree.insert_before(package, space);
            }
        }
        ANNOTATION_ENTRY => {
            let new = if tree.is_kind(tree.parent(node), FILE_ANNOTATION_LIST) {
                let list = file_annotation(tree, name, suppressions)?;
                tree.first(list).or_crash()?
            } else {
                modifier_annotation(tree, name, suppressions)?.1
            };
            tree.remove(new);
            tree.replace_with(node, new);
        }
        CLASS
        | ENUM_ENTRY
        | FUN
        | FUNCTION_LITERAL
        | PRIMARY_CONSTRUCTOR
        | SECONDARY_CONSTRUCTOR
        | PROPERTY
        | PROPERTY_ACCESSOR => {
            let indent = tree.indent(node);
            let space = tree.new_white_space(&indent);
            let first = tree.first(node);
            tree.add_child(node, space, first);
            let (list, _) = modifier_annotation(tree, name, suppressions)?;
            tree.add_child(node, list, Some(space));
        }
        kind => {
            let parent = tree.parent(node).or_crash()?;
            let entry = if KT_EXPRESSION.contains(kind)
                && kind != ANNOTATED_EXPRESSION
                && kind != VALUE_PARAMETER
            {
                let indent = tree.indent_without_newline(node);
                let text = format!(
                    "{indent}@{name}({})\n{indent}{}",
                    joined(suppressions),
                    tree.text(node)
                );
                let snippet = tree.create_from_text(&text).or_crash()?;
                let annotated = tree.find_child(snippet, ANNOTATED_EXPRESSION).or_crash()?;
                tree.find_child(annotated, ANNOTATION_ENTRY).or_crash()?
            } else {
                modifier_annotation(tree, name, suppressions)?.1
            };
            tree.add_child(parent, entry, Some(node));
            let indent = tree.indent(node);
            let space = tree.new_white_space(&indent);
            tree.add_child(parent, space, Some(node));
        }
    }
    Ok(())
}

fn insert_suppression(tree: &mut Tree, node: Node, ids: &[String], force_file: bool) -> Flow {
    if ids.is_empty() {
        return Ok(());
    }
    let ids: BTreeSet<String> = ids.iter().map(|id| fully_qualified(id)).collect();
    let target = target(tree, node, force_file)?;
    let holder = match tree.kind(target) {
        FILE => tree.find_child(target, FILE_ANNOTATION_LIST),
        ANNOTATED_EXPRESSION => Some(target),
        _ => tree.find_child(target, MODIFIER_LIST),
    };
    let find = |name: &'static str| {
        holder.and_then(|holder| {
            tree.children(holder)
                .filter(|child| annotation_name(tree, *child) == Some(name))
                .last()
                .map(|annotation| (name, annotation))
        })
    };
    let Some((name, annotation)) = find("Suppress").or_else(|| find("SuppressWarnings")) else {
        return create_annotation(tree, target, "Suppress", &ids);
    };
    let mut merged = existing(tree, annotation);
    merged.extend(ids);
    if merged.contains(ALL_RULES) {
        merged.retain(|id| !is_ktlint_id(id));
    }
    create_annotation(tree, annotation, name, &merged)
}

impl KtlintSuppressionRule {
    fn known(&self, id: &str) -> bool {
        is_rule(id)
            && self
                .only
                .as_ref()
                .is_none_or(|only| only.iter().any(|rule| rule == id))
    }

    fn visit_annotation(&self, tree: &mut Tree, node: Node, emitter: &mut Emitter) {
        if !is_ktlint_id(&tree.text(node)) {
            return;
        }
        let Some(argument) = tree.find_parent(node, VALUE_ARGUMENT) else {
            return;
        };
        let annotated = tree.is_any_kind(argument, &[ANNOTATION, ANNOTATION_ENTRY])
            || tree
                .parents(argument)
                .any(|parent| matches!(tree.kind(parent), ANNOTATION | ANNOTATION_ENTRY));
        if !annotated {
            return;
        }
        let Some(entry) = tree.find_descendant(node, LITERAL_STRING_TEMPLATE_ENTRY) else {
            return;
        };
        let text = tree.text(entry).into_owned();
        let full = fully_qualified(&text);
        let id = unquoted(&full);
        let offset = tree.start(entry);
        if !self.known(&qualified(id)) {
            emitter.report(
                offset,
                format!("Ktlint rule with id '{id}' is unknown or not loaded"),
            );
        } else if id != text
            && emitter.emit(
                offset,
                "Identifier to suppress ktlint rule must be fully qualified with the rule set id",
            )
        {
            let new = tree
                .create_from_text(&format!("listOf(\"{id}\")"))
                .and_then(|snippet| {
                    [
                        CALL_EXPRESSION,
                        VALUE_ARGUMENT_LIST,
                        VALUE_ARGUMENT,
                        STRING_TEMPLATE,
                        LITERAL_STRING_TEMPLATE_ENTRY,
                    ]
                    .into_iter()
                    .try_fold(snippet, |node, kind| tree.find_child(node, kind))
                });
            if let Some(new) = new {
                tree.remove(new);
                tree.replace_with(entry, new);
            }
        }
    }

    fn changes(&self, rules: &str) -> Vec<Change> {
        let mut changes: Vec<Change> = Vec::new();
        for id in rules.trim().split(' ').map(str::trim) {
            if id.is_empty() {
                continue;
            }
            let id = qualified(id);
            let change = if self.known(&id) {
                Change::Valid(id)
            } else {
                let before = rules.split_once(&id).map(|(before, _)| utf16_len(before));
                Change::Invalid(id, before.map_or(0, |length| length + 1))
            };
            if matches!(change, Change::Invalid(..)) || !changes.contains(&change) {
                changes.push(change);
            }
        }
        if changes.is_empty() {
            changes.push(Change::Valid(ALL_RULES.to_owned()));
        }
        changes
    }

    fn covers_file(&mut self, tree: &Tree, found: &Directive) -> bool {
        let bounds = self.bounds.get_or_insert_with(|| bounds(tree));
        bounds.leading.contains(&found.node)
            && found
                .matching_enable(tree)
                .is_none_or(|enable| bounds.trailing.contains(&enable))
    }

    fn visit_disable(&mut self, tree: &mut Tree, found: &Directive, emitter: &mut Emitter) -> Flow {
        let node = found.node;
        let block = tree.kind(node) == BLOCK_COMMENT;
        let to_file = is_file_annotation(tree, node);
        if block && !to_file && found.matching_enable(tree).is_none() {
            emitter.report(
                found.offset(tree),
                "Directive 'ktlint-disable' is deprecated. The matching 'ktlint-enable' directive is not found in same scope. Replace with @Suppress annotation",
            );
            return Ok(());
        }
        let changes = self.changes(&found.rules);
        let anchor = if block && found.promoted(tree) {
            tree.parent(node).and_then(|parent| tree.parent(parent))
        } else {
            Some(node)
        };
        let silences_more = anchor.is_some_and(|anchor| {
            changes
                .iter()
                .any(|change| matches!(change, Change::Valid(_)))
                && target(tree, anchor, to_file).is_ok_and(|target| tree.kind(target) == FILE)
        }) && !if block {
            self.covers_file(tree, found)
        } else {
            tree.prev_leaf(node).is_none()
        };
        let message = "Directive 'ktlint-disable' is deprecated. Replace with @Suppress annotation";
        let fix = if silences_more {
            emitter.report(found.offset(tree), message);
            if block {
                _ = self.kept.insert(found.rules.clone());
            }
            false
        } else {
            emitter.emit(found.offset(tree), message)
        };
        let mut valid = Vec::new();
        for change in changes {
            match change {
                Change::Valid(id) => valid.push(id),
                Change::Invalid(id, at) => emitter.report(
                    found.offset(tree) + utf16_len(found.action.id()) + at - 1,
                    format!("Ktlint rule with id '{id}' is unknown or not loaded"),
                ),
            }
        }
        if !fix {
            return Ok(());
        }
        if let Some(anchor) = anchor {
            insert_suppression(tree, anchor, &valid, to_file)?;
        }
        if block
            && let Some(next) = tree
                .next_leaf(node)
                .filter(|leaf| tree.is_white_space_with_newline(*leaf))
        {
            tree.remove(next);
        } else if !(self.careful && remove_space_before_comment(tree, node)) {
            remove_preceding_white_space(tree, node);
        }
        remove_directive(tree, node, self.careful);
        Ok(())
    }
}

impl Rule for KtlintSuppressionRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[STRING_TEMPLATE, EOL_COMMENT, BLOCK_COMMENT])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.careful = config.careful;
        self.only.clone_from(&config.only);
        self.bounds = None;
        self.kept.clear();
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) == STRING_TEMPLATE {
            self.visit_annotation(tree, node, emitter);
            return Ok(());
        }
        let Some(found) = directive(tree, node) else {
            return Ok(());
        };
        let message = match found.action {
            Action::Enable => {
                "Directive 'ktlint-enable' is obsolete after migrating to suppress annotations"
            }
            Action::Disable
                if tree.kind(node) == EOL_COMMENT
                    && tree.is_white_space_with_newline(tree.prev_leaf(node)) =>
            {
                "Directive 'ktlint-disable' in EOL comment is ignored as it is not preceded by a code element"
            }
            Action::Disable => return self.visit_disable(tree, &found, emitter),
        };
        if found.action == Action::Enable && self.kept.contains(&found.rules) {
            emitter.report(found.offset(tree), message);
        } else if emitter.emit(found.offset(tree), message) {
            if !(self.careful && remove_space_before_comment(tree, node)) {
                remove_preceding_white_space(tree, node);
            }
            remove_directive(tree, node, self.careful);
        }
        Ok(())
    }
}

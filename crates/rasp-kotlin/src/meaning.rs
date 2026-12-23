use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

use crate::kind::{
    ANNOTATED_EXPRESSION, ANNOTATION, ANNOTATION_ENTRY, ANNOTATION_TARGET, BLOCK, BY_KEYWORD,
    CALL_EXPRESSION, CLASS_BODY, CLOSING_QUOTE, COLON, COMMA, COMMENTS, CONSTRUCTOR_CALLEE, DOT,
    DOT_QUALIFIED_EXPRESSION, EOL_COMMENT, EQ, EXPECT_KEYWORD, FILE, FILE_ANNOTATION_LIST,
    FOR_KEYWORD, FUN, FUNCTION_LITERAL, IDENTIFIER, IMPORT_ALIAS, IMPORT_DIRECTIVE, IMPORT_LIST,
    LABEL, LABEL_QUALIFIER, LABELED_EXPRESSION, LAMBDA_ARGUMENT, LBRACE,
    LITERAL_STRING_TEMPLATE_ENTRY, LONG_STRING_TEMPLATE_ENTRY, LONG_TEMPLATE_ENTRY_END,
    LONG_TEMPLATE_ENTRY_START, LPAR, MODIFIER_LIST, OPEN_QUOTE, OPERATION_REFERENCE,
    PACKAGE_DIRECTIVE, PERCEQ, PRIMARY_CONSTRUCTOR, RBRACE, REFERENCE_EXPRESSION, RETURN,
    RETURN_KEYWORD, RPAR, SCRIPT, SECONDARY_CONSTRUCTOR, SEMICOLON, SHORT_STRING_TEMPLATE_ENTRY,
    SHORT_TEMPLATE_ENTRY_START, STRING_TEMPLATE, SUPER_EXPRESSION, SUPER_TYPE_CALL_ENTRY,
    SUPER_TYPE_LIST, THROW, TYPE_PARAMETER, TYPE_PROJECTION, TYPE_REFERENCE, VALUE_ARGUMENT,
    VALUE_ARGUMENT_LIST, VALUE_PARAMETER, WHITE_SPACE,
};
use crate::rules::ktlint_suppression::is_plain_directive;
use crate::tree::{Node, Tree};

#[derive(Default)]
struct Meaning {
    code: Vec<u64>,
    imports: Vec<String>,
    comments: Vec<String>,
    suppressions: Vec<String>,
    ktlint_rules: BTreeSet<String>,
    has_own_to_string: bool,
}

fn hash(value: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

fn is_code(tree: &Tree, node: Node) -> bool {
    !tree.is_white_space(node) && !COMMENTS.contains(tree.kind(node))
}

fn only_child(tree: &Tree, node: Node) -> Option<Node> {
    let mut children = tree.children(node).filter(|child| {
        is_code(tree, *child) && !matches!(tree.kind(*child), LBRACE | RBRACE | SEMICOLON)
    });
    children.next().filter(|_| children.next().is_none())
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
        .any(|parent| tree.has_modifier(parent, EXPECT_KEYWORD))
}

fn is_suppress(tree: &Tree, entry: Node) -> bool {
    tree.find_child(entry, CONSTRUCTOR_CALLEE)
        .is_some_and(|name| {
            matches!(
                &*tree.text(name),
                "Suppress" | "SuppressWarnings" | "kotlin.Suppress"
            )
        })
}

fn protects_the_next_element(tree: &Tree, comment: Node) -> bool {
    tree.is_kind(tree.prev_code_sibling(comment), COMMA)
        && tree.next_code_sibling(comment).is_some_and(|next| {
            matches!(
                tree.kind(next),
                VALUE_ARGUMENT | VALUE_PARAMETER | TYPE_PARAMETER | TYPE_PROJECTION
            )
        })
}

fn comment_text(tree: &Tree, node: Node) -> String {
    let text = tree.text(node);
    let content: String = match (tree.kind(node), text.strip_prefix("//")) {
        (EOL_COMMENT, Some(content)) => content.to_owned(),
        _ => text
            .strip_prefix("/*")
            .and_then(|text| text.strip_suffix("*/").or(Some(text)))
            .unwrap_or(&text)
            .lines()
            .enumerate()
            .map(|(at, line)| {
                let line = if at == 0 { line } else { line.trim_start() };
                line.strip_prefix('*').unwrap_or(line)
            })
            .collect(),
    };
    content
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

fn trimmed(text: &str, call: &str) -> Option<String> {
    let is_indent = without_white_space(call) == "trimIndent()";
    let lines: Vec<&str> = text.split('\n').collect();
    let last = lines.len().saturating_sub(1);
    let has_value = text.contains('\0');
    let indent = lines
        .iter()
        .filter(|_| !has_value)
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.chars().take_while(|char| char.is_whitespace()).count())
        .min()
        .unwrap_or(0);
    let margin = if is_indent { None } else { Some(margin(call)?) };
    let mut out = Vec::new();
    for (at, line) in lines.into_iter().enumerate() {
        if (at == 0 || at == last) && line.trim().is_empty() {
            continue;
        }
        out.push(match margin {
            None => line.chars().skip(indent).collect(),
            Some(prefix) => line
                .trim_start()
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

fn defines_to_string(tree: &Tree) -> bool {
    tree.descendants(tree.root())
        .any(|node| match tree.kind(node) {
            IMPORT_DIRECTIVE => import_names(tree, node).0.as_deref() == Some("toString"),
            FUN => {
                tree.has_child(node, DOT)
                    && tree
                        .find_child(node, IDENTIFIER)
                        .is_some_and(|name| tree.leaf_text(name).trim_matches('`') == "toString")
            }
            _ => false,
        })
}

struct Redundant {
    value: Node,
    is_body: bool,
}

fn redundant_return(tree: &Tree, node: Node) -> Option<Redundant> {
    let block = tree
        .parent(node)
        .filter(|block| tree.kind(*block) == BLOCK)?;
    let owner = tree.parent(block)?;
    let qualifier = tree.find_child(node, LABEL_QUALIFIER);
    let last = tree
        .children(block)
        .filter(|child| is_code(tree, *child) && !matches!(tree.kind(*child), RBRACE | SEMICOLON))
        .last()
        == Some(node);
    let is_body = tree.kind(owner) == FUN;
    let redundant = match (tree.kind(owner), qualifier) {
        (FUN, None) => only_child(tree, block) == Some(node),
        (FUNCTION_LITERAL, Some(qualifier)) => {
            let name = label(tree, qualifier);
            last && name.is_some() && name == lambda_label(tree, owner)
        }
        _ => false,
    };
    let value = returned(tree, node).filter(|_| redundant)?;
    Some(Redundant { value, is_body })
}

impl Meaning {
    fn sorted(&mut self, tree: &Tree, node: Node) {
        let mut parts = Vec::new();
        for child in tree.children(node) {
            let start = self.code.len();
            self.visit(tree, child);
            if self.code.len() > start {
                parts.push(hash(self.code.drain(start..).collect::<Vec<_>>()));
            }
        }
        parts.sort_unstable();
        self.code.extend(parts);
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
        let trimmed = tree
            .parent(node)
            .filter(|parent| tree.kind(*parent) == DOT_QUALIFIED_EXPRESSION)
            .and_then(|parent| tree.last(parent))
            .and_then(|call| trimmed(&literal, &tree.text(call)));
        self.code.push(hash(trimmed.unwrap_or(literal)));
    }

    fn template(&mut self, tree: &Tree, node: Node) {
        self.code.push(hash("template"));
        for child in tree.children(node) {
            let kind = tree.kind(child);
            if matches!(
                kind,
                LONG_TEMPLATE_ENTRY_START | LONG_TEMPLATE_ENTRY_END | SHORT_TEMPLATE_ENTRY_START
            ) {
                continue;
            }
            let converted = !self.has_own_to_string
                && kind == DOT_QUALIFIED_EXPRESSION
                && !tree
                    .descendants(child)
                    .any(|part| COMMENTS.contains(tree.kind(part)))
                && tree
                    .last(child)
                    .is_some_and(|call| without_white_space(&tree.text(call)) == "toString()");
            let receiver = tree
                .first(child)
                .filter(|receiver| converted && tree.kind(*receiver) != SUPER_EXPRESSION);
            match receiver {
                Some(receiver) => self.visit(tree, receiver),
                None => self.visit(tree, child),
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
                            || !returns_a_value(tree, node),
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

    fn suppressed(&mut self, tree: &Tree, node: Node) -> Option<Vec<String>> {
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
                    self.ktlint_rules.insert(rule_name(id));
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
        let Some(others) = self.suppressed(tree, node) else {
            self.composite(tree, node);
            return;
        };
        if !others.is_empty() {
            let target = tree
                .find_child(node, ANNOTATION_TARGET)
                .map(|target| tree.text(target));
            self.code.push(hash(("Suppress", target, others)));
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
            self.suppressions.push(format!("{entries} times"));
        }
    }

    fn annotated(&mut self, tree: &Tree, node: Node) {
        self.count_suppress(tree, node);
        for child in tree.children(node) {
            if tree.kind(child) != ANNOTATION_ENTRY {
                self.visit(tree, child);
                continue;
            }
            match self.suppressed(tree, child) {
                None => self.visit(tree, child),
                Some(others) if others.is_empty() => {}
                Some(others) => self.suppressions.push(others.join(",")),
            }
        }
    }

    fn super_types(&mut self, tree: &Tree, node: Node) {
        self.code.push(hash("SUPER_TYPE_LIST"));
        let is_call = |child: &Node| tree.kind(*child) == SUPER_TYPE_CALL_ENTRY;
        for child in tree.children(node).filter(is_call) {
            self.visit(tree, child);
        }
        for child in tree.children(node).filter(|child| !is_call(child)) {
            self.visit(tree, child);
        }
        self.code.push(0);
    }

    fn comment(&mut self, tree: &Tree, node: Node) {
        let text = comment_text(tree, node);
        if !is_plain_directive(&text) {
            self.comments.push(without_white_space(&text));
            return;
        }
        let is_ignored = tree.kind(node) == EOL_COMMENT
            && tree.is_white_space_with_newline(tree.prev_leaf(node));
        let Some(rules) = text.trim().strip_prefix("ktlint-disable") else {
            return;
        };
        if is_ignored {
            return;
        }
        if protects_the_next_element(tree, node) {
            self.suppressions.push("directive after a comma".to_owned());
        }
        if rules.trim().is_empty() {
            self.ktlint_rules.insert(rule_name("ktlint"));
        }
        self.ktlint_rules
            .extend(rules.split_whitespace().map(rule_name));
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

    fn visit(&mut self, tree: &Tree, node: Node) {
        match tree.kind(node) {
            WHITE_SPACE | COMMA | SEMICOLON | LBRACE | RBRACE => {}
            kind if COMMENTS.contains(kind) => self.comment(tree, node),
            BLOCK | FILE | SCRIPT => self.children(tree, node),
            ANNOTATED_EXPRESSION => self.annotated(tree, node),
            SUPER_TYPE_LIST => self.super_types(tree, node),
            CLASS_BODY if is_empty_body(tree, node) => self.children(tree, node),
            VALUE_ARGUMENT_LIST if is_redundant_list(tree, node) => {}
            PRIMARY_CONSTRUCTOR if is_default_constructor(tree, node) => {}
            MODIFIER_LIST | FILE_ANNOTATION_LIST => {
                self.count_suppress(tree, node);
                self.sorted(tree, node);
            }
            ANNOTATION => self.sorted(tree, node),
            ANNOTATION_ENTRY => self.annotation(tree, node),
            IMPORT_LIST => self.children(tree, node),
            IMPORT_DIRECTIVE => self.import(tree, node),
            STRING_TEMPLATE => self.string(tree, node),
            LONG_STRING_TEMPLATE_ENTRY | SHORT_STRING_TEMPLATE_ENTRY => self.template(tree, node),
            RETURN => match redundant_return(tree, node) {
                Some(Redundant { value, is_body }) => {
                    if is_body {
                        self.expression_body(tree, value);
                    }
                    self.visit(tree, value);
                }
                None => self.composite(tree, node),
            },
            FUN => {
                self.code.push(hash("FUN"));
                self.function(tree, node);
                self.code.push(0);
            }
            kind if tree.is_leaf_element(node) => {
                self.code.push(hash((kind.name(), tree.leaf_text(node))));
            }
            _ if tree.is_empty(node) => {}
            _ => self.composite(tree, node),
        }
    }

    fn import(&mut self, tree: &Tree, node: Node) {
        self.imports.push(import_text(tree, node));
        for comment in tree
            .descendants(node)
            .filter(|child| COMMENTS.contains(tree.kind(*child)))
        {
            self.comment(tree, comment);
        }
    }

    fn of(tree: &Tree) -> Self {
        let mut meaning = Self {
            has_own_to_string: defines_to_string(tree),
            ..Self::default()
        };
        meaning.visit(tree, tree.root());
        meaning.imports.sort_unstable();
        meaning.imports.dedup();
        meaning.comments.sort_unstable();
        meaning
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
        text.push_str(tree.leaf_text(leaf));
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

fn uses(tree: &Tree) -> Uses<'_> {
    let plain = |leaf: Node| tree.leaf_text(leaf).trim_matches('`');
    let mut uses = Uses::new();
    for leaf in tree
        .descendants(tree.root())
        .filter(|node| tree.is_leaf_element(*node))
    {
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
                ) && tree.find_parent(leaf, IMPORT_LIST).is_none()
                    && tree.find_parent(leaf, PACKAGE_DIRECTIVE).is_none() =>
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
    uses
}

fn drops_used_import(before: &Tree, kept: &[String]) -> bool {
    let uses = uses(before);
    before
        .descendants(before.root())
        .filter(|node| before.kind(*node) == IMPORT_DIRECTIVE)
        .filter(|node| kept.binary_search(&import_text(before, *node)).is_err())
        .any(|node| match import_names(before, node) {
            (Some(name), owner) => uses.get(name.as_str()).is_some_and(|owners| {
                owners
                    .iter()
                    .any(|used| used.is_none() || *used != owner.as_deref())
            }),
            (None, _) => true,
        })
}

pub fn difference(before_tree: &Tree, after: &Tree) -> Option<&'static str> {
    let before = Meaning::of(before_tree);
    let after = Meaning::of(after);
    let adds_import = || {
        let is_known = |import: &String| before.imports.binary_search(import).is_ok();
        !after.imports.iter().all(is_known)
    };
    if before.code != after.code {
        Some("change what the code in this file does")
    } else if before.comments != after.comments {
        Some("change the text of a comment in this file")
    } else if before.suppressions != after.suppressions
        || !before.ktlint_rules.is_subset(&after.ktlint_rules)
    {
        Some("change what this file suppresses")
    } else if before.imports != after.imports
        && (adds_import() || drops_used_import(before_tree, &after.imports))
    {
        Some("remove an import this file uses")
    } else {
        None
    }
}

use std::hash::{DefaultHasher, Hash, Hasher};

use crate::kind::{
    ANNOTATED_EXPRESSION, ANNOTATION, ANNOTATION_ENTRY, BLOCK, CLASS_BODY, CLOSING_QUOTE, COLON,
    COMMA, COMMENTS, DOT_QUALIFIED_EXPRESSION, EQ, EXPECT_KEYWORD, FILE, FILE_ANNOTATION_LIST, FUN,
    FUNCTION_LITERAL, IMPORT_DIRECTIVE, IMPORT_LIST, LABEL_QUALIFIER, LAMBDA_ARGUMENT, LBRACE,
    LITERAL_STRING_TEMPLATE_ENTRY, LONG_STRING_TEMPLATE_ENTRY, LONG_TEMPLATE_ENTRY_END,
    LONG_TEMPLATE_ENTRY_START, LPAR, MODIFIER_LIST, OPEN_QUOTE, PRIMARY_CONSTRUCTOR, RBRACE,
    RETURN, RETURN_KEYWORD, RPAR, SCRIPT, SECONDARY_CONSTRUCTOR, SEMICOLON,
    SHORT_STRING_TEMPLATE_ENTRY, SHORT_TEMPLATE_ENTRY_START, STRING_TEMPLATE,
    SUPER_TYPE_CALL_ENTRY, SUPER_TYPE_LIST, TYPE_REFERENCE, VALUE_ARGUMENT, VALUE_ARGUMENT_LIST,
    WHITE_SPACE,
};
use crate::tree::{Node, Tree};

#[derive(Default)]
struct Meaning {
    code: Vec<u64>,
    imports: Vec<String>,
    comments: Vec<String>,
    suppressions: Vec<String>,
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

fn returned(tree: &Tree, node: Node) -> Option<Node> {
    tree.children(node)
        .filter(|child| is_code(tree, *child))
        .last()
        .filter(|child| !matches!(tree.kind(*child), RETURN_KEYWORD | LABEL_QUALIFIER))
}

fn redundant_return(tree: &Tree, node: Node) -> Option<Node> {
    let block = tree
        .parent(node)
        .filter(|block| tree.kind(*block) == BLOCK)?;
    let owner = tree.parent(block)?;
    let labelled = tree.has_child(node, LABEL_QUALIFIER);
    let last = tree
        .children(block)
        .filter(|child| is_code(tree, *child) && !matches!(tree.kind(*child), RBRACE | SEMICOLON))
        .last()
        == Some(node);
    let redundant = match tree.kind(owner) {
        FUN => !labelled && only_child(tree, block) == Some(node),
        FUNCTION_LITERAL => labelled && last,
        _ => false,
    };
    redundant.then(|| returned(tree, node)).flatten()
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
        let trimmed = tree
            .parent(node)
            .filter(|parent| tree.kind(*parent) == DOT_QUALIFIED_EXPRESSION)
            .and_then(|parent| tree.last(parent))
            .is_some_and(|call| {
                let text = tree.text(call);
                text == "trimIndent()" || text.starts_with("trimMargin(")
            });
        let mut literal = String::new();
        for child in tree.children(node) {
            match tree.kind(child) {
                OPEN_QUOTE | CLOSING_QUOTE => {}
                LITERAL_STRING_TEMPLATE_ENTRY if trimmed => {
                    literal.extend(tree.text(child).split_whitespace());
                }
                LITERAL_STRING_TEMPLATE_ENTRY => tree.write_text(child, &mut literal),
                _ => {
                    self.code.push(hash(std::mem::take(&mut literal)));
                    self.visit(tree, child);
                }
            }
        }
        self.code.push(hash(literal));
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
            let converted = kind == DOT_QUALIFIED_EXPRESSION
                && tree
                    .last(child)
                    .is_some_and(|call| tree.text(call) == "toString()");
            match tree.first(child).filter(|_| converted) {
                Some(receiver) => self.visit(tree, receiver),
                None => self.visit(tree, child),
            }
        }
    }

    fn function(&mut self, tree: &Tree, node: Node) {
        let mut skip = None;
        for child in tree.children(node) {
            let kind = tree.kind(child);
            let unit = |node: Node| tree.kind(node) == TYPE_REFERENCE && tree.text(node) == "Unit";
            if kind == COLON {
                skip = tree.next_code_sibling(child).filter(|next| unit(*next));
                if skip.is_some() {
                    continue;
                }
            }
            if Some(child) != skip && kind != EQ {
                self.visit(tree, child);
            }
        }
    }

    fn annotation(&mut self, tree: &Tree, node: Node) {
        let arguments = tree
            .find_child(node, VALUE_ARGUMENT_LIST)
            .into_iter()
            .flat_map(|list| tree.children(list))
            .filter(|child| tree.kind(*child) == VALUE_ARGUMENT);
        let mut others = Vec::new();
        let mut ktlint = false;
        for argument in arguments {
            let text = tree.text(argument);
            if text.starts_with("\"ktlint") {
                ktlint = true;
            } else {
                others.push(text.into_owned());
            }
        }
        if !ktlint {
            self.composite(tree, node);
        } else if !others.is_empty() {
            others.sort_unstable();
            self.code.push(hash(others));
        }
    }

    fn annotated(&mut self, tree: &Tree, node: Node) {
        for child in tree.children(node) {
            let text = tree.text(child);
            if tree.kind(child) == ANNOTATION_ENTRY && text.starts_with("@Suppress(") {
                self.suppressions
                    .push(text.replace(|c: char| c.is_whitespace() || c == ',', ""));
            } else {
                self.visit(tree, child);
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
        let text: String = tree
            .text(node)
            .chars()
            .filter(|character| !character.is_whitespace() && !matches!(character, '*' | '/'))
            .collect();
        if !text.is_empty() && !text.starts_with("ktlint-") {
            self.comments.push(text);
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
            MODIFIER_LIST | FILE_ANNOTATION_LIST | ANNOTATION => self.sorted(tree, node),
            ANNOTATION_ENTRY => self.annotation(tree, node),
            IMPORT_LIST => self.children(tree, node),
            IMPORT_DIRECTIVE => self.import(tree, node),
            STRING_TEMPLATE => self.string(tree, node),
            LONG_STRING_TEMPLATE_ENTRY | SHORT_STRING_TEMPLATE_ENTRY => self.template(tree, node),
            RETURN => match redundant_return(tree, node) {
                Some(value) => self.visit(tree, value),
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
        self.imports.push(text);
    }

    fn of(tree: &Tree) -> Self {
        let mut meaning = Self::default();
        meaning.visit(tree, tree.root());
        meaning.imports.sort_unstable();
        meaning.imports.dedup();
        meaning.comments.sort_unstable();
        meaning
    }
}

fn is_empty_body(tree: &Tree, node: Node) -> bool {
    tree.children(node)
        .all(|child| !is_code(tree, child) || matches!(tree.kind(child), LBRACE | RBRACE))
}

fn is_default_constructor(tree: &Tree, node: Node) -> bool {
    let empty = tree
        .descendants(node)
        .filter(|child| tree.is_leaf(*child) && !tree.is_white_space(*child))
        .all(|child| matches!(tree.kind(child), LPAR | RPAR));
    empty
        && tree.parent(node).is_some_and(|class| {
            !tree.has_modifier(class, EXPECT_KEYWORD)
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

pub fn same(before: &Tree, after: &Tree) -> bool {
    let before = Meaning::of(before);
    let after = Meaning::of(after);
    before.code == after.code
        && before.comments == after.comments
        && before.suppressions == after.suppressions
        && after
            .imports
            .iter()
            .all(|import| before.imports.binary_search(import).is_ok())
}

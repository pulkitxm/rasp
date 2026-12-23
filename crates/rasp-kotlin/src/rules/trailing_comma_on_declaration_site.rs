use crate::config::{Config, Defaults, IndentConfig, IndentStyle};
use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{
    ARROW, CLASS, CLASS_BODY, COMMA, DESTRUCTURING_DECLARATION, DESTRUCTURING_DECLARATION_ENTRY,
    ELSE_KEYWORD, ENUM_ENTRY, ENUM_KEYWORD, FUNCTION_LITERAL, GT, Kind, KindSet, LBRACKET, LPAR,
    RBRACE, RBRACKET, RPAR, SEMICOLON, TYPE_PARAMETER_LIST, VALUE_PARAMETER, VALUE_PARAMETER_LIST,
    WHEN_ENTRY, WHEN_ENTRY_GUARD,
};
use crate::tree::{Node, Tree};

use super::wrapping::{parent_indent, sibling_indent};

const ALLOWED: Defaults<bool> = Defaults {
    invalid: true,
    official: true,
    intellij: true,
    android: false,
};

pub struct TrailingCommaOnDeclarationSiteRule {
    allowed: bool,
    indent: IndentConfig,
}

impl Default for TrailingCommaOnDeclarationSiteRule {
    fn default() -> Self {
        Self {
            allowed: true,
            indent: IndentConfig::new(IndentStyle::Space, 4),
        }
    }
}

fn last_child(tree: &Tree, node: Node, kind: Kind) -> Option<Node> {
    let mut child = tree.last(node);
    while let Some(current) = child {
        if tree.kind(current) == kind {
            return Some(current);
        }
        child = tree.prev(current);
    }
    None
}

fn destructuring_start(tree: &Tree, declaration: Node) -> Flow<Node> {
    tree.find_child(declaration, DESTRUCTURING_DECLARATION_ENTRY)
        .and_then(|entry| tree.prev_code_sibling(entry))
        .filter(|start| tree.is_any_kind(*start, &[LPAR, LBRACKET]))
        .or_crash()
}

fn destructuring_end(tree: &Tree, declaration: Node) -> Flow<Node> {
    last_child(tree, declaration, DESTRUCTURING_DECLARATION_ENTRY)
        .and_then(|entry| {
            tree.siblings(entry)
                .find(|sibling| tree.is_code(*sibling) && tree.kind(*sibling) != COMMA)
        })
        .filter(|end| tree.is_any_kind(*end, &[RPAR, RBRACKET]))
        .or_crash()
}

fn is_multiline(tree: &Tree, node: Node) -> Flow<bool> {
    if let Some(parent) = tree
        .parent(node)
        .filter(|parent| tree.kind(*parent) == FUNCTION_LITERAL)
    {
        return is_multiline(tree, parent);
    }
    let (from, to) = match tree.kind(node) {
        FUNCTION_LITERAL => (
            tree.find_child(node, VALUE_PARAMETER_LIST).or_crash()?,
            tree.find_child(node, ARROW).or_crash()?,
        ),
        WHEN_ENTRY => (
            tree.first(node).or_crash()?,
            tree.find_child(node, ARROW).or_crash()?,
        ),
        DESTRUCTURING_DECLARATION => (
            destructuring_start(tree, node)?,
            destructuring_end(tree, node)?,
        ),
        VALUE_PARAMETER_LIST if !tree.has_child(node, VALUE_PARAMETER) => return Ok(false),
        _ => return Ok(tree.text_contains(node, '\n')),
    };
    Ok(tree.has_newline_in_closed_range(from, to))
}

fn are_last_entries_on_same_line(tree: &Tree, body: Node) -> bool {
    let Some(last) = last_child(tree, body, ENUM_ENTRY) else {
        return false;
    };
    tree.siblings_before(last)
        .find(|sibling| tree.kind(*sibling) == ENUM_ENTRY)
        .is_some_and(|previous| tree.no_newline_in_closed_range(previous, last))
}

fn node_after_last_entry(tree: &Tree, body: Node) -> Option<Node> {
    let entry = last_child(tree, body, ENUM_ENTRY)?;
    let mut semicolons = tree
        .children(entry)
        .filter(|child| tree.kind(*child) == SEMICOLON);
    let semicolon = semicolons.next();
    if semicolons.next().is_none() && semicolon.is_some() {
        return semicolon;
    }
    tree.last(body)
}

fn leaf_before_arrow(tree: &Tree, node: Node) -> Option<Node> {
    if !tree.is_any_kind(node, &[WHEN_ENTRY, FUNCTION_LITERAL]) {
        return None;
    }
    tree.find_child(node, ARROW)
        .and_then(|arrow| tree.prev_leaf(arrow))
}

fn check_newline_before_arrow(
    tree: &mut Tree,
    comma: Node,
    end: Node,
    emitter: &mut Emitter,
) -> Flow {
    let entry = tree.parent(end).or_crash()?;
    if tree.kind(entry) != WHEN_ENTRY {
        return Ok(());
    }
    let Some(last) = leaf_before_arrow(tree, entry) else {
        return Ok(());
    };
    if tree.is_white_space_with_newline(last) {
        return Ok(());
    }
    let message = format!(
        "Expected a newline between the trailing comma and  '{}'",
        tree.leaf_text(end)
    );
    if emitter.emit(tree.start(comma), message) {
        let indent = tree.indent(entry);
        tree.upsert_white_space_after(last, &indent);
    }
    Ok(())
}

impl TrailingCommaOnDeclarationSiteRule {
    fn check(&self, tree: &mut Tree, node: Node, end: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) == WHEN_ENTRY && tree.has_child(node, WHEN_ENTRY_GUARD) {
            return Ok(());
        }
        let comma = tree
            .prev_code_leaf(end)
            .filter(|leaf| tree.kind(*leaf) == COMMA);
        let is_multiline = is_multiline(tree, node)?;
        match comma {
            Some(comma) if is_multiline && self.allowed => {
                check_newline_before_arrow(tree, comma, end, emitter)
            }
            Some(comma) => {
                let message = format!(
                    "Unnecessary trailing comma before '{}'",
                    tree.leaf_text(end)
                );
                if emitter.emit(tree.start(comma), message) {
                    tree.remove(comma);
                }
                Ok(())
            }
            None if is_multiline && self.allowed => self.add_comma(tree, node, end, emitter),
            None => Ok(()),
        }
    }

    fn add_comma(&self, tree: &mut Tree, node: Node, end: Node, emitter: &mut Emitter) -> Flow {
        let unwrapped =
            leaf_before_arrow(tree, node).filter(|leaf| !tree.is_white_space_with_newline(*leaf));
        let previous = tree.prev_code_leaf(end).or_crash()?;
        let newline = if unwrapped.is_some() {
            " and newline"
        } else {
            ""
        };
        let message = format!(
            "Missing trailing comma{newline} before '{}'",
            tree.leaf_text(end)
        );
        if emitter.emit(tree.end(previous), message) {
            if let Some(leaf) = unwrapped {
                self.add_newline(tree, end, leaf)?;
            }
            self.insert_comma(tree, end)?;
        }
        Ok(())
    }

    fn add_newline(&self, tree: &mut Tree, end: Node, leaf: Node) -> Flow {
        let parent = tree.parent(end).or_crash()?;
        if tree.is_white_space(leaf) {
            let indent = if tree.kind(parent) == FUNCTION_LITERAL {
                sibling_indent(tree, end, &self.indent)?
            } else {
                parent_indent(tree, end)?
            };
            tree.replace_text_with(leaf, &indent);
        } else if let Some(before) = tree
            .prev_code_leaf(end)
            .and_then(|code| tree.next_leaf(code))
        {
            let indent = sibling_indent(tree, parent, &self.indent)?;
            let space = tree.new_white_space(&indent);
            tree.insert_before(before, space);
        }
        Ok(())
    }

    fn insert_comma(&self, tree: &mut Tree, end: Node) -> Flow {
        if let Some(entry) = tree
            .parent(end)
            .filter(|parent| tree.kind(*parent) == ENUM_ENTRY)
        {
            let comma = tree.new_leaf(COMMA, ",");
            tree.insert_before(end, comma);
            let indent = sibling_indent(tree, entry, &self.indent)?;
            let space = tree.new_white_space(&indent);
            tree.append(entry, space);
            let semicolon = tree.new_leaf(SEMICOLON, ";");
            tree.append(entry, semicolon);
            tree.remove(end);
        } else if let Some(before) = tree
            .prev_code_leaf(end)
            .and_then(|code| tree.next_leaf(code))
        {
            let comma = tree.new_leaf(COMMA, ",");
            tree.insert_before(before, comma);
        }
        Ok(())
    }

    fn check_enum(&self, tree: &mut Tree, class: Node, emitter: &mut Emitter) -> Flow {
        if !tree.has_modifier(class, ENUM_KEYWORD) {
            return Ok(());
        }
        let Some(body) = tree.find_child(class, CLASS_BODY) else {
            return Ok(());
        };
        let Some(end) = node_after_last_entry(tree, body) else {
            return Ok(());
        };
        let removes_before_rbrace = !self.allowed && tree.kind(end) == RBRACE;
        if removes_before_rbrace || !are_last_entries_on_same_line(tree, body) {
            self.check(tree, class, end, emitter)?;
        }
        Ok(())
    }
}

fn is_when_entry_with_conditions(tree: &Tree, entry: Node) -> bool {
    let is_else = tree.has_child(entry, ELSE_KEYWORD) && !tree.has_child(entry, WHEN_ENTRY_GUARD);
    !is_else
        && tree
            .parent(entry)
            .is_some_and(|when| tree.has_child(when, LPAR))
}

impl Rule for TrailingCommaOnDeclarationSiteRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[
            CLASS,
            DESTRUCTURING_DECLARATION,
            FUNCTION_LITERAL,
            VALUE_PARAMETER_LIST,
            TYPE_PARAMETER_LIST,
            WHEN_ENTRY,
        ])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.allowed = config.boolean("ij_kotlin_allow_trailing_comma", &ALLOWED);
        self.indent = config.indent_config();
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        let end = match tree.kind(node) {
            CLASS => return self.check_enum(tree, node, emitter),
            DESTRUCTURING_DECLARATION => Some(destructuring_end(tree, node)?),
            FUNCTION_LITERAL => last_child(tree, node, ARROW),
            VALUE_PARAMETER_LIST if !tree.is_kind(tree.parent(node), FUNCTION_LITERAL) => {
                last_child(tree, node, RPAR)
            }
            TYPE_PARAMETER_LIST => Some(tree.find_child(node, GT).or_crash()?),
            WHEN_ENTRY if is_when_entry_with_conditions(tree, node) => {
                Some(tree.find_child(node, ARROW).or_crash()?)
            }
            _ => None,
        };
        match end {
            Some(end) => self.check(tree, node, end, emitter),
            None => Ok(()),
        }
    }
}

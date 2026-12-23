use std::collections::HashSet;

use crate::attachment::is_import_near_comment;
use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{
    BY_KEYWORD, CALL_EXPRESSION, DOT, DOT_QUALIFIED_EXPRESSION, FILE, IDENTIFIER, IMPORT_DIRECTIVE,
    KDOC_MARKDOWN_LINK, KT_EXPRESSION, KindSet, OPERATION_REFERENCE, PACKAGE_DIRECTIVE,
    REFERENCE_EXPRESSION,
};
use crate::tree::{Node, Tree};

use super::import_ordering::{ImportPath, qualified_name};
use super::kdoc_delimiter::is_space;

const MESSAGE: &str = "Unused import";
const OPERATORS: &[&str] = &[
    "unaryPlus",
    "unaryMinus",
    "not",
    "inc",
    "dec",
    "plus",
    "minus",
    "times",
    "div",
    "rem",
    "mod",
    "rangeTo",
    "rangeUntil",
    "contains",
    "get",
    "set",
    "invoke",
    "assign",
    "plusAssign",
    "minusAssign",
    "timesAssign",
    "divAssign",
    "modAssign",
    "equals",
    "compareTo",
    "iterator",
    "getValue",
    "setValue",
];

struct Import {
    node: Node,
    path: ImportPath,
    name: String,
}

#[derive(Default)]
pub struct NoUnusedImportsRule {
    direct_references: HashSet<String>,
    qualified_references: HashSet<String>,
    parent_expressions: Vec<String>,
    imports: Vec<Import>,
    duplicates: Vec<Node>,
    package: String,
    has_by_keyword: bool,
    careful: bool,
}

fn clean(name: &str) -> String {
    name.replace('`', "").trim_matches(is_space).to_owned()
}

fn ends_with_segment(path: &str, segment: &str) -> bool {
    path.strip_suffix(segment)
        .is_some_and(|rest| rest.ends_with('.'))
}

fn is_component(name: &str) -> bool {
    name.strip_prefix("component").is_some_and(|number| {
        !number.is_empty() && number.bytes().all(|digit| digit.is_ascii_digit())
    })
}

fn is_selector(tree: &Tree, node: Node) -> bool {
    let target = tree
        .parent(node)
        .filter(|parent| tree.kind(*parent) == CALL_EXPRESSION)
        .unwrap_or(node);
    let Some(qualified) = tree
        .parent(target)
        .filter(|parent| tree.kind(*parent) == DOT_QUALIFIED_EXPRESSION)
    else {
        return false;
    };
    tree.find_child(qualified, DOT)
        .and_then(|dot| {
            tree.siblings(dot)
                .find(|sibling| KT_EXPRESSION.contains(tree.kind(*sibling)))
        })
        .is_some_and(|selector| selector == target)
}

fn static_call(tree: &Tree, expression: Node) -> Option<String> {
    let first = tree.first_leaf_element(expression)?;
    if !tree
        .leaf_text(first)
        .starts_with(|c: char| c.is_ascii_uppercase())
    {
        return None;
    }
    let text = tree.text(expression);
    let (callee, arguments) = text.rsplit_once('(')?;
    (!arguments.contains('.')).then(|| callee.to_owned())
}

fn merge_white_space(tree: &mut Tree, left: Node, right: Node, force: bool) {
    let blank_lines = |node: Node| tree.leaf_text(node).matches('\n').count();
    let (before, after) = (blank_lines(left), blank_lines(right));
    if before < after {
        tree.remove(left);
        return;
    }
    if force && after == 0 && before == 0 {
        let text = format!("{}{}", tree.leaf_text(left), tree.leaf_text(right));
        tree.replace_text_with(left, &text);
    }
    tree.remove(right);
}

fn trimmed_len(text: &str) -> usize {
    text.trim_matches(|c| c <= ' ').len()
}

fn covers_trimmed_text(tree: &Tree, parent: Node, child: Node) -> bool {
    trimmed_len(&tree.text(parent)) == trimmed_len(&tree.text(child))
}

fn requires_reformat(tree: &Tree, node: Node) -> bool {
    let mut child = node;
    while let Some(parent) = tree.parent(child) {
        if tree.start(parent) != tree.start(child) {
            return true;
        }
        if !covers_trimmed_text(tree, parent, child) {
            return false;
        }
        child = parent;
    }
    true
}

fn delete_directive(tree: &mut Tree, directive: Node) {
    let Some(list) = tree.parent(directive) else {
        return;
    };
    let left = tree.leaves_before(directive).next();
    let right = tree.leaves(directive).next();
    let removes_tail = tree.end(directive) == tree.end(list);
    let force = requires_reformat(tree, directive);
    tree.remove(directive);
    let (Some(left), Some(right)) = (left, right) else {
        return;
    };
    if !tree.is_white_space(left) {
        return;
    }
    if removes_tail && tree.next(left).is_none() {
        tree.remove(left);
    } else if tree.is_white_space(right) {
        merge_white_space(tree, left, right, force);
    }
}

fn remove_directive(tree: &mut Tree, directive: Node) {
    let is_first = tree.prev(directive).is_none();
    let is_last = tree.next(directive).is_none();
    let space = if is_last && !is_first {
        tree.prev(directive)
    } else {
        tree.next(directive)
    };
    if let Some(space) = space.filter(|space| tree.is_white_space_with_newline(*space)) {
        tree.remove(space);
    }
    tree.remove(directive);
}

fn remove_unused(tree: &mut Tree, directive: Node) {
    if let Some(next) = tree.next(directive) {
        if tree.is_white_space_with_newline(next) {
            tree.remove(next);
        }
    } else if tree.prev_leaf(directive).is_none() {
        let last = tree.last_child_leaf_or_self(directive);
        if let Some(space) = tree
            .next_leaf(last)
            .filter(|next| tree.is_white_space_with_newline(*next))
        {
            tree.remove(space);
        }
    }
    delete_directive(tree, directive);
}

impl NoUnusedImportsRule {
    fn is_imported_static_call(&self, call: &str) -> bool {
        self.imports
            .iter()
            .any(|import| ends_with_segment(&import.name, call))
    }

    fn collect_import(&mut self, tree: &Tree, node: Node) -> Flow {
        let path = ImportPath::of(tree, node).or_crash()?;
        if self
            .imports
            .iter()
            .any(|import| import.path.is_same_as(&path))
        {
            self.duplicates.push(node);
        } else {
            let name = clean(path.path());
            self.imports.push(Import { node, path, name });
        }
        Ok(())
    }

    fn collect_link(&mut self, tree: &Tree, node: Node) {
        let text = tree.text(node);
        let link = text
            .strip_prefix('[')
            .and_then(|link| link.strip_suffix(']'))
            .unwrap_or(&text);
        let link = clean(link);
        let first = link.split('.').next().unwrap_or_default();
        let last = link.rsplit('.').next().unwrap_or_default();
        self.direct_references.insert(first.to_owned());
        self.direct_references.insert(last.to_owned());
    }

    fn collect_reference(&mut self, tree: &Tree, node: Node) {
        if tree.find_parent(node, IMPORT_DIRECTIVE).is_some() {
            return;
        }
        let identifier = if tree.is_leaf_element(node) {
            Some(node)
        } else {
            tree.find_child(node, IDENTIFIER)
        };
        let Some(text) = identifier.map(|identifier| tree.leaf_text(identifier)) else {
            return;
        };
        if text.chars().all(is_space) {
            return;
        }
        let references = if is_selector(tree, node) {
            &mut self.qualified_references
        } else {
            &mut self.direct_references
        };
        if text.contains('`') {
            references.insert(clean(text));
        } else if !references.contains(text) {
            references.insert(text.to_owned());
        }
    }

    fn collect(&mut self, tree: &Tree, node: Node) -> Flow {
        match tree.kind(node) {
            PACKAGE_DIRECTIVE => self.package = qualified_name(tree, node).join("."),
            IMPORT_DIRECTIVE => self.collect_import(tree, node)?,
            DOT_QUALIFIED_EXPRESSION if !self.imports.is_empty() => {
                if let Some(call) = static_call(tree, node)
                    && self.is_imported_static_call(&call)
                    && !self.parent_expressions.contains(&call)
                {
                    self.parent_expressions.push(call);
                }
            }
            KDOC_MARKDOWN_LINK => self.collect_link(tree, node),
            REFERENCE_EXPRESSION | OPERATION_REFERENCE => self.collect_reference(tree, node),
            BY_KEYWORD => self.has_by_keyword = true,
            _ => {}
        }
        Ok(())
    }

    fn is_called_directly(&self, import: &Import) -> bool {
        import
            .name
            .match_indices('.')
            .filter_map(|(dot, _)| import.name.get(dot + 1..))
            .any(|name| self.direct_references.contains(name))
    }

    fn reports(&self, tree: &Tree, directive: Node, emitter: &mut Emitter) -> bool {
        emitter.hold(self.careful && is_import_near_comment(tree, directive));
        let fix = emitter.emit(tree.start(directive), MESSAGE);
        emitter.hold(false);
        fix
    }

    fn check_static_calls(&mut self, tree: &mut Tree, emitter: &mut Emitter) {
        for parent in std::mem::take(&mut self.parent_expressions) {
            let unused: Vec<Node> = self
                .imports
                .iter()
                .filter(|import| {
                    ends_with_segment(&import.name, &parent) && !self.is_called_directly(import)
                })
                .map(|import| import.node)
                .collect();
            for node in unused {
                if self.reports(tree, node, emitter) {
                    self.imports.retain(|import| import.node != node);
                    remove_directive(tree, node);
                }
            }
        }
    }

    fn is_from_same_package(&self, import: &Import) -> bool {
        if import.path.has_alias() {
            return false;
        }
        let name = if self.package.is_empty() {
            let mut rest = import.name.chars();
            rest.next().map(|_| rest.as_str())
        } else {
            import
                .name
                .strip_prefix(self.package.as_str())
                .and_then(|rest| rest.strip_prefix('.'))
        };
        name.is_some_and(|name| !name.contains('.'))
    }

    fn is_unused(&self, import: &Import) -> bool {
        let Some(name) = import.path.imported_name().map(clean) else {
            return false;
        };
        !self.direct_references.contains(&name)
            && !self.qualified_references.contains(&name)
            && !OPERATORS.contains(&name.as_str())
            && !is_component(&name)
            && !(self.has_by_keyword && import.name.ends_with(".provideDelegate"))
    }
}

impl Rule for NoUnusedImportsRule {
    fn before_first_node(&mut self, config: &Config) {
        self.careful = config.careful;
    }

    fn kinds_after(&self) -> KindSet {
        KindSet::new(&[FILE])
    }

    fn after_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != FILE {
            return Ok(());
        }
        self.direct_references.insert("*".to_owned());
        for descendant in tree.descendants(node) {
            self.collect(tree, descendant)?;
        }
        self.check_static_calls(tree, emitter);
        for import in &self.imports {
            if !self.is_from_same_package(import)
                && self.is_unused(import)
                && self.reports(tree, import.node, emitter)
            {
                remove_unused(tree, import.node);
            }
        }
        for duplicate in &self.duplicates {
            if self.reports(tree, *duplicate, emitter) {
                remove_directive(tree, *duplicate);
            }
        }
        Ok(())
    }
}

use std::collections::HashSet;

use crate::attachment::is_import_near_comment;
use crate::config::{CodeStyle, Config};
use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{
    DOT, DOT_QUALIFIED_EXPRESSION, IDENTIFIER, IMPORT_ALIAS, IMPORT_DIRECTIVE, IMPORT_LIST,
    KindSet, MUL, REFERENCE_EXPRESSION,
};
use crate::tree::{Node, Tree};

const IDEA_LAYOUT: &str = "*,java.**,javax.**,kotlin.**,^";
const ASCII_LAYOUT: &str = "*";
const BLANK_LINE: &str = "|";
const WILDCARD: &str = "*";
const ALIAS: &str = "^";
const IDEA_MESSAGE: &str = "Imports must be ordered in lexicographic order without any empty lines in-between with 'java', 'javax', 'kotlin' and aliases in the end";
const ASCII_MESSAGE: &str =
    "Imports must be ordered in lexicographic order without any empty lines in-between";
const CUSTOM_MESSAGE: &str =
    "Imports must be ordered according to the pattern specified in .editorconfig";
const KEYWORDS: &[&str] = &[
    "package",
    "as",
    "typealias",
    "class",
    "this",
    "super",
    "val",
    "var",
    "fun",
    "for",
    "null",
    "true",
    "false",
    "is",
    "in",
    "throw",
    "return",
    "break",
    "continue",
    "object",
    "if",
    "try",
    "else",
    "while",
    "do",
    "when",
    "interface",
    "typeof",
];

#[derive(Debug, Clone)]
pub(super) struct ImportPath {
    name: String,
    path: String,
    short_name: String,
    all_under: bool,
    alias: Option<String>,
}

fn unquote(name: &str) -> &str {
    name.strip_prefix('`')
        .and_then(|name| name.strip_suffix('`'))
        .unwrap_or(name)
}

fn needs_quotes(name: &str) -> bool {
    KEYWORDS.contains(&name)
        || name.chars().next().is_none_or(char::is_numeric)
        || name.chars().any(|character| {
            character.len_utf16() > 1 || !(character.is_alphanumeric() || character == '_')
        })
}

fn render(name: &str) -> String {
    if needs_quotes(name) {
        format!("`{name}`")
    } else {
        name.to_owned()
    }
}

pub(super) fn qualified_name(tree: &Tree, directive: Node) -> Vec<String> {
    let mut names = Vec::new();
    let mut current =
        tree.find_child_in(directive, &[REFERENCE_EXPRESSION, DOT_QUALIFIED_EXPRESSION]);
    while let Some(expression) = current {
        if tree.kind(expression) == REFERENCE_EXPRESSION {
            names.push(unquote(&tree.text(expression)).to_owned());
            break;
        }
        let dot = tree.find_child(expression, DOT);
        let selector = dot.and_then(|dot| {
            tree.siblings(dot)
                .find(|sibling| tree.kind(*sibling) == REFERENCE_EXPRESSION)
        });
        names.extend(selector.map(|selector| unquote(&tree.text(selector)).to_owned()));
        current = dot.and_then(|dot| {
            tree.siblings_before(dot).find(|sibling| {
                tree.is_any_kind(*sibling, &[REFERENCE_EXPRESSION, DOT_QUALIFIED_EXPRESSION])
            })
        });
    }
    names.reverse();
    names
}

impl ImportPath {
    pub(super) fn of(tree: &Tree, directive: Node) -> Option<Self> {
        let names = qualified_name(tree, directive);
        let short_name = names.last()?.clone();
        let all_under = tree.has_child(directive, MUL);
        let mut path = names
            .iter()
            .map(|name| render(name))
            .collect::<Vec<_>>()
            .join(".");
        if all_under {
            path.push_str(".*");
        }
        let alias = tree
            .find_child(directive, IMPORT_ALIAS)
            .and_then(|alias| tree.find_child(alias, IDENTIFIER))
            .map(|name| tree.leaf_text(name).to_owned());
        Some(Self {
            name: names.join("."),
            path,
            short_name,
            all_under,
            alias,
        })
    }

    pub(super) fn is_same_as(&self, other: &Self) -> bool {
        self.name == other.name && self.all_under == other.all_under && self.alias == other.alias
    }

    pub(super) fn path(&self) -> &str {
        &self.path
    }

    pub(super) const fn is_all_under(&self) -> bool {
        self.all_under
    }

    pub(super) const fn has_alias(&self) -> bool {
        self.alias.is_some()
    }

    pub(super) fn imported_name(&self) -> Option<&str> {
        (!self.all_under).then(|| self.alias.as_deref().unwrap_or(&self.short_name))
    }

    fn sort_key(&self) -> Vec<u16> {
        let mut key = self.path.replace('`', "");
        if let Some(alias) = &self.alias {
            key.push_str(" as ");
            key.push_str(&alias.replace('`', ""));
        }
        key.encode_utf16().collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PatternEntry {
    package: String,
    with_subpackages: bool,
    has_alias: bool,
}

impl PatternEntry {
    pub(super) fn new(package: &str, with_subpackages: bool, has_alias: bool) -> Self {
        Self {
            package: package.strip_suffix(".*").unwrap_or(package).to_owned(),
            with_subpackages,
            has_alias,
        }
    }

    fn is_special(&self, symbol: &str, has_alias: bool) -> bool {
        self.package == symbol && self.with_subpackages && self.has_alias == has_alias
    }

    fn is_all_other_imports(&self) -> bool {
        self.is_special(WILDCARD, false)
    }

    fn is_all_other_aliases(&self) -> bool {
        self.is_special(ALIAS, true)
    }

    fn is_blank_line(&self) -> bool {
        self.is_special(BLANK_LINE, false)
    }

    fn matches_package(&self, name: &str) -> bool {
        if self.is_all_other_imports() || self.is_all_other_aliases() {
            return true;
        }
        if self.is_blank_line() {
            return false;
        }
        name.strip_prefix(self.package.as_str())
            .is_some_and(|rest| rest.is_empty() || (self.with_subpackages && rest.starts_with('.')))
    }

    pub(super) fn matches(&self, import: &ImportPath) -> bool {
        let path = import.path();
        self.matches_package(path.strip_suffix(".*").unwrap_or(path))
    }

    fn depth(&self) -> usize {
        self.package.matches('.').count()
    }

    fn is_better_match(&self, best: Option<&Self>, import: &ImportPath) -> bool {
        if self.has_alias != import.has_alias() || !self.matches_package(import.path()) {
            return false;
        }
        let Some(best) = best else {
            return true;
        };
        if best.has_alias != self.has_alias || self.is_all_other_imports() {
            return false;
        }
        if best.is_all_other_imports() {
            return true;
        }
        if best.with_subpackages != self.with_subpackages {
            return !self.with_subpackages;
        }
        best.depth() < self.depth()
    }
}

fn parse_entry(entry: &str) -> PatternEntry {
    if entry == BLANK_LINE {
        return PatternEntry::new(BLANK_LINE, true, false);
    }
    let alias = entry.strip_prefix(ALIAS).map(str::trim);
    let has_alias = alias.is_some();
    let import = alias.unwrap_or(entry);
    let with_subpackages = import.ends_with("**");
    let import = if with_subpackages {
        import.strip_suffix('*').unwrap_or(import)
    } else {
        import
    };
    if import == WILDCARD {
        PatternEntry::new(WILDCARD, true, false)
    } else if import.is_empty() && has_alias {
        PatternEntry::new(ALIAS, true, true)
    } else {
        PatternEntry::new(import, with_subpackages, has_alias)
    }
}

fn parse_layout(layout: &str) -> Option<Vec<PatternEntry>> {
    let entries: Vec<&str> = layout.split(',').map(str::trim).collect();
    let bounded_by_blank_line =
        entries.first() == Some(&BLANK_LINE) || entries.last() == Some(&BLANK_LINE);
    (!bounded_by_blank_line && entries.contains(&WILDCARD))
        .then(|| entries.into_iter().map(parse_entry).collect())
}

fn best_index(patterns: &[PatternEntry], import: &ImportPath) -> Option<usize> {
    let mut best: Option<(usize, &PatternEntry)> = None;
    for (index, entry) in patterns.iter().enumerate() {
        if entry.is_better_match(best.map(|(_, entry)| entry), import) {
            best = Some((index, entry));
        }
    }
    if let Some((index, _)) = best {
        return Some(index);
    }
    if import.has_alias() && !patterns.iter().any(PatternEntry::is_all_other_aliases) {
        return patterns
            .iter()
            .rposition(PatternEntry::is_all_other_imports);
    }
    None
}

#[derive(Default)]
pub struct ImportOrderingRule {
    careful: bool,
    layout: Vec<PatternEntry>,
}

struct Import {
    node: Node,
    index: Option<usize>,
    key: Vec<u16>,
}

impl ImportOrderingRule {
    fn message(&self) -> &'static str {
        if Some(&self.layout) == parse_layout(IDEA_LAYOUT).as_ref() {
            IDEA_MESSAGE
        } else if Some(&self.layout) == parse_layout(ASCII_LAYOUT).as_ref() {
            ASCII_MESSAGE
        } else {
            CUSTOM_MESSAGE
        }
    }

    fn blank_line_between(&self, previous: Option<usize>, next: Option<usize>) -> bool {
        let from = previous.map_or(0, |index| index + 1);
        next.and_then(|to| self.layout.get(from..to))
            .is_some_and(|between| between.iter().any(PatternEntry::is_blank_line))
    }

    fn sorted(&self, tree: &Tree, nodes: &[Node]) -> Flow<Vec<Option<Node>>> {
        let mut imports = Vec::new();
        for node in nodes.iter().copied() {
            if tree.kind(node) == IMPORT_DIRECTIVE {
                let path = ImportPath::of(tree, node).or_crash()?;
                imports.push(Import {
                    node,
                    index: best_index(&self.layout, &path),
                    key: path.sort_key(),
                });
            }
        }
        imports.sort_by(|left, right| {
            left.index
                .cmp(&right.index)
                .then_with(|| left.key.cmp(&right.key))
        });
        let mut sorted = Vec::with_capacity(imports.len());
        let mut previous: Option<&Import> = None;
        for import in &imports {
            if previous
                .is_some_and(|previous| self.blank_line_between(previous.index, import.index))
            {
                sorted.push(None);
            }
            sorted.push(Some(import.node));
            previous = Some(import);
        }
        Ok(sorted)
    }
}

fn unique_imports(tree: &mut Tree, children: &[Node], emitter: &mut Emitter) -> Vec<Node> {
    let mut seen = HashSet::new();
    let mut unique = Vec::new();
    for child in children.iter().copied() {
        if tree.is_white_space(child) {
            if tree.leaf_text(child).matches('\n').count() > 1 {
                unique.push(child);
            }
        } else if tree.kind(child) == IMPORT_DIRECTIVE {
            let text = tree.text(child).into_owned();
            let message = format!("Duplicate '{text}' found");
            if seen.insert(text) {
                unique.push(child);
            } else if emitter.emit(tree.start(child), message) {
                if let Some(space) = tree.prev(child).filter(|prev| tree.is_white_space(*prev)) {
                    tree.remove(space);
                }
                tree.remove(child);
            }
        }
    }
    unique
}

fn is_sorted(tree: &Tree, actual: &[Node], expected: &[Option<Node>]) -> bool {
    actual.len() == expected.len()
        && actual
            .iter()
            .zip(expected)
            .all(|(actual, expected)| match expected {
                Some(expected) => actual == expected,
                None => tree.is_white_space(*actual) && tree.leaf_text(*actual) == "\n\n",
            })
}

fn rebuild(tree: &mut Tree, list: Node, items: &[Option<Node>]) {
    while let Some(child) = tree.first(list) {
        tree.remove(child);
    }
    tree.forget_lines();
    let mut after_import = false;
    for item in items {
        if let Some(import) = item {
            if after_import {
                let newline = tree.new_white_space("\n");
                tree.append(list, newline);
            }
            tree.append(list, *import);
        } else {
            let blank_line = tree.new_white_space("\n\n");
            tree.append(list, blank_line);
        }
        after_import = item.is_some();
    }
}

impl Rule for ImportOrderingRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[IMPORT_LIST])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.careful = config.careful;
        let property = config.property("ij_kotlin_imports_layout");
        let layout = match property {
            None if config.code_style == CodeStyle::AndroidStudio => ASCII_LAYOUT,
            Some("ascii") => ASCII_LAYOUT,
            None | Some("idea") => IDEA_LAYOUT,
            Some(layout) => layout,
        };
        self.layout = parse_layout(layout)
            .or_else(|| parse_layout(IDEA_LAYOUT))
            .unwrap_or_default();
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != IMPORT_LIST || tree.first(node).is_none() {
            return Ok(());
        }
        let children: Vec<Node> = tree.children(node).collect();
        let message = self.message();
        if children.iter().any(|child| tree.is_part_of_comment(*child)) {
            emitter.report(
                tree.start(node),
                format!("{message} -- no autocorrection due to comments in the import list"),
            );
            return Ok(());
        }
        let imports = unique_imports(tree, &children, emitter);
        let sorted = self.sorted(tree, &imports)?;
        if is_sorted(tree, &imports, &sorted) {
            return Ok(());
        }
        let ends = |nodes: &[Option<Node>]| (nodes.first().copied(), nodes.last().copied());
        let actual: Vec<Option<Node>> = imports.iter().copied().map(Some).collect();
        let moves_an_end = ends(&actual) != ends(&sorted);
        let fix = emitter.emit_unless(
            self.careful && moves_an_end && is_import_near_comment(tree, node),
            tree.start(node),
            message,
        );
        if fix {
            rebuild(tree, node, &sorted);
        }
        Ok(())
    }
}

use super::class_naming::{is_pascal_case, without_backticks};
use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::Flow;
use crate::kind::{
    CLASS, FUN, IDENTIFIER, Kind, KindSet, MODIFIER_LIST, OBJECT_DECLARATION, PROPERTY,
    TYPE_REFERENCE, TYPEALIAS,
};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct FilenameRule {
    path: String,
}

pub(super) fn base_name(path: &str) -> String {
    let path = path.replace('\\', "/");
    path.rsplit('/').next().unwrap_or(&path).to_owned()
}

fn is_unknown_mapping(character: char) -> bool {
    matches!(
        character,
        '\u{19b}'
            | '\u{264}'
            | '\u{277}'
            | '\u{27c}'
            | '\u{1c8a}'
            | '\u{a7cd}'
            | '\u{a7cf}'
            | '\u{a7d3}'
            | '\u{a7d5}'
            | '\u{a7db}'
            | '\u{ab4b}'
            | '\u{ab4c}'
    ) || u32::from(character) > 0xffff
}

pub(super) fn capitalized(name: &str) -> String {
    let mut characters = name.chars();
    match characters.next() {
        Some(first) if !is_unknown_mapping(first) => {
            first.to_uppercase().chain(characters).collect()
        }
        _ => name.to_owned(),
    }
}

fn simple_uppercase(character: char) -> char {
    let title = match character {
        '\u{1f80}'..='\u{1f87}' | '\u{1f90}'..='\u{1f97}' | '\u{1fa0}'..='\u{1fa7}' => 8,
        '\u{1fb3}' | '\u{1fc3}' | '\u{1ff3}' => 9,
        _ => 0,
    };
    if title > 0 {
        return char::from_u32(u32::from(character) + title).unwrap_or(character);
    }
    let mut mapped = character.to_uppercase();
    match (mapped.next(), mapped.next()) {
        (Some(upper), None) if !is_unknown_mapping(character) => upper,
        _ => character,
    }
}

fn pascal_case(name: &str) -> String {
    let mut characters = name.chars();
    characters
        .next()
        .map(simple_uppercase)
        .into_iter()
        .chain(characters)
        .collect()
}

fn is_private(tree: &Tree, node: Node) -> bool {
    tree.find_child(node, MODIFIER_LIST)
        .is_some_and(|modifiers| {
            tree.children(modifiers)
                .any(|modifier| tree.text(modifier) == "private")
        })
}

fn only_declaration(tree: &Tree, root: Node, only: Option<Kind>) -> Option<(Kind, &str)> {
    let mut found = None;
    for node in tree.children(root) {
        let kind = tree.kind(node);
        if only.is_some_and(|only| only != kind) || is_private(tree, node) {
            continue;
        }
        if let Some(identifier) = tree.find_child(node, IDENTIFIER) {
            let declaration = (kind, without_backticks(tree.leaf_text(identifier)));
            if *found.get_or_insert(declaration) != declaration {
                return None;
            }
        }
    }
    found
}

fn is_unrelated(tree: &Tree, node: Node, class: &str) -> bool {
    match tree.kind(node) {
        OBJECT_DECLARATION | TYPEALIAS | PROPERTY => true,
        FUN => tree
            .find_child(node, TYPE_REFERENCE)
            .is_none_or(|reference| !tree.text(reference).contains(class)),
        _ => false,
    }
}

fn has_unrelated_declaration(tree: &Tree, root: Node, class: &str) -> bool {
    tree.children(root)
        .any(|node| is_unrelated(tree, node, class) && !is_private(tree, node))
}

fn violation(tree: &Tree, root: Node, file: &str) -> Option<String> {
    if let Some((_, class)) = only_declaration(tree, root, Some(CLASS)) {
        if !has_unrelated_declaration(tree, root, class) {
            return (file != class).then(|| {
                format!(
                    "File '{file}.kt' contains a single class, and possibly related top level declarations for that class. The file should be named after the class, '{class}.kt'"
                )
            });
        }
    } else if let Some((OBJECT_DECLARATION | TYPEALIAS, name)) = only_declaration(tree, root, None)
    {
        let name = pascal_case(name);
        return (file != name).then(|| {
            format!(
                "File '{file}.kt' contains a single top level declaration and should be named '{name}.kt'"
            )
        });
    }
    (!is_pascal_case(file)).then(|| format!("File name '{file}.kt' should conform PascalCase"))
}

impl Rule for FilenameRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.path.clone_from(&config.file_path);
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if !tree.is_root(node) {
            return Ok(());
        }
        emitter.stop();
        let is_source = self
            .path
            .rsplit_once('.')
            .is_some_and(|(_, extension)| extension == "kt");
        if !is_source || self.path.ends_with("package.kt") {
            return Ok(());
        }
        let name = base_name(&self.path);
        let name = name.split('.').next().unwrap_or(&name);
        if let Some(message) = violation(tree, node, name) {
            emitter.report(0, message);
        }
        Ok(())
    }
}

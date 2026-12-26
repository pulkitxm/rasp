use super::Linter;
use super::inheritance::Supertype;
use super::libraries::{Answer, INTERNAL, META_LIBRARY};
use super::rules::directives;
use super::scope::Declaration;
use crate::Result;
use crate::ast::{Node, NodeId};

const RULE: &str = "library_annotations";
const MESSAGE: &str = "This annotation should be attached to a library directive.";
const LATE_TRUST: &str = "dart2js:late:trust";
const OF_TESTS: [&str; 6] = ["OnPlatform", "Retry", "Skip", "Tags", "TestOn", "Timeout"];
const TEST_PACKAGES: [&str; 3] = [
    "package:test/",
    "package:test_api/",
    "package:flutter_test/",
];
const OF_ANYTHING: [&str; 10] = [
    "DefaultAsset",
    "Deprecated",
    "JS",
    "deprecated",
    "doNotSubmit",
    "experimental",
    "internal",
    "override",
    "pragma",
    "visibleForTesting",
];

#[derive(Clone, Copy, Debug)]
pub(super) struct Mark<'a> {
    pub(super) node: NodeId,
    pub(super) prefix: Option<&'a str>,
    pub(super) name: &'a str,
    pub(super) constructor: Option<&'a str>,
    pub(super) arguments: Option<NodeId>,
}

impl<'a> Linter<'a> {
    pub(super) fn mark(&self, node: NodeId) -> Option<Mark<'a>> {
        let ast = self.ast;
        let Node::Annotation(annotation) = ast.node(node) else {
            return None;
        };
        let constructor = annotation.constructor_name.map(|name| ast.text(name));
        let (prefix, name, constructor) = match ast.node(annotation.name) {
            Node::PrefixedIdentifier(name) => {
                let (first, second) = (ast.text(name.prefix), ast.text(name.identifier));
                if self.is_prefix(annotation.name, first) {
                    (Some(first), second, constructor)
                } else {
                    (None, first, Some(second))
                }
            }
            Node::SimpleIdentifier(_) => (None, ast.text(annotation.name), constructor),
            _ => return None,
        };
        Some(Mark {
            node,
            prefix,
            name,
            constructor,
            arguments: annotation.arguments,
        })
    }

    pub(super) fn marks(&self, node: NodeId) -> impl Iterator<Item = Mark<'a>> + '_ {
        let metadata = self.ast.list(self.ast.metadata(node)).iter();
        metadata.filter_map(|&annotation| self.mark(annotation))
    }

    pub(super) fn is_of_core(&self, mark: &Mark<'a>) -> bool {
        match mark.prefix {
            Some(prefix) => self.is_core_through(prefix, mark.name),
            None => self.top_level(mark.name).is_none() && !self.is_replaced(mark.name),
        }
    }

    pub(super) fn has_annotation(&self, node: NodeId, name: &str) -> bool {
        self.marks(node).any(|mark| {
            mark.name == name
                && mark.constructor.is_none()
                && (mark.prefix.is_some() || self.top_level(name).is_none())
        })
    }

    pub(super) fn has_core_annotation(&self, node: NodeId, name: &str) -> bool {
        self.marks(node)
            .any(|mark| mark.name == name && mark.constructor.is_none() && self.is_of_core(&mark))
    }

    fn is_alias_of(&self, mark: &Mark<'_>, class: &str) -> bool {
        let declaration = self.top_level(mark.name).filter(|_| mark.prefix.is_none());
        declaration.is_some_and(|declaration| {
            matches!(self.followed(declaration), Supertype::Core(name) if name == class)
        })
    }

    pub(super) fn is_deprecated(&self, node: NodeId) -> bool {
        self.marks(node).any(|mark| {
            let is_named = match mark.name {
                "deprecated" => mark.constructor.is_none(),
                name => name == "Deprecated",
            };
            is_named && self.is_of_core(&mark) || self.is_alias_of(&mark, "Deprecated")
        })
    }

    fn is_meta(&self) -> bool {
        let ast = self.ast;
        directives(ast).any(|directive| match ast.node(directive) {
            Node::LibraryDirective(library) => library
                .name
                .is_some_and(|name| ast.text(name) == META_LIBRARY),
            Node::PartOfDirective(_) => self.libraries.is_meta(self.path, self.settings),
            _ => false,
        })
    }

    pub(super) fn is_internal(&mut self, declaration: NodeId) -> Result<bool> {
        let marks: Vec<Mark<'a>> = self
            .marks(declaration)
            .filter(|mark| mark.name == INTERNAL && mark.constructor.is_none())
            .collect();
        for mark in marks {
            let is_own = match mark.prefix {
                None if self.is_meta() => false,
                None if self.top_level(INTERNAL).is_some() => true,
                prefix => self.imports_as(INTERNAL, prefix)? == Answer::Yes,
            };
            if !is_own {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub(super) fn library_annotations(&mut self) {
        let ast = self.ast;
        let Node::CompilationUnit(unit) = ast.node(ast.root) else {
            return;
        };
        let is_part = |directive| matches!(ast.node(directive), Node::PartOfDirective(_));
        if !self.is_enabled(RULE) || directives(ast).any(is_part) {
            return;
        }
        let first = directives(ast).next();
        let nodes = directives(ast)
            .filter(|&directive| !matches!(ast.node(directive), Node::LibraryDirective(_)))
            .chain(ast.list(unit.declarations).iter().copied());
        for node in nodes {
            let marks: Vec<Mark<'a>> = self.marks(node).collect();
            for mark in marks {
                let id = mark.node;
                let is_misplaced = match mark.name {
                    "pragma" => self.trusts_late_variables(&mark),
                    _ if first != Some(node) => Some(false),
                    name => self.is_only_for_libraries(name),
                };
                match is_misplaced {
                    Some(true) => self.report_node(RULE, id, MESSAGE),
                    Some(false) => {}
                    None => self.mark_uncertain(RULE, id),
                }
            }
        }
    }

    fn trusts_late_variables(&self, mark: &Mark<'_>) -> Option<bool> {
        let ast = self.ast;
        let is_of_core = self.top_level("pragma").is_none() && mark.constructor.is_none();
        let Some(Node::ArgumentList(list)) = mark.arguments.map(|id| ast.node(id)) else {
            return Some(false);
        };
        let Some(&argument) = ast.list(list.arguments).first().filter(|_| is_of_core) else {
            return Some(false);
        };
        if let Some(text) = ast.string_value(argument) {
            return Some(text == LATE_TRUST);
        }
        match self.resolve(mark.node, ast.text(argument)) {
            Some(Declaration::TopLevel(found, _)) => match ast.node(found) {
                Node::VariableDeclaration(variable) => {
                    Some(ast.string_value(variable.initializer?)? == LATE_TRUST)
                }
                _ => None,
            },
            _ => None,
        }
    }

    fn is_only_for_libraries(&self, name: &str) -> Option<bool> {
        let ast = self.ast;
        if let Some(found) = self.top_level(name) {
            let Node::ClassDeclaration(_) = ast.node(found) else {
                return None;
            };
            let Some(target) = self.marks(found).find(|mark| mark.name == "Target") else {
                return Some(false);
            };
            let Some(Node::ArgumentList(list)) = target.arguments.map(|id| ast.node(id)) else {
                return None;
            };
            let &[kinds] = ast.list(list.arguments) else {
                return None;
            };
            let Node::SetOrMapLiteral(kinds) = ast.node(kinds) else {
                return None;
            };
            return match ast.list(kinds.elements) {
                &[kind] => ast
                    .text(kind)
                    .rsplit_once("TargetKind.")
                    .map(|(_, kind)| kind == "library"),
                _ => Some(false),
            };
        }
        if OF_ANYTHING.contains(&name) {
            return Some(false);
        }
        let imports_tests = directives(ast).any(|directive| {
            matches!(ast.node(directive), Node::ImportDirective(import)
            if ast.string_value(import.uri).is_some_and(|uri| {
                TEST_PACKAGES.iter().any(|package| uri.starts_with(package))
            }))
        });
        (imports_tests && OF_TESTS.contains(&name)).then_some(true)
    }
}

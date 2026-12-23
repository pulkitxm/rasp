use std::collections::HashSet;
use std::ops::Range;

use super::fix::Edit;
use super::fixes::Owners;
use super::libraries::CORE_TYPES;
use super::names::is_lower_camel_case;
use super::scope::{self, Declaration};
use super::{Finding, Linter, comments};
use crate::ast::{Node, NodeId, RegularFormalParameter, VariableDeclaration};
use crate::token::{TokenId, TokenKind};

const CONTEXTUAL: &[&str] = &[
    "async", "base", "hide", "inout", "native", "of", "on", "out", "patch", "sealed", "show",
    "source", "sync", "type", "when",
];

fn is_reserved(name: &str) -> bool {
    TokenKind::keyword(name).is_some() && !CONTEXTUAL.contains(&name)
}

fn capitalized(word: &str) -> String {
    let mut chars = word.chars();
    let first = chars.next().map(|c| c.to_ascii_uppercase());
    first
        .into_iter()
        .chain(chars.map(|c| c.to_ascii_lowercase()))
        .collect()
}

fn camel_case(name: &str) -> Option<String> {
    let mut words = name.split('_');
    let mut result = words.next()?.to_ascii_lowercase();
    let is_separated = !result.is_empty() && name.contains('_') && !name.ends_with('_');
    if !is_separated || name.contains("__") {
        return None;
    }
    result.extend(words.map(capitalized));
    is_lower_camel_case(&result).then_some(result)
}

fn without_underscores(name: &str) -> Option<String> {
    let name = name.trim_start_matches('_');
    let is_name = name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '$');
    is_name.then(|| name.to_owned())
}

pub(super) struct Rename {
    pub(super) scope: Range<u32>,
    pub(super) old: String,
    pub(super) new: String,
    pub(super) edits: Vec<Edit>,
}

impl Rename {
    fn with(mut self, places: Vec<Range<u32>>) -> Self {
        let places = places.into_iter();
        let edits = places.map(|place| Edit::replace(place.start, place.end, self.new.as_str()));
        self.edits.extend(edits);
        self
    }
}

impl Linter<'_> {
    pub(super) fn renamed(&self, owners: &Owners<'_>, finding: &Finding) -> Option<Rename> {
        match finding.rule {
            "constant_identifier_names" | "non_constant_identifier_names" => {
                self.in_camel_case(owners, finding)
            }
            "no_leading_underscores_for_library_prefixes" => self.public_prefix(owners, finding),
            "no_leading_underscores_for_local_identifiers" => self.public_local(owners, finding),
            _ => None,
        }
    }

    pub(super) fn ancestor(&self, node: NodeId, is: impl Fn(&Node) -> bool) -> Option<NodeId> {
        self.ancestors(node).find(|&node| is(self.ast.node(node)))
    }

    fn is_local(&self, variable: NodeId) -> bool {
        let list = self.ast.parent(variable);
        let owner = list.and_then(|list| self.ast.parent(list));
        owner.is_some_and(|owner| {
            matches!(
                self.ast.node(owner),
                Node::VariableDeclarationStatement(_) | Node::ForPartsWithDeclarations(_)
            )
        })
    }

    fn scope_of(&self, node: NodeId, is_function: fn(&Node) -> bool) -> Option<NodeId> {
        match self.ast.node(node) {
            Node::VariableDeclaration(_) if self.is_local(node) => {}
            Node::FunctionDeclaration(_) | Node::DeclaredVariablePattern(_) => {}
            Node::RegularFormalParameter(parameter) if !parameter.kind.is_named() => {
                _ = self.ancestor(node, is_function)?;
                return self.ancestor(node, |node| {
                    is_function(node) || matches!(node, Node::FunctionExpression(_))
                });
            }
            _ => return None,
        }
        self.ancestor(node, |node| matches!(node, Node::Block(_)))
    }

    fn in_camel_case(&self, owners: &Owners<'_>, finding: &Finding) -> Option<Rename> {
        let (name, node) = owners.owner(finding)?;
        let new = camel_case(self.ast.lexeme(name))?;
        let root = match self.ast.node(node) {
            Node::RecordTypeAnnotationPositionalField(_) => {
                return self.replaced(vec![name], new, self.ast.parent(node)?);
            }
            Node::VariableDeclaration(_) | Node::RegularFormalParameter(_) => {
                self.scope_of(node, |node| {
                    matches!(
                        node,
                        Node::FunctionDeclaration(_) | Node::MethodDeclaration(_)
                    )
                })?
            }
            _ => return None,
        };
        self.rename(owners, (name, node), new, root)
    }

    fn public_local(&self, owners: &Owners<'_>, finding: &Finding) -> Option<Rename> {
        let (name, node) = owners.owner(finding)?;
        let new = without_underscores(self.ast.lexeme(name))?;
        let root = self.scope_of(node, |node| {
            matches!(
                node,
                Node::FunctionDeclaration(_)
                    | Node::MethodDeclaration(_)
                    | Node::ConstructorDeclaration(_)
            )
        })?;
        self.rename(owners, (name, node), new, root)
    }

    fn is_shorthand(&self, pattern: NodeId) -> bool {
        let field = self.ast.parent(pattern).map(|field| self.ast.node(field));
        let Some(Node::PatternField(field)) = field else {
            return false;
        };
        field.name.is_some_and(|name| {
            matches!(self.ast.node(name), Node::PatternFieldName(name) if name.name.is_none())
        })
    }

    fn documented_names(&self, name: TokenId, node: NodeId) -> Vec<Range<u32>> {
        let ast = self.ast;
        let is_parameter = matches!(ast.node(node), Node::RegularFormalParameter(_));
        let function = self.ancestor(node, |node| {
            matches!(
                node,
                Node::FunctionExpression(_)
                    | Node::FunctionDeclaration(_)
                    | Node::MethodDeclaration(_)
                    | Node::ConstructorDeclaration(_)
            )
        });
        let declared = function.and_then(|function| match ast.node(function) {
            Node::FunctionExpression(_) => ast
                .parent(function)
                .filter(|&parent| matches!(ast.node(parent), Node::FunctionDeclaration(_))),
            _ => Some(function),
        });
        let doc = declared
            .filter(|_| is_parameter)
            .and_then(|declared| comments::of(ast, declared));
        doc.map_or_else(Vec::new, |doc| {
            comments::references_to(&ast.source, &doc, ast.lexeme(name))
        })
    }

    fn is_prefix_use(&self, node: NodeId, name: &str) -> bool {
        match self.ast.node(node) {
            Node::SimpleIdentifier(_) => {
                scope::is_reference(self.ast, node)
                    && self.resolve(node, name) == Some(Declaration::Prefix)
            }
            Node::ImportPrefixReference(_) => true,
            _ => false,
        }
    }

    fn is_deeper(&self, name: NodeId, node: NodeId) -> bool {
        self.ancestors(name)
            .take_while(|&ancestor| ancestor != node)
            .any(|ancestor| {
                matches!(
                    self.ast.node(ancestor),
                    Node::ConstructorDeclaration(_)
                        | Node::FunctionDeclaration(_)
                        | Node::MethodDeclaration(_)
                )
            })
    }

    fn documented_prefixes(&self, owners: &Owners<'_>, prefix: &str) -> Vec<Range<u32>> {
        let ast = self.ast;
        let mut found = Vec::new();
        scope::walk(ast, ast.root, &mut |node| {
            let Some(doc) = comments::of(ast, node) else {
                return;
            };
            let places = comments::references_to(&ast.source, &doc, prefix);
            let is_import = matches!(ast.node(node), Node::ImportDirective(_));
            let means_the_prefix = || {
                self.resolve(node, prefix) == Some(Declaration::Prefix)
                    && owners
                        .named(prefix, ast.offset(node)..ast.end_offset(node))
                        .all(|name| self.is_prefix_use(name, prefix) || self.is_deeper(name, node))
            };
            if !places.is_empty() && (is_import || means_the_prefix()) {
                found.extend(places);
            }
        });
        found.sort_by_key(|place| place.start);
        found.dedup();
        found
    }

    fn is_only_a_label(&self, node: NodeId) -> bool {
        matches!(
            self.ast.node(node),
            Node::NamedArgument(_)
                | Node::RecordLiteralNamedField(_)
                | Node::RecordTypeAnnotationNamedField(_)
                | Node::RecordTypeAnnotationPositionalField(_)
                | Node::PatternFieldName(_)
                | Node::InterpolationString(_)
        )
    }

    fn is_nested(&self, declared: NodeId, name: TokenId, root: NodeId) -> bool {
        let scope = self.ancestor(declared, |node| {
            matches!(node, Node::Block(_) | Node::FunctionExpression(_))
        });
        let offset = self.ast.token(name).offset;
        scope.is_some_and(|scope| {
            let range = self.ast.offset(scope)..self.ast.end_offset(scope);
            matches!(self.ast.node(root), Node::Block(_))
                && scope != root
                && !range.contains(&offset)
        })
    }

    fn found_in(&self, root: NodeId, node: NodeId, name: &str) -> Option<TokenId> {
        let range = self.ast.offset(root)..self.ast.end_offset(root);
        match self.resolve(node, name)? {
            Declaration::Local(found)
            | Declaration::Function(found)
            | Declaration::Parameter(found) => Some(found),
            _ => None,
        }
        .filter(|&found| range.contains(&self.ast.token(found).offset))
    }

    fn is_taken(&self, reference: NodeId, name: &str) -> bool {
        let is_body = |node: &Node| {
            matches!(
                node,
                Node::BlockFunctionBody(_) | Node::ExpressionFunctionBody(_)
            )
        };
        self.resolve(reference, name).is_some() && self.ancestor(reference, is_body).is_some()
    }

    fn rename(
        &self,
        owners: &Owners<'_>,
        (name, declared): (TokenId, NodeId),
        new: String,
        root: NodeId,
    ) -> Option<Rename> {
        if is_reserved(&new) || CORE_TYPES.contains_key(new.as_str()) {
            return None;
        }
        let ast = self.ast;
        let old = ast.lexeme(name);
        let range = || ast.offset(root)..ast.end_offset(root);
        let mut nested = HashSet::new();
        let mut others = Vec::new();
        for node in owners.named(&new, range()) {
            match ast.node(node) {
                Node::VariableDeclaration(VariableDeclaration { name: declared, .. })
                | Node::RegularFormalParameter(RegularFormalParameter {
                    name: Some(declared),
                    ..
                }) if self.is_nested(node, name, root) => _ = nested.insert(*declared),
                Node::SimpleIdentifier(_) if scope::is_reference(ast, node) => {
                    others.push(self.found_in(root, node, &new)?);
                }
                Node::SimpleIdentifier(_) => {}
                _ if self.is_only_a_label(node) => {}
                _ => return None,
            }
        }
        if !others.iter().all(|found| nested.contains(found)) {
            return None;
        }
        let mut names = vec![name];
        let mut patterns = 0;
        for node in owners.named(old, range()) {
            let used = match ast.node(node) {
                Node::SimpleIdentifier(identifier) if scope::is_reference(ast, node) => {
                    identifier.token
                }
                Node::AssignedVariablePattern(_) if self.is_shorthand(node) => return None,
                Node::AssignedVariablePattern(pattern) => pattern.name,
                Node::DeclaredVariablePattern(_) => {
                    patterns += 1;
                    continue;
                }
                _ => continue,
            };
            match self.resolve(node, old)? {
                Declaration::Local(found)
                | Declaration::Function(found)
                | Declaration::Parameter(found) => {
                    if found == name {
                        names.push(used);
                        if self.found_in(root, node, &new).is_some()
                            || old.starts_with('_') && self.is_taken(node, &new)
                        {
                            return None;
                        }
                    }
                }
                _ => return None,
            }
        }
        if patterns > 1 {
            return None;
        }
        let documented = self.documented_names(name, declared);
        Some(self.replaced(names, new, root)?.with(documented))
    }

    fn replaced(&self, names: Vec<TokenId>, new: String, root: NodeId) -> Option<Rename> {
        let old = self.ast.lexeme(*names.first()?).to_owned();
        let replace = |name| {
            let token = self.ast.token(name);
            Edit::replace(token.offset, token.end, new.as_str())
        };
        Some(Rename {
            edits: names.into_iter().map(replace).collect(),
            scope: self.ast.offset(root)..self.ast.end_offset(root),
            old,
            new,
        })
    }

    fn public_prefix(&self, owners: &Owners<'_>, finding: &Finding) -> Option<Rename> {
        let ast = self.ast;
        let old = ast.lexeme(owners.owner(finding)?.0);
        let new = without_underscores(old)?;
        if self.has_parts() || is_reserved(&new) || self.resolve(ast.root, &new).is_some() {
            return None;
        }
        for node in owners.named(&new, 0..u32::MAX) {
            let is_used = match ast.node(node) {
                Node::SimpleIdentifier(_) => scope::is_reference(ast, node),
                Node::NamedType(_) | Node::AssignedVariablePattern(_) => true,
                _ => false,
            };
            if is_used && self.resolve(node, &new).is_none() {
                return None;
            }
        }
        let mut names = Vec::new();
        for node in owners.named(old, 0..u32::MAX) {
            let name = match ast.node(node) {
                Node::SimpleIdentifier(identifier) => {
                    let is_prefix = ast.parent(node).is_some_and(|parent| {
                        matches!(ast.node(parent), Node::ImportDirective(import)
                            if import.prefix == Some(node))
                    });
                    if !is_prefix && !self.is_prefix_use(node, old) {
                        continue;
                    }
                    identifier.token
                }
                Node::ImportPrefixReference(prefix) => prefix.name,
                _ => continue,
            };
            if self.resolve(node, &new).is_some() {
                return None;
            }
            names.push(name);
        }
        let documented = self.documented_prefixes(owners, old);
        Some(self.replaced(names, new, ast.root)?.with(documented))
    }
}

#[cfg(test)]
mod tests {
    use super::{camel_case, without_underscores};

    #[test]
    fn new_names() {
        for (name, expected) in [
            ("foo_bar", Some("fooBar")),
            ("FOO_BAR", Some("fooBar")),
            ("fooX_BarY", Some("fooxBary")),
            ("foo", None),
            ("_foo_bar", None),
            ("foo__bar", None),
            ("foo_bar_", None),
        ] {
            assert_eq!(camel_case(name).as_deref(), expected, "{name}");
        }
        assert_eq!(without_underscores("__a").as_deref(), Some("a"));
        assert_eq!(without_underscores("_1"), None);
        assert_eq!(without_underscores("__"), None);
    }
}

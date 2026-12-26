use super::Linter;
use super::inheritance::Supertype;
use super::libraries::CORE_TYPES;
use super::scope::Declaration;
use super::types::MOST_ALIASES;
use crate::Result;
use crate::ast::{MethodDeclaration, Node, NodeId};

pub(super) const STATIC_CONSTRUCTORS: &str = "prefer_constructors_over_static_methods";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Creation {
    No,
    Unknown,
    Elsewhere,
    Of(NodeId),
}

pub(super) fn is_type_like(name: &str) -> bool {
    name.trim_start_matches(['_', '$'])
        .starts_with(|c: char| c.is_uppercase())
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Created<'a> {
    pub(super) prefix: Option<&'a str>,
    pub(super) class: &'a str,
    pub(super) constructor: Option<&'a str>,
    is_call: bool,
}

impl<'a> Linter<'a> {
    pub(super) fn is_prefix(&self, node: NodeId, name: &str) -> bool {
        match self.resolve(node, name) {
            Some(found) => found == Declaration::Prefix,
            None => name.starts_with(|c: char| c.is_lowercase()) && !CORE_TYPES.contains_key(name),
        }
    }

    pub(super) fn created(&self, node: NodeId) -> Option<Created<'a>> {
        let ast = self.ast;
        match ast.node(node) {
            Node::InstanceCreationExpression(creation) => {
                let Node::ConstructorName(constructor) = ast.node(creation.constructor_name) else {
                    return None;
                };
                let Node::NamedType(named) = ast.node(constructor.ty) else {
                    return None;
                };
                let class = ast.lexeme(named.name);
                let constructor = constructor.name.map(|name| ast.text(name));
                let first = match named.import_prefix.map(|prefix| ast.node(prefix)) {
                    Some(Node::ImportPrefixReference(prefix)) => Some(ast.lexeme(prefix.name)),
                    _ => None,
                };
                let is_whole = constructor.is_some() || named.type_arguments.is_some();
                let (prefix, class, constructor) = match first {
                    Some(first) if !is_whole && !self.is_prefix(node, first) => {
                        (None, first, Some(class))
                    }
                    _ => (first, class, constructor),
                };
                Some(Created {
                    prefix,
                    class,
                    constructor,
                    is_call: false,
                })
            }
            Node::MethodInvocation(call) => {
                let name = ast.text(call.method_name);
                let is_variable = |node: NodeId| self.bindings().target(node).is_some();
                let (prefix, class, constructor) = match call.target {
                    None if call.operator.is_some() || is_variable(call.method_name) => {
                        return None;
                    }
                    None => (None, name, None),
                    Some(target) => match ast.node(target) {
                        Node::SimpleIdentifier(_) if !is_variable(target) => {
                            let first = ast.text(target);
                            if self.is_prefix(node, first) {
                                (Some(first), name, None)
                            } else {
                                (None, first, Some(name))
                            }
                        }
                        Node::PrefixedIdentifier(access)
                            if !is_variable(access.prefix)
                                && self.is_prefix(node, ast.text(access.prefix)) =>
                        {
                            let class = ast.text(access.identifier);
                            (Some(ast.text(access.prefix)), class, Some(name))
                        }
                        _ => return None,
                    },
                };
                Some(Created {
                    prefix,
                    class,
                    constructor,
                    is_call: true,
                })
            }
            _ => None,
        }
    }

    pub(super) fn followed(&self, declaration: NodeId) -> Supertype {
        let ast = self.ast;
        let mut declaration = declaration;
        for _ in 0..MOST_ALIASES {
            let Node::GenericTypeAlias(alias) = ast.node(declaration) else {
                return Supertype::Class(declaration);
            };
            let Node::NamedType(named) = ast.node(alias.ty) else {
                return Supertype::Unknown;
            };
            let name = ast.lexeme(named.name);
            if named.import_prefix.is_some() {
                let core = CORE_TYPES.get_key_value(name);
                return core
                    .filter(|_| self.is_of_prefixed_core(named))
                    .map_or(Supertype::Unknown, |(name, _)| Supertype::Core(name));
            }
            declaration = match self.resolve(alias.ty, name) {
                Some(Declaration::TopLevel(declaration, _)) => declaration,
                Some(_) => return Supertype::Unknown,
                None => {
                    let core = self.core_type(name);
                    return core.map_or(Supertype::Unknown, Supertype::Core);
                }
            };
        }
        Supertype::Unknown
    }

    pub(super) fn creation(&self, node: NodeId) -> Creation {
        let ast = self.ast;
        let Some(created) = self.created(node) else {
            return match ast.node(node) {
                Node::InstanceCreationExpression(_) => Creation::Unknown,
                _ => Creation::No,
            };
        };
        let is_call = created.is_call;
        let (no, unknown) = if is_call {
            (Creation::No, Creation::Unknown)
        } else {
            (Creation::Elsewhere, Creation::Elsewhere)
        };
        if let Some(prefix) = created.prefix {
            let is_known = self.resolve(node, prefix) == Some(Declaration::Prefix);
            return if is_known && (created.constructor.is_some() || is_type_like(created.class)) {
                unknown
            } else {
                no
            };
        }
        match self.resolve(node, created.class) {
            Some(Declaration::TopLevel(declaration, _)) => match self.followed(declaration) {
                Supertype::Core(_) => Creation::Elsewhere,
                Supertype::Unknown => Creation::Unknown,
                Supertype::Class(class) => {
                    let is_class = matches!(
                        ast.node(class),
                        Node::ClassDeclaration(_)
                            | Node::ExtensionTypeDeclaration(_)
                            | Node::ClassTypeAlias(_)
                    );
                    let is_method = is_call
                        && created
                            .constructor
                            .is_some_and(|name| !self.has_constructor(class, name));
                    if is_class && !is_method {
                        Creation::Of(class)
                    } else {
                        no
                    }
                }
            },
            None if created.constructor.is_none() && CORE_TYPES.contains_key(created.class) => {
                Creation::Elsewhere
            }
            None if is_type_like(created.class) => unknown,
            _ => no,
        }
    }

    pub(super) fn is_constructor(&self, declaration: NodeId, name: &str) -> bool {
        self.members_named(declaration, name)
            .iter()
            .any(|&member| matches!(self.ast.node(member), Node::ConstructorDeclaration(_)))
    }

    pub(super) fn has_constructor(&self, declaration: NodeId, name: &str) -> bool {
        let ast = self.ast;
        let is_declared = self.is_constructor(declaration, name);
        is_declared
            || name == "new"
            || self.primary_of(declaration).is_some_and(|primary| {
                matches!(ast.node(primary), Node::PrimaryConstructorDeclaration(primary)
                if primary.constructor_name.is_some_and(|found| {
                    matches!(ast.node(found), Node::PrimaryConstructorName(found)
                        if ast.lexeme(found.name) == name)
                }))
            })
    }

    pub(super) fn static_constructor(
        &mut self,
        node: NodeId,
        method: &MethodDeclaration,
    ) -> Result<()> {
        let ast = self.ast;
        let Some(owner) = self.owner(node) else {
            return Ok(());
        };
        let is_class = matches!(
            ast.node(owner),
            Node::ClassDeclaration(_) | Node::ExtensionTypeDeclaration(_)
        );
        let Some(ty) = method.return_type else {
            return Ok(());
        };
        let (ty, is_nullable) = self.expanded(ty);
        let returned = match ast.node(ty) {
            Node::NamedType(named) if named.import_prefix.is_none() => {
                self.resolve(ty, ast.lexeme(named.name))
            }
            _ => None,
        };
        let is_own = matches!(returned, Some(Declaration::TopLevel(found, _)) if found == owner);
        if !is_class
            || !is_own
            || is_nullable
            || self.is_generic(owner)
            || method.type_parameters.is_some()
        {
            return Ok(());
        }
        let mut found = Some(false);
        let mut open = vec![method.body];
        while let Some(node) = open.pop() {
            match self.creation(node) {
                Creation::Of(declaration) if declaration == owner => {
                    found = Some(true);
                    continue;
                }
                Creation::Of(_) | Creation::Elsewhere => found = Some(false),
                Creation::Unknown if found == Some(true) => found = None,
                Creation::Unknown | Creation::No => {}
            }
            let start = open.len();
            ast.for_each_child(node, &mut |child| open.push(child));
            open[start..].reverse();
        }
        match found {
            Some(true) => self.report_token(
                STATIC_CONSTRUCTORS,
                method.name,
                "Static method should be a constructor.",
            ),
            Some(false) => {}
            None => self.mark_uncertain_token(STATIC_CONSTRUCTORS, method.name),
        }
        Ok(())
    }
}

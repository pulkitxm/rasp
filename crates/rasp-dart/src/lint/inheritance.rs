use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use super::Linter;
use super::hierarchy::Next;
use super::libraries::{Answer, CORE_TYPES};
use super::references::is_private;
use super::scope::Declaration;
use crate::Result;
use crate::ast::{MethodDeclaration, NamedType, Node, NodeId, NodeList};
use crate::token::{TokenId, TokenKind};

pub(super) const UNARY_MINUS: &str = "unary-";
const NO_SUCH_METHOD: &str = "noSuchMethod";
const MOST_PASSED: usize = 65_536;
const OTHER_PRIVATE: &str = "_?";
const OTHER_PUBLIC: &str = "?";
static CORE_MEMBERS: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    let members = CORE_TYPES.values().flatten().copied();
    let names = members.map(|name| name.trim_end_matches(":void"));
    names
        .flat_map(|name| [name, name.trim_end_matches('=')])
        .collect()
});
const OF_ASYNC: [&str; 3] = ["Future", "FutureOr", "Stream"];
const OF_OBJECT: [&str; 5] = ["==", "hashCode", "noSuchMethod", "runtimeType", "toString"];
const ERRORS: [&str; 14] = [
    "ArgumentError",
    "AssertionError",
    "ConcurrentModificationError",
    "Error",
    "IndexError",
    "IntegerDivisionByZeroException",
    "NoSuchMethodError",
    "OutOfMemoryError",
    "RangeError",
    "StackOverflowError",
    "StateError",
    "TypeError",
    "UnimplementedError",
    "UnsupportedError",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Kind {
    Read,
    Write,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Inherited {
    No,
    Unknown,
    FromCore,
    From(NodeId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Returned {
    Void,
    FutureOrVoid,
    Other,
    Parameter(usize),
    FutureOrParameter(usize),
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Supertype {
    Unknown,
    Core(&'static str),
    Class(NodeId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Declared {
    Nowhere,
    Once(NodeId),
    Often,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Member {
    pub(super) is_there: Answer,
    pub(super) of_super: Inherited,
    pub(super) returned: Option<Returned>,
    pub(super) has_conflict: bool,
    pub(super) declared: Declared,
    is_forwarded: bool,
    parameters: Option<NodeId>,
}

impl Member {
    const NONE: Self = Self {
        is_there: Answer::No,
        of_super: Inherited::No,
        returned: None,
        has_conflict: false,
        declared: Declared::Nowhere,
        is_forwarded: false,
        parameters: None,
    };
    const UNKNOWN: Self = Self {
        is_there: Answer::Unknown,
        of_super: Inherited::Unknown,
        returned: Some(Returned::Unknown),
        declared: Declared::Often,
        ..Self::NONE
    };
}

#[derive(Debug, Default)]
pub(super) struct Inheritance<'a> {
    members: HashMap<(NodeId, &'a str, Kind), Member>,
    passed: HashMap<(NodeId, &'a str, Kind), Member>,
    aliases: HashMap<NodeId, Supertype>,
    errors: HashMap<NodeId, Option<bool>>,
    most_passed: usize,
}

impl<'a> Inheritance<'a> {
    fn known(&mut self, is_passed: bool) -> &mut HashMap<(NodeId, &'a str, Kind), Member> {
        if is_passed {
            &mut self.passed
        } else {
            &mut self.members
        }
    }
}

#[derive(Default)]
struct Clauses<'a> {
    superclass: Option<NodeId>,
    mixins: &'a [NodeId],
    constraints: &'a [NodeId],
    interfaces: &'a [NodeId],
}

impl<'a> Clauses<'a> {
    fn all(&self) -> impl Iterator<Item = NodeId> + use<'a> {
        let further = [self.mixins, self.constraints, self.interfaces];
        self.superclass
            .into_iter()
            .chain(further.into_iter().flatten().copied())
    }
}

impl<'a> Linter<'a> {
    fn clauses(&self, declaration: NodeId) -> Clauses<'a> {
        let ast = self.ast;
        let types = |clause: Option<NodeId>| match clause.map(|clause| ast.node(clause)) {
            Some(Node::WithClause(clause)) => ast.list(clause.mixin_types),
            Some(Node::ImplementsClause(clause)) => ast.list(clause.interfaces),
            Some(Node::MixinOnClause(clause)) => ast.list(clause.superclass_constraints),
            _ => &[],
        };
        match ast.node(declaration) {
            Node::ClassDeclaration(class) => Clauses {
                superclass: match class.extends_clause.map(|clause| ast.node(clause)) {
                    Some(Node::ExtendsClause(clause)) => Some(clause.superclass),
                    _ => None,
                },
                mixins: types(class.with_clause),
                interfaces: types(class.implements_clause),
                ..Clauses::default()
            },
            Node::ClassTypeAlias(alias) => Clauses {
                superclass: Some(alias.superclass),
                mixins: types(Some(alias.with_clause)),
                interfaces: types(alias.implements_clause),
                ..Clauses::default()
            },
            Node::EnumDeclaration(declaration) => Clauses {
                mixins: types(declaration.with_clause),
                interfaces: types(declaration.implements_clause),
                ..Clauses::default()
            },
            Node::MixinDeclaration(mixin) => Clauses {
                constraints: types(mixin.on_clause),
                interfaces: types(mixin.implements_clause),
                ..Clauses::default()
            },
            Node::ExtensionTypeDeclaration(declaration) => Clauses {
                interfaces: types(declaration.implements_clause),
                ..Clauses::default()
            },
            _ => Clauses::default(),
        }
    }

    pub(super) fn superclass_of(&self, declaration: NodeId) -> Option<NodeId> {
        self.clauses(declaration).superclass
    }

    pub(super) fn type_lists(&self, declaration: NodeId) -> [&'a [NodeId]; 3] {
        let clauses = self.clauses(declaration);
        [clauses.mixins, clauses.constraints, clauses.interfaces]
    }

    pub(super) fn supertypes(&self, declaration: NodeId) -> impl Iterator<Item = NodeId> + use<'a> {
        self.clauses(declaration).all()
    }

    pub(super) fn is_core_through(&self, prefix: &'a str, name: &str) -> bool {
        let is_async = OF_ASYNC.contains(&name) && self.is_import(prefix, "dart:async");
        (is_async || self.is_import(prefix, "dart:core")) && !self.is_replaced_in(prefix, name)
    }

    pub(super) fn is_of_prefixed_core(&self, ty: &NamedType) -> bool {
        let prefix = ty.import_prefix.map(|prefix| self.ast.node(prefix));
        matches!(prefix, Some(Node::ImportPrefixReference(prefix))
            if self.is_core_through(self.ast.lexeme(prefix.name), self.ast.lexeme(ty.name)))
    }

    pub(super) fn supertype(&mut self, ty: NodeId) -> Result<Supertype> {
        let ast = self.ast;
        let Node::NamedType(named) = ast.node(ty) else {
            return Ok(Supertype::Unknown);
        };
        let prefix = match named.import_prefix.map(|prefix| ast.node(prefix)) {
            Some(Node::ImportPrefixReference(prefix)) => Some(ast.lexeme(prefix.name)),
            _ => None,
        };
        self.type_named(ty, prefix, ast.lexeme(named.name))
    }

    pub(super) fn type_named(
        &mut self,
        from: NodeId,
        prefix: Option<&'a str>,
        name: &str,
    ) -> Result<Supertype> {
        let ast = self.ast;
        let known = CORE_TYPES.get_key_value(name).map(|(name, _)| *name);
        if let Some(prefix) = prefix {
            let known = known.filter(|_| self.is_core_through(prefix, name));
            return Ok(known.map_or(Supertype::Unknown, Supertype::Core));
        }
        let declaration = match self.resolve(from, name) {
            Some(Declaration::TopLevel(declaration, _)) => declaration,
            Some(_) => return Ok(Supertype::Unknown),
            None => {
                return Ok(match known {
                    Some(name) if self.imports(name)? == Answer::No => Supertype::Core(name),
                    _ => Supertype::Unknown,
                });
            }
        };
        let aliased = match ast.node(declaration) {
            Node::GenericTypeAlias(alias) => alias.ty,
            Node::FunctionTypeAlias(_) => return Ok(Supertype::Unknown),
            _ => return Ok(Supertype::Class(declaration)),
        };
        if let Some(&known) = self.inheritance.aliases.get(&declaration) {
            return Ok(known);
        }
        self.check_time()?;
        _ = self
            .inheritance
            .aliases
            .insert(declaration, Supertype::Unknown);
        let found = self.supertype(aliased)?;
        _ = self.inheritance.aliases.insert(declaration, found);
        Ok(found)
    }

    pub(super) fn is_unary_minus(&self, method: &MethodDeclaration) -> bool {
        self.ast.lexeme(method.name) == "-" && self.formal_parameters(method.parameters).is_empty()
    }

    pub(super) fn key_of(&self, method: &MethodDeclaration) -> &'a str {
        if self.is_unary_minus(method) {
            UNARY_MINUS
        } else {
            self.ast.lexeme(method.name)
        }
    }

    fn declared_as(&self, declaration: NodeId, name: &str, kind: Kind) -> Option<NodeId> {
        let ast = self.ast;
        let is_unary = name == UNARY_MINUS;
        let text = if is_unary { "-" } else { name };
        let is_this = |member: NodeId| match ast.node(member) {
            Node::MethodDeclaration(method) => {
                method.modifier_keyword.is_none()
                    && self.is_setter(method.property_keyword) == (kind == Kind::Write)
                    && (text != "-" || self.is_unary_minus(method) == is_unary)
            }
            Node::FieldDeclaration(field) => {
                field.static_keyword.is_none()
                    && (kind == Kind::Read
                        || matches!(ast.node(field.fields), Node::VariableDeclarationList(list)
                            if !self.is_final(list.keyword)
                                || list.late_keyword.is_some()
                                    && !self.has_initial_value(list.variables, name)))
            }
            _ => false,
        };
        let mut members = self.members_named(declaration, text).iter().copied();
        members.find(|&member| is_this(member)).or_else(|| {
            let parameter = self.declaring_parameter(self.primary_of(declaration)?, name)?;
            let can_change = matches!(ast.node(parameter), Node::RegularFormalParameter(formal)
                if formal.const_final_or_var_keyword
                    .is_some_and(|keyword| ast.kind(keyword) == TokenKind::KwVar));
            (kind == Kind::Read || can_change).then_some(parameter)
        })
    }

    fn has_initial_value(&self, variables: NodeList, name: &str) -> bool {
        let ast = self.ast;
        ast.list(variables).iter().any(|&variable| {
            matches!(ast.node(variable), Node::VariableDeclaration(variable)
                if ast.lexeme(variable.name) == name && variable.initializer.is_some())
        })
    }

    fn is_declared_only(&self, member: NodeId) -> bool {
        let ast = self.ast;
        match ast.node(member) {
            Node::MethodDeclaration(method) => {
                method.external_keyword.is_none()
                    && matches!(ast.node(method.body), Node::EmptyFunctionBody(_))
            }
            Node::FieldDeclaration(field) => field.abstract_keyword.is_some(),
            _ => false,
        }
    }

    pub(super) fn overridden(
        &mut self,
        owner: NodeId,
        name: &'a str,
        kind: Kind,
    ) -> Result<Member> {
        if self.inheritance.passed.len() > self.inheritance.most_passed {
            self.inheritance.passed = HashMap::new();
        }
        let known = self.inheritance.passed.len();
        let found = self.inherited(owner, name, kind)?;
        let added = self.inheritance.passed.len() - known;
        self.inheritance.most_passed = self.inheritance.most_passed.max(MOST_PASSED).max(2 * added);
        Ok(found)
    }

    fn inherited(&mut self, owner: NodeId, name: &'a str, kind: Kind) -> Result<Member> {
        let is_common = self.index().is_only_in(name, owner)
            && !CORE_MEMBERS.contains(name)
            && !OF_OBJECT.contains(&name)
            && !matches!(name, "index" | UNARY_MINUS);
        let name = match name {
            _ if !is_common => name,
            _ if is_private(name) => OTHER_PRIVATE,
            _ => OTHER_PUBLIC,
        };
        let key = (owner, name, kind);
        let is_passed = !matches!(name, OTHER_PRIVATE | OTHER_PUBLIC)
            && self.declared_as(owner, name, kind).is_none();
        if let Some(&known) = self.inheritance.known(is_passed).get(&key) {
            return Ok(known);
        }
        self.check_time()?;
        _ = self.inheritance.known(is_passed).insert(key, Member::NONE);
        let found = match self.found_above(owner, name, kind)? {
            Some(found) => found,
            None => self.search(owner, name, kind)?,
        };
        _ = self.inheritance.known(is_passed).insert(key, found);
        Ok(found)
    }

    fn found_above(&mut self, owner: NodeId, name: &'a str, kind: Kind) -> Result<Option<Member>> {
        if OF_OBJECT.contains(&name) {
            return Ok(None);
        }
        let found = match self.next_above(owner, name) {
            None => return Ok(None),
            Some(Next::Declares(class)) => self.member_of(class, name, kind)?.0,
            Some(Next::Inherits(class)) => self.inherited(class, name, kind)?,
        };
        let depends_on_types = matches!(
            found.returned,
            Some(Returned::Parameter(_) | Returned::FutureOrParameter(_))
        );
        let may_be_forwarded = found.of_super == Inherited::No
            && found.is_there != Answer::No
            && !self.index().classes_with(NO_SUCH_METHOD).is_empty();
        Ok((!depends_on_types && !may_be_forwarded).then_some(found))
    }

    fn search(&mut self, owner: NodeId, name: &'a str, kind: Kind) -> Result<Member> {
        let ast = self.ast;
        if matches!(ast.node(owner), Node::ExtensionDeclaration(_)) {
            return Ok(Member::NONE);
        }
        let is_enum = matches!(ast.node(owner), Node::EnumDeclaration(_));
        let is_extension_type = matches!(ast.node(owner), Node::ExtensionTypeDeclaration(_));
        let is_read = kind == Kind::Read;
        let mut found = Member::NONE;
        if is_read && !is_extension_type && OF_OBJECT.contains(&name) || is_enum && name == "index"
        {
            found.is_there = Answer::Yes;
            found.of_super = Inherited::FromCore;
            found.returned = Some(Returned::Other);
        }
        let clauses = self.clauses(owner);
        if let Some(ty) = clauses.superclass {
            let above = self.member_through(owner, ty, name, kind)?.0;
            found.of_super = match above.of_super {
                Inherited::No => found.of_super,
                other => other,
            };
            found.is_forwarded = above.is_forwarded;
            self.join(&mut found, above);
        }
        for &ty in &*self.types_with(clauses.mixins, name) {
            let (above, own) = self.member_through(owner, ty, name, kind)?;
            let is_class = matches!(self.supertype(ty)?, Supertype::Class(_));
            let is_own = own.is_some_and(|own| above.of_super == Inherited::From(own));
            let is_mixed_in = if above.is_forwarded {
                !matches!(above.of_super, Inherited::From(found) if self.is_declared_only(found))
            } else {
                is_own
            };
            if is_mixed_in || !is_class && above.of_super != Inherited::No {
                found.of_super = above.of_super;
                found.is_forwarded = above.is_forwarded;
            }
            if own.is_some() {
                let is_there = found.is_there.max(above.is_there);
                found = Member {
                    is_there,
                    of_super: found.of_super,
                    is_forwarded: found.is_forwarded,
                    ..above
                };
            } else {
                self.join(&mut found, above);
            }
        }
        for &ty in &*self.types_with(clauses.constraints, name) {
            let (above, own) = self.member_through(owner, ty, name, kind)?;
            let of_super = match (above.of_super, own) {
                (Inherited::No, Some(own)) => Inherited::From(own),
                (Inherited::No, None) if above.is_there != Answer::No => Inherited::Unknown,
                (known, _) => known,
            };
            found.of_super = match (found.of_super, of_super) {
                (_, Inherited::No) => found.of_super,
                (Inherited::No | Inherited::FromCore, found) => found,
                (before, after) if before == after => before,
                _ => Inherited::Unknown,
            };
            self.join(&mut found, above);
        }
        for &ty in &*self.types_with(clauses.interfaces, name) {
            let above = self.member_through(owner, ty, name, kind)?.0;
            self.join(&mut found, above);
        }
        Ok(found)
    }

    fn join(&self, found: &mut Member, other: Member) {
        found.is_there = found.is_there.max(other.is_there);
        found.returned = match (found.returned, other.returned) {
            (None, only) | (only, None) => only,
            (Some(one), Some(other)) if one == other => Some(one),
            _ => Some(Returned::Unknown),
        };
        found.has_conflict |= other.has_conflict;
        found.declared = match (found.declared, other.declared) {
            (Declared::Nowhere, only) | (only, Declared::Nowhere) => only,
            (one, other) if one == other => one,
            (Declared::Once(one), Declared::Once(other)) if self.have_same_types(one, other) => {
                found.declared
            }
            _ => Declared::Often,
        };
        match (found.parameters, other.parameters) {
            (Some(one), Some(other)) if one != other => {
                found.has_conflict |= self.same_parameter_lists(one, other) == Some(false);
            }
            (None, other) => found.parameters = other,
            _ => {}
        }
    }

    fn member_through(
        &mut self,
        owner: NodeId,
        ty: NodeId,
        name: &'a str,
        kind: Kind,
    ) -> Result<(Member, Option<NodeId>)> {
        let ast = self.ast;
        let declaration = match self.supertype(ty)? {
            Supertype::Class(declaration) => declaration,
            Supertype::Core(class) => {
                let members = CORE_TYPES.get(class);
                let has = |name: &str| members.is_some_and(|members| members.contains(name));
                let is_there = match kind {
                    Kind::Read => has(name),
                    Kind::Write => has(&format!("{name}=")),
                };
                if !is_there {
                    return Ok((Member::NONE, None));
                }
                let returned = if has(&format!("{name}:void")) {
                    Returned::Void
                } else if self.has_open_arguments(owner, ty) {
                    Returned::Unknown
                } else {
                    Returned::Other
                };
                let found = Member {
                    is_there: Answer::Yes,
                    of_super: Inherited::FromCore,
                    returned: Some(returned),
                    ..Member::NONE
                };
                return Ok((found, None));
            }
            Supertype::Unknown if is_private(name) && !self.has_parts() => {
                return Ok((Member::NONE, None));
            }
            Supertype::Unknown => return Ok((Member::UNKNOWN, None)),
        };
        let (mut found, own) = self.member_of(declaration, name, kind)?;
        found.returned = found
            .returned
            .map(|returned| self.instantiated(owner, ty, returned));
        if matches!(ast.node(declaration), Node::ExtensionTypeDeclaration(_)) {
            found.of_super = Inherited::No;
        }
        Ok((found, own))
    }

    fn member_of(
        &mut self,
        declaration: NodeId,
        name: &'a str,
        kind: Kind,
    ) -> Result<(Member, Option<NodeId>)> {
        let ast = self.ast;
        let own = self.declared_as(declaration, name, kind);
        let is_typed = own.is_some_and(|own| {
            !matches!(ast.node(own), Node::MethodDeclaration(method)
                if method.return_type.is_none())
        });
        let mut found = match own.filter(|&own| is_typed && !self.is_declared_only(own)) {
            Some(_) => Member::NONE,
            None => self.inherited(declaration, name, kind)?,
        };
        if let Some(own) = own {
            found.declared = Declared::Once(own);
            found.is_there = Answer::Yes;
            found.has_conflict = false;
            found.parameters = None;
            if !self.is_declared_only(own) {
                found.of_super = Inherited::From(own);
                found.is_forwarded = false;
            }
            match ast.node(own) {
                Node::MethodDeclaration(method) => {
                    found.parameters = method.parameters;
                    found.returned = match method.return_type {
                        Some(ty) => Some(self.kind_of_return(declaration, ty)),
                        None => found.returned.or(Some(Returned::Other)),
                    };
                }
                Node::FieldDeclaration(field) => {
                    found.returned = match ast.node(field.fields) {
                        Node::VariableDeclarationList(list) if list.ty.is_some() => {
                            list.ty.map(|ty| self.kind_of_return(declaration, ty))
                        }
                        _ => Some(Returned::Other),
                    };
                }
                _ => found.returned = Some(Returned::Other),
            }
        }
        let is_missing =
            found.is_there != Answer::No && (found.of_super == Inherited::No || found.is_forwarded);
        if is_missing && self.has_forwarders(declaration)? {
            found.is_forwarded = true;
            found.of_super = match (found.is_there, found.declared) {
                (Answer::Yes, Declared::Once(declared)) => Inherited::From(declared),
                _ => Inherited::Unknown,
            };
        }
        Ok((found, own))
    }

    fn has_forwarders(&mut self, class: NodeId) -> Result<bool> {
        let is_abstract = match self.ast.node(class) {
            Node::ClassDeclaration(class) => {
                class.abstract_keyword.is_some() || class.sealed_keyword.is_some()
            }
            Node::ClassTypeAlias(alias) => {
                alias.abstract_keyword.is_some() || alias.sealed_keyword.is_some()
            }
            _ => true,
        };
        if is_abstract || self.index().classes_with(NO_SUCH_METHOD).is_empty() {
            return Ok(false);
        }
        let own = self.declared_as(class, NO_SUCH_METHOD, Kind::Read);
        if own.is_some_and(|own| !self.is_declared_only(own)) {
            return Ok(true);
        }
        let above = self.inherited(class, NO_SUCH_METHOD, Kind::Read)?;
        Ok(matches!(above.of_super, Inherited::From(_)))
    }

    pub(super) fn is_generic(&self, declaration: NodeId) -> bool {
        !self.type_parameters_of(declaration).is_empty()
    }

    pub(super) fn type_parameters_of(&self, declaration: NodeId) -> &'a [NodeId] {
        let ast = self.ast;
        let list = match ast.node(declaration) {
            Node::MixinDeclaration(mixin) => mixin.type_parameters,
            Node::ClassTypeAlias(alias) => alias.type_parameters,
            Node::GenericTypeAlias(alias) => alias.type_parameters,
            _ => self
                .name_part_of(declaration)
                .and_then(|part| match ast.node(part) {
                    Node::NameWithTypeParameters(part) => part.type_parameters,
                    Node::PrimaryConstructorDeclaration(part) => part.type_parameters,
                    _ => None,
                }),
        };
        match list.map(|list| ast.node(list)) {
            Some(Node::TypeParameterList(list)) => ast.list(list.type_parameters),
            _ => &[],
        }
    }

    pub(super) fn type_arguments_of(&self, ty: NodeId) -> &'a [NodeId] {
        let ast = self.ast;
        match ast.node(ty) {
            Node::NamedType(named) => match named.type_arguments.map(|list| ast.node(list)) {
                Some(Node::TypeArgumentList(list)) => ast.list(list.arguments),
                _ => &[],
            },
            _ => &[],
        }
    }

    pub(super) fn position_of(&self, owner: NodeId, parameter: TokenId) -> Option<usize> {
        self.type_parameters_of(owner).iter().position(|&node| {
            matches!(self.ast.node(node), Node::TypeParameter(node) if node.name == parameter)
        })
    }

    fn kind_of_return(&self, owner: NodeId, ty: NodeId) -> Returned {
        let ast = self.ast;
        let (ty, _) = self.expanded(ty);
        let Node::NamedType(named) = ast.node(ty) else {
            return Returned::Other;
        };
        let name = ast.lexeme(named.name);
        match self.resolve(ty, name) {
            Some(Declaration::TypeParameter(parameter)) => self
                .position_of(owner, parameter)
                .map_or(Returned::Other, Returned::Parameter),
            Some(Declaration::TopLevel(declaration, _))
                if matches!(ast.node(declaration), Node::GenericTypeAlias(_)) =>
            {
                Returned::Unknown
            }
            Some(_) => Returned::Other,
            None if name == "void" => Returned::Void,
            None if name == "FutureOr" => match self.type_arguments_of(ty) {
                &[only] => match self.kind_of_return(owner, only) {
                    Returned::Void => Returned::FutureOrVoid,
                    Returned::Parameter(index) => Returned::FutureOrParameter(index),
                    Returned::Unknown => Returned::Unknown,
                    _ => Returned::Other,
                },
                _ => Returned::Other,
            },
            None => Returned::Other,
        }
    }

    fn instantiated(&self, owner: NodeId, ty: NodeId, returned: Returned) -> Returned {
        let ast = self.ast;
        let (index, is_wrapped) = match returned {
            Returned::Parameter(index) => (index, false),
            Returned::FutureOrParameter(index) => (index, true),
            _ => return returned,
        };
        let Node::NamedType(named) = ast.node(ty) else {
            return Returned::Unknown;
        };
        let alias = match self.resolve(ty, ast.lexeme(named.name)) {
            Some(Declaration::TopLevel(declaration, _)) => match ast.node(declaration) {
                Node::GenericTypeAlias(alias) => Some((declaration, alias.ty)),
                _ => None,
            },
            _ => None,
        };
        if let Some((alias, aliased)) = alias {
            let inner = self.instantiated(alias, aliased, returned);
            return match inner {
                Returned::Parameter(_) | Returned::FutureOrParameter(_)
                    if self.type_parameters_of(alias).is_empty() =>
                {
                    Returned::Other
                }
                Returned::Parameter(_) | Returned::FutureOrParameter(_) => Returned::Unknown,
                known => known,
            };
        }
        let argument = self
            .type_arguments_of(ty)
            .get(index)
            .map_or(Returned::Other, |&argument| {
                self.kind_of_return(owner, argument)
            });
        match argument {
            _ if !is_wrapped => argument,
            Returned::Void => Returned::FutureOrVoid,
            Returned::Parameter(index) => Returned::FutureOrParameter(index),
            Returned::Unknown => Returned::Unknown,
            _ => Returned::Other,
        }
    }

    fn has_open_arguments(&self, owner: NodeId, ty: NodeId) -> bool {
        self.type_arguments_of(ty)
            .iter()
            .any(|&argument| self.kind_of_return(owner, argument) != Returned::Other)
    }

    pub(super) fn overrides(&mut self, member: NodeId, name: &'a str) -> Result<Option<bool>> {
        let ast = self.ast;
        if self.has_core_annotation(member, "override") {
            return Ok(Some(true));
        }
        let is_static = matches!(ast.node(member), Node::MethodDeclaration(method)
            if method.modifier_keyword.is_some());
        let Some(owner) = self.owner(member).filter(|_| !is_static) else {
            return Ok(Some(false));
        };
        Ok(match self.overridden(owner, name, Kind::Read)?.is_there {
            Answer::No => Some(false),
            Answer::Unknown => None,
            Answer::Yes => Some(true),
        })
    }

    pub(super) fn is_error(&mut self, ty: NodeId) -> Result<Option<bool>> {
        let ast = self.ast;
        let class = match self.supertype(ty)? {
            Supertype::Core(name) => return Ok(Some(ERRORS.contains(&name))),
            Supertype::Class(class) => class,
            Supertype::Unknown => {
                let is_known = match ast.node(ty) {
                    Node::NamedType(named) => {
                        let name = ast.lexeme(named.name);
                        name == "dynamic" && self.resolve(ty, name).is_none()
                    }
                    _ => true,
                };
                return Ok(is_known.then_some(false));
            }
        };
        if let Some(&known) = self.inheritance.errors.get(&class) {
            return Ok(known);
        }
        self.check_time()?;
        _ = self.inheritance.errors.insert(class, Some(false));
        let types = match ast.node(class) {
            Node::ExtensionTypeDeclaration(_) => {
                let represented = self.parameters(self.primary_parameters(class));
                represented
                    .first()
                    .and_then(|only| only.ty)
                    .into_iter()
                    .collect()
            }
            _ => self.supertypes(class).collect::<Vec<_>>(),
        };
        let mut answer = Some(false);
        for ty in types {
            match self.is_error(ty)? {
                Some(true) => {
                    answer = Some(true);
                    break;
                }
                Some(false) => {}
                None => answer = None,
            }
        }
        _ = self.inheritance.errors.insert(class, answer);
        Ok(answer)
    }
}

use super::Linter;
use super::declarations::Field;
use super::scope::{self, Declaration};
use crate::ast::{FormalParameterList, GenericFunctionType, Node, NodeId, RecordTypeAnnotation};
use crate::token::TokenId;

pub(super) const MOST_ALIASES: usize = 100;
const MOST_TYPE_STEPS: u32 = 200;
const MOST_SUPERCLASSES: usize = 100;
const TYPED_BY_OBJECT: [&str; 2] = ["hashCode", "runtimeType"];
const BOUNDED: [&str; 2] = ["Expando", "WeakReference"];
const DYNAMIC: &str = "dynamic";

#[derive(Clone, Copy, Debug)]
pub(super) enum Type {
    Written(NodeId),
    Core(&'static str),
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Formal {
    Known(Type),
    Public,
    Elsewhere,
    Unknown,
}

fn all(answers: impl IntoIterator<Item = Option<bool>>) -> Option<bool> {
    let mut all = Some(true);
    for answer in answers {
        match answer {
            Some(true) => {}
            Some(false) => return Some(false),
            None => all = None,
        }
    }
    all
}

impl Type {
    pub(super) const DYNAMIC: Self = Self::Core(DYNAMIC);
}

impl Linter<'_> {
    fn is_class(&self, ty: NodeId) -> bool {
        let ast = self.ast;
        let Node::NamedType(named) = ast.node(ty) else {
            return true;
        };
        if named.import_prefix.is_some() {
            return false;
        }
        let name = ast.lexeme(named.name);
        match self.resolve(ty, name) {
            Some(Declaration::TypeParameter(_)) => true,
            Some(Declaration::TopLevel(declaration, _)) => !matches!(
                ast.node(declaration),
                Node::GenericTypeAlias(_) | Node::FunctionTypeAlias(_)
            ),
            None => matches!(name, DYNAMIC | "void" | "Never") || self.core_type(name).is_some(),
            _ => false,
        }
    }

    pub(super) fn is_alias(&self, ty: NodeId) -> bool {
        let ast = self.ast;
        matches!(ast.node(ty), Node::NamedType(named)
            if named.import_prefix.is_none()
                && matches!(self.resolve(ty, ast.lexeme(named.name)),
                    Some(Declaration::TopLevel(declaration, _))
                        if matches!(ast.node(declaration), Node::GenericTypeAlias(_))))
    }

    pub(super) fn expanded(&self, mut ty: NodeId) -> (NodeId, bool) {
        let ast = self.ast;
        let mut is_nullable = false;
        for _ in 0..MOST_ALIASES {
            let named = match ast.node(ty) {
                Node::NamedType(named) => named,
                Node::GenericFunctionType(function) => {
                    return (ty, is_nullable || function.question.is_some());
                }
                Node::RecordTypeAnnotation(record) => {
                    return (ty, is_nullable || record.question.is_some());
                }
                _ => break,
            };
            is_nullable |= named.question.is_some();
            if named.import_prefix.is_some() {
                break;
            }
            let Some(Declaration::TopLevel(declaration, _)) =
                self.resolve(ty, ast.lexeme(named.name))
            else {
                break;
            };
            let Node::GenericTypeAlias(alias) = ast.node(declaration) else {
                break;
            };
            if alias.type_parameters.is_none() {
                if named.type_arguments.is_some() {
                    break;
                }
                ty = alias.ty;
                continue;
            }
            let (aliased, is_optional) = self.expanded_alias(declaration, alias.ty);
            let next = match self.parameter_position(declaration, aliased) {
                Some(place) => self.type_arguments_of(ty).get(place).copied(),
                None => Some(aliased).filter(|&aliased| !self.has_type_parameter(aliased)),
            };
            let Some(next) = next else {
                break;
            };
            is_nullable |= is_optional;
            ty = next;
        }
        (ty, is_nullable)
    }

    fn expanded_alias(&self, alias: NodeId, aliased: NodeId) -> (NodeId, bool) {
        if let Some(&known) = self.aliases.borrow().get(&alias) {
            return known;
        }
        _ = self.aliases.borrow_mut().insert(alias, (aliased, false));
        let found = self.expanded(aliased);
        _ = self.aliases.borrow_mut().insert(alias, found);
        found
    }

    fn parameter_position(&self, alias: NodeId, ty: NodeId) -> Option<usize> {
        let Node::NamedType(named) = self.ast.node(ty) else {
            return None;
        };
        match self.resolve(ty, self.ast.lexeme(named.name))? {
            Declaration::TypeParameter(parameter) => self.position_of(alias, parameter),
            _ => None,
        }
    }

    pub(super) fn is_plain(&self, ty: NodeId, name: &str) -> bool {
        matches!(self.ast.node(ty), Node::NamedType(named)
            if named.import_prefix.is_none()
                && named.type_arguments.is_none()
                && self.ast.lexeme(named.name) == name)
            && self.resolve(ty, name).is_none()
            && !self.is_replaced(name)
    }

    pub(super) fn is_dynamic(&self, ty: Option<Type>) -> Option<bool> {
        match ty {
            None => Some(true),
            Some(Type::Core(name)) => Some(name == DYNAMIC),
            Some(Type::Written(ty)) => {
                let (ty, _) = self.expanded(ty);
                let is_dynamic = self.is_plain(ty, DYNAMIC);
                (is_dynamic || self.is_class(ty)).then_some(is_dynamic)
            }
        }
    }

    pub(super) fn takes_everything(&self, ty: Type) -> Option<bool> {
        self.is_kind(ty, |ty, is_nullable| {
            self.is_plain(ty, DYNAMIC)
                || self.is_plain(ty, "void")
                || is_nullable && self.is_plain(ty, "Object")
        })
    }

    pub(super) fn takes_null(&self, ty: Type) -> Option<bool> {
        self.is_kind(ty, |ty, is_nullable| {
            is_nullable
                || self.is_plain(ty, DYNAMIC)
                || self.is_plain(ty, "void")
                || self.is_plain(ty, "Null")
        })
    }

    pub(super) fn can_be_a_function(&self, ty: Type) -> Option<bool> {
        if let Type::Core(_) = ty {
            return Some(false);
        }
        self.is_kind(ty, |ty, _| {
            matches!(self.ast.node(ty), Node::GenericFunctionType(_))
                || self.is_plain(ty, "Function")
        })
    }

    pub(super) fn can_be_converted(&self, ty: Type) -> bool {
        let Type::Written(ty) = ty else {
            return false;
        };
        let (ty, _) = self.expanded(ty);
        match self.ast.node(ty) {
            Node::GenericFunctionType(function) => function.type_parameters.is_some(),
            Node::NamedType(named) => {
                let name = self.ast.lexeme(named.name);
                let is_core = named.import_prefix.is_none()
                    && self.resolve(ty, name).is_none()
                    && (matches!(name, "void" | "Never") || self.core_type(name).is_some());
                !is_core
            }
            _ => false,
        }
    }

    pub(super) fn is_kind(&self, ty: Type, is_this: impl Fn(NodeId, bool) -> bool) -> Option<bool> {
        let mut ty = match ty {
            Type::Written(ty) => ty,
            Type::Core(name) => return Some(name == DYNAMIC),
        };
        let mut is_nullable = false;
        for _ in 0..MOST_ALIASES {
            let (known, is_optional) = self.expanded(ty);
            is_nullable |= is_optional;
            if is_this(known, is_nullable) {
                return Some(true);
            }
            let Node::NamedType(named) = self.ast.node(known) else {
                return Some(false);
            };
            let is_wrapped = named.import_prefix.is_none()
                && self.ast.lexeme(named.name) == "FutureOr"
                && self.resolve(known, "FutureOr").is_none();
            if !is_wrapped {
                return self.is_class(known).then_some(false);
            }
            match named.type_arguments.map(|list| self.types_in(list)) {
                Some(&[value]) => ty = value,
                _ => return Some(true),
            }
        }
        None
    }

    pub(super) fn same_type(&self, left: Type, right: Type) -> Option<bool> {
        self.type_steps.set(MOST_TYPE_STEPS);
        self.same(left, right)
    }

    pub(super) fn same_parameter_lists(&self, left: NodeId, right: NodeId) -> Option<bool> {
        self.type_steps.set(MOST_TYPE_STEPS);
        match (self.ast.node(left), self.ast.node(right)) {
            (Node::FormalParameterList(left), Node::FormalParameterList(right)) => {
                self.same_parameters(left, right)
            }
            _ => None,
        }
    }

    fn same(&self, left: Type, right: Type) -> Option<bool> {
        match (left, right) {
            (Type::Core(left), Type::Core(right)) => Some(left == right),
            (Type::Written(left), Type::Written(right)) => self.same_written(left, right),
            (Type::Core(name), Type::Written(ty)) | (Type::Written(ty), Type::Core(name)) => {
                let (ty, is_nullable) = self.expanded(ty);
                let is_same = self.is_plain(ty, name) && (!is_nullable || name == DYNAMIC);
                (is_same || self.is_class(ty)).then_some(is_same)
            }
        }
    }

    pub(super) fn is_same_or_nullable(&self, wide: Type, narrow: Type) -> bool {
        if let (Type::Written(wide), Type::Written(narrow)) = (wide, narrow) {
            let wide = self.type_text(wide);
            if wide.strip_suffix(" ?") == Some(&self.type_text(narrow)) {
                return true;
            }
        }
        self.same_type(wide, narrow) == Some(true)
    }

    fn same_written(&self, left: NodeId, right: NodeId) -> Option<bool> {
        self.type_steps.set(self.type_steps.get().checked_sub(1)?);
        let ast = self.ast;
        let (left, is_left_nullable) = self.expanded(left);
        let (right, is_right_nullable) = self.expanded(right);
        let are_classes = self.is_class(left) && self.is_class(right);
        if is_left_nullable != is_right_nullable {
            let are_both = |name| self.is_plain(left, name) && self.is_plain(right, name);
            if are_both(DYNAMIC) || are_both("Null") {
                return Some(true);
            }
            let is_null = |ty| self.is_plain(ty, "Never") || self.is_plain(ty, "Null");
            return (are_classes && !is_null(left) && !is_null(right)).then_some(false);
        }
        let is_same = match (ast.node(left), ast.node(right)) {
            (Node::NamedType(one), Node::NamedType(other)) => {
                let prefix = |prefix: Option<NodeId>| prefix.map(|prefix| ast.text(prefix));
                let name = ast.lexeme(one.name);
                if name == ast.lexeme(other.name)
                    && prefix(one.import_prefix) == prefix(other.import_prefix)
                    && self.resolve(left, name) == self.resolve(right, name)
                {
                    self.same_arguments(left, one.type_arguments, other.type_arguments)
                } else {
                    Some(false)
                }
            }
            (Node::GenericFunctionType(one), Node::GenericFunctionType(other)) => {
                return self.same_function(one, other);
            }
            (Node::RecordTypeAnnotation(one), Node::RecordTypeAnnotation(other)) => {
                return self.same_record(one, other);
            }
            _ => Some(false),
        };
        is_same.filter(|is_same| *is_same || are_classes)
    }

    fn types_in(&self, arguments: NodeId) -> &[NodeId] {
        match self.ast.node(arguments) {
            Node::TypeArgumentList(list) => self.ast.list(list.arguments),
            _ => &[],
        }
    }

    fn same_arguments(
        &self,
        class: NodeId,
        left: Option<NodeId>,
        right: Option<NodeId>,
    ) -> Option<bool> {
        let (left, right) = match (left, right) {
            (None, None) => return Some(true),
            (Some(left), Some(right)) => (self.types_in(left), self.types_in(right)),
            (Some(only), None) | (None, Some(only)) => {
                let Node::NamedType(named) = self.ast.node(class) else {
                    return None;
                };
                let name = self.ast.lexeme(named.name);
                let is_core = self.resolve(class, name).is_none() && !BOUNDED.contains(&name);
                let types = self.types_in(only).iter();
                let are_dynamic = all(types.map(|&ty| self.is_dynamic(Some(Type::Written(ty)))));
                return are_dynamic.filter(|_| is_core && self.is_class(class));
            }
        };
        if left.len() != right.len() {
            return Some(false);
        }
        all(left
            .iter()
            .zip(right)
            .map(|(&left, &right)| self.same_written(left, right)))
    }

    fn same_optional(&self, left: Option<NodeId>, right: Option<NodeId>) -> Option<bool> {
        let written = |ty: Option<NodeId>| ty.map_or(Type::DYNAMIC, Type::Written);
        self.same(written(left), written(right))
    }

    fn same_function(
        &self,
        left: &GenericFunctionType,
        right: &GenericFunctionType,
    ) -> Option<bool> {
        let ast = self.ast;
        if left.type_parameters.is_some() || right.type_parameters.is_some() {
            let text = |function: &GenericFunctionType| {
                let list = function.type_parameters.map(|list| self.type_text(list));
                let returned = function.return_type.map(|ty| self.type_text(ty));
                (list, returned, self.type_text(function.parameters))
            };
            return (text(left) == text(right)).then_some(true);
        }
        let (Node::FormalParameterList(from), Node::FormalParameterList(to)) =
            (ast.node(left.parameters), ast.node(right.parameters))
        else {
            return None;
        };
        all([
            self.same_optional(left.return_type, right.return_type),
            self.same_parameters(from, to),
        ])
    }

    fn same_parameters(
        &self,
        left: &FormalParameterList,
        right: &FormalParameterList,
    ) -> Option<bool> {
        let ast = self.ast;
        let read = |list: &FormalParameterList| {
            let mut found = Vec::new();
            for &parameter in ast.list(list.parameters) {
                let Node::RegularFormalParameter(parameter) = ast.node(parameter) else {
                    return None;
                };
                if parameter.function_typed_suffix.is_some() {
                    return None;
                }
                let name = parameter.name.filter(|_| parameter.kind.is_named());
                let name = name.map(|name| ast.lexeme(name));
                found.push((name, parameter.kind, parameter.ty));
            }
            found.sort_by_key(|(name, _, _)| *name);
            Some(found)
        };
        let (left, right) = (read(left)?, read(right)?);
        if left.len() != right.len() {
            return Some(false);
        }
        all(left.iter().zip(&right).map(|(left, right)| {
            if (left.0, left.1) == (right.0, right.1) {
                self.same_optional(left.2, right.2)
            } else {
                Some(false)
            }
        }))
    }

    fn same_record(
        &self,
        left: &RecordTypeAnnotation,
        right: &RecordTypeAnnotation,
    ) -> Option<bool> {
        let ast = self.ast;
        let read = |record: &RecordTypeAnnotation| {
            let mut found = Vec::new();
            for &field in ast.list(record.positional_fields) {
                if let Node::RecordTypeAnnotationPositionalField(field) = ast.node(field) {
                    found.push((None, field.ty));
                }
            }
            if let Some(Node::RecordTypeAnnotationNamedFields(fields)) =
                record.named_fields.map(|fields| ast.node(fields))
            {
                for &field in ast.list(fields.fields) {
                    if let Node::RecordTypeAnnotationNamedField(field) = ast.node(field) {
                        found.push((Some(ast.lexeme(field.name)), field.ty));
                    }
                }
            }
            found.sort_by_key(|(name, _)| *name);
            found
        };
        let (left, right) = (read(left), read(right));
        if left.len() != right.len() {
            return Some(false);
        }
        all(left.iter().zip(&right).map(|(left, right)| {
            if left.0 == right.0 {
                self.same_written(left.1, right.1)
            } else {
                Some(false)
            }
        }))
    }

    pub(super) fn type_text(&self, ty: NodeId) -> String {
        let ast = self.ast;
        let mut token = ast.begin(ty);
        let end = ast.end(ty);
        let mut text = ast.lexeme(token).to_owned();
        while token != end {
            token = ast.next(token);
            text.push(' ');
            text.push_str(ast.lexeme(token));
        }
        text
    }

    pub(super) fn field_type(&self, field: &Field) -> Formal {
        let ast = self.ast;
        let Node::VariableDeclarationList(list) = ast.node(field.list) else {
            return Formal::Unknown;
        };
        if let Some(ty) = list.ty {
            return Formal::Known(Type::Written(ty));
        }
        if self.can_inherit_a_type(field, ast.lexeme(field.name)) {
            return Formal::Unknown;
        }
        let Some(value) = field.initializer else {
            return Formal::Known(Type::DYNAMIC);
        };
        let ty = match ast.node(value) {
            Node::IntegerLiteral(_) => "int",
            Node::DoubleLiteral(_) => "double",
            Node::BooleanLiteral(_) => "bool",
            Node::NullLiteral(_) => DYNAMIC,
            Node::ListLiteral(_) | Node::SetOrMapLiteral(_) | Node::FunctionExpression(_) => {
                return Formal::Public;
            }
            _ if ast.is_string_literal(value) => "String",
            _ => return Formal::Unknown,
        };
        Formal::Known(Type::Core(ty))
    }

    pub(super) fn can_inherit_a_type(&self, field: &Field, name: &str) -> bool {
        TYPED_BY_OBJECT.contains(&name) || self.has_supertypes(field)
    }

    fn has_supertypes(&self, field: &Field) -> bool {
        let ast = self.ast;
        let owner = ast.parent(field.list);
        let owner = owner.and_then(|field| ast.parent(ast.parent(field)?));
        match owner.map(|owner| ast.node(owner)) {
            Some(Node::ClassDeclaration(class)) => {
                class.extends_clause.is_some()
                    || class.with_clause.is_some()
                    || class.implements_clause.is_some()
            }
            Some(Node::MixinDeclaration(mixin)) => {
                mixin.on_clause.is_some() || mixin.implements_clause.is_some()
            }
            Some(Node::EnumDeclaration(declaration)) => {
                declaration.with_clause.is_some() || declaration.implements_clause.is_some()
            }
            _ => false,
        }
    }

    pub(super) fn formal(&self, node: NodeId) -> Formal {
        let formal = self.declared(node, MOST_SUPERCLASSES);
        match (self.ast.node(node), formal) {
            (Node::SuperFormalParameter(_), Formal::Known(Type::Written(ty)))
                if self.has_type_parameter(ty) =>
            {
                Formal::Unknown
            }
            _ => formal,
        }
    }

    fn declared(&self, node: NodeId, steps: usize) -> Formal {
        let ast = self.ast;
        let written = |ty: Option<NodeId>| Formal::Known(ty.map_or(Type::DYNAMIC, Type::Written));
        let Some((list, constructor)) = ast
            .parent(node)
            .and_then(|list| Some((list, ast.parent(list)?)))
        else {
            return Formal::Unknown;
        };
        match ast.node(node) {
            Node::RegularFormalParameter(formal) => written(formal.ty),
            Node::FieldFormalParameter(formal) => {
                if let Some(ty) = self.represented_type(constructor, formal.name) {
                    return written(Some(ty));
                }
                self.field(constructor, formal.name)
                    .map_or(Formal::Unknown, |field| self.field_type(&field))
            }
            Node::SuperFormalParameter(formal) => {
                if self.is_superclass_elsewhere(constructor) {
                    return Formal::Elsewhere;
                }
                let Some(target) = self.super_parameter(constructor, list, node, formal.name)
                else {
                    return Formal::Unknown;
                };
                let (ty, suffix) = match ast.node(target) {
                    Node::RegularFormalParameter(target) => {
                        (target.ty, target.function_typed_suffix)
                    }
                    Node::FieldFormalParameter(target) => (target.ty, target.function_typed_suffix),
                    Node::SuperFormalParameter(target) => (target.ty, target.function_typed_suffix),
                    _ => return Formal::Unknown,
                };
                if suffix.is_some() {
                    Formal::Public
                } else if ty.is_some()
                    || matches!(ast.node(target), Node::RegularFormalParameter(_))
                {
                    written(ty)
                } else {
                    match steps.checked_sub(1) {
                        Some(steps) => self.declared(target, steps),
                        None => Formal::Unknown,
                    }
                }
            }
            _ => Formal::Unknown,
        }
    }

    pub(super) fn has_type_parameter(&self, ty: NodeId) -> bool {
        let ast = self.ast;
        let mut is_found = false;
        scope::walk(ast, ty, &mut |node| {
            is_found |= matches!(ast.node(node), Node::NamedType(named)
                if matches!(self.resolve(node, ast.lexeme(named.name)),
                    Some(Declaration::TypeParameter(_))));
        });
        is_found
    }

    fn represented_type(&self, constructor: NodeId, name: TokenId) -> Option<NodeId> {
        let ast = self.ast;
        let owner = ast.node(ast.parent(ast.parent(constructor)?)?);
        let Node::ExtensionTypeDeclaration(declaration) = owner else {
            return None;
        };
        let Node::PrimaryConstructorDeclaration(primary) = ast.node(declaration.name_part) else {
            return None;
        };
        self.parameters(Some(primary.formal_parameters))
            .iter()
            .find(|field| ast.lexeme(field.name) == ast.lexeme(name) && !field.is_function)?
            .ty
    }

    pub(super) fn field(&self, constructor: NodeId, name: TokenId) -> Option<Field> {
        let owner = match self.ast.node(constructor) {
            Node::PrimaryConstructorDeclaration(_) => self.ast.parent(constructor),
            _ => self.owner(constructor),
        };
        self.field_named(owner?, self.ast.lexeme(name))
    }

    pub(super) fn superclass(&self, constructor: NodeId) -> Option<NodeId> {
        let ast = self.ast;
        let class = match ast.node(constructor) {
            Node::PrimaryConstructorDeclaration(_) => ast.parent(constructor)?,
            _ => ast.parent(ast.parent(constructor)?)?,
        };
        let Node::ClassDeclaration(class) = ast.node(class) else {
            return None;
        };
        match ast.node(class.extends_clause?) {
            Node::ExtendsClause(clause) => Some(clause.superclass),
            _ => None,
        }
    }

    fn is_superclass_elsewhere(&self, constructor: NodeId) -> bool {
        let ast = self.ast;
        let superclass = self.superclass(constructor).map(|class| ast.node(class));
        let Some(Node::NamedType(superclass)) = superclass else {
            return false;
        };
        superclass.import_prefix.is_some()
            || self.top_level(ast.lexeme(superclass.name)).is_none() && !self.has_parts()
    }

    pub(super) fn super_parameter(
        &self,
        constructor: NodeId,
        list: NodeId,
        node: NodeId,
        name: TokenId,
    ) -> Option<NodeId> {
        let ast = self.ast;
        let Node::NamedType(superclass) = ast.node(self.superclass(constructor)?) else {
            return None;
        };
        let class = self.top_level(ast.lexeme(superclass.name))?;
        let Node::ClassDeclaration(superclass) = ast.node(class) else {
            return None;
        };
        let initializers = match ast.node(constructor) {
            Node::ConstructorDeclaration(constructor) => ast.list(constructor.initializers),
            _ => match self.primary_body(constructor).map(|body| ast.node(body)) {
                Some(Node::PrimaryConstructorBody(body)) => ast.list(body.initializers),
                _ => &[],
            },
        };
        let called = initializers
            .iter()
            .find_map(|&initializer| match ast.node(initializer) {
                Node::SuperConstructorInvocation(call) => call.constructor_name,
                _ => None,
            });
        let called = called
            .map(|name| ast.text(name))
            .filter(|name| *name != "new");
        let is_called = |name: Option<TokenId>| {
            name.map(|name| ast.lexeme(name))
                .filter(|name| *name != "new")
                == called
        };
        let primary = match ast.node(superclass.name_part) {
            Node::PrimaryConstructorDeclaration(primary) => {
                let name = primary.constructor_name.map(|name| ast.node(name));
                let name = match name {
                    Some(Node::PrimaryConstructorName(name)) => Some(name.name),
                    _ => None,
                };
                is_called(name).then_some(primary.formal_parameters)
            }
            _ => None,
        };
        let parameters = primary.or_else(|| {
            let members = self.members_named(class, called.unwrap_or("new"));
            members.iter().find_map(|&member| match ast.node(member) {
                Node::ConstructorDeclaration(constructor) => Some(constructor.parameters),
                _ => None,
            })
        })?;
        if self.is_named_parameter(node) {
            return self
                .parameter_named(parameters, ast.lexeme(name))
                .filter(|&parameter| self.is_named_parameter(parameter));
        }
        self.parameter_of_super(list, node, parameters)
    }
}

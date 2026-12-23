mod call;
mod constant;
mod declared;
mod executables;
mod expr;
mod infer;
mod mirror;
mod model;
mod names;
mod ops;
mod queries;
mod role;
mod scope;
mod signature;
mod simulated;
mod source;
pub mod table;
#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::rc::Rc;

pub use constant::{Constant, Folded};
pub use executables::{Executable, Flow};
pub use expr::ContextKind;
pub use model::{ClassId, FieldId, MethodId, Sig, Ty, access};
pub use queries::Symbol;
pub use scope::{Scope, Variable};
pub use source::dotted;

use super::super::File;
use crate::ast::{Data, Id};
use expr::Context;
use model::{Engine, Map, State};
use role::Role;
use scope::Meaning;
use source::variable_node;

#[derive(Debug, Default)]
pub struct Cell<'s>(std::cell::OnceCell<Box<RefCell<State<'s>>>>);

#[derive(Debug, Clone, Copy)]
pub struct Types<'a, 's> {
    file: &'a File<'s>,
    state: &'a RefCell<State<'s>>,
}

#[derive(Debug, Clone)]
pub struct Invocation {
    pub sig: Rc<Sig>,
    pub is_failed: bool,
    pub is_varargs: bool,
    pub is_unchecked: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameKind {
    Variable,
    Type,
    Unresolved,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldInfo {
    pub owner: ClassId,
    pub name: String,
    pub flags: u32,
    pub declaration: Option<Id>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MethodInfo {
    pub owner: ClassId,
    pub name: String,
    pub flags: u32,
    pub declaration: Option<Id>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassInfo {
    pub binary: String,
    pub canonical: Option<String>,
    pub simple: String,
    pub package: String,
    pub flags: u32,
    pub is_unresolved: bool,
}

impl<'s> Cell<'s> {
    pub fn types<'a>(&'a self, file: &'a File<'s>) -> Types<'a, 's> {
        let state = self.0.get_or_init(|| {
            let mut state = State::new(source::collect(file));
            let mut engine = Engine {
                file,
                state: &mut state,
            };
            engine.prepare();
            Box::new(RefCell::new(state))
        });
        Types { file, state }
    }
}

impl<'s> Types<'_, 's> {
    fn with<T>(self, run: impl FnOnce(&mut Engine<'_, 's>) -> T) -> T {
        let mut state = self.state.borrow_mut();
        let mut engine = Engine {
            file: self.file,
            state: &mut state,
        };
        run(&mut engine)
    }

    fn resolved<T>(self, run: impl FnOnce(&mut Engine<'_, 's>) -> T) -> T {
        self.with(|engine| {
            engine.resolve_names();
            run(engine)
        })
    }

    #[must_use]
    pub fn is_expression(self, node: Id) -> bool {
        self.with(|engine| engine.source.is_expression(node))
    }

    #[must_use]
    pub fn is_type(self, node: Id) -> bool {
        self.with(|engine| engine.source.role_of(node) == Role::Type)
    }

    #[must_use]
    pub fn name_kind(self, node: Id) -> NameKind {
        self.with(|engine| engine.name_kind(node))
    }

    #[must_use]
    pub fn reference(self, name: Id) -> Option<Variable> {
        self.resolved(|engine| engine.reference(name))
    }

    #[must_use]
    pub fn declaration(self, name: Id) -> Option<Id> {
        self.resolved(|engine| {
            let variable = engine.reference(name)?;
            engine.declaration_of(variable)
        })
    }

    #[must_use]
    pub fn usages(self, variable: Id) -> Rc<[Id]> {
        self.resolved(|engine| {
            engine
                .usages
                .get(&variable)
                .map_or_else(|| Rc::from([]), Rc::clone)
        })
    }

    #[must_use]
    pub fn type_of(self, node: Id) -> Ty {
        self.resolved(|engine| {
            let found = engine.any_type(node);
            found.unwrap_or_else(|| engine.typed(node, 0))
        })
    }

    #[must_use]
    pub fn call(self, node: Id) -> Invocation {
        self.resolved(|engine| {
            let call = engine.call_of(node);
            Invocation {
                is_failed: call.is_failed,
                is_varargs: call.is_varargs(),
                is_unchecked: call.is_unchecked,
                sig: call.sig,
            }
        })
    }

    #[must_use]
    pub fn function(self, node: Id) -> Rc<Sig> {
        self.resolved(|engine| engine.function_of_node(node))
    }

    #[must_use]
    pub fn conversion(self, node: Id) -> (ContextKind, Option<Ty>) {
        self.resolved(|engine| match engine.context_of(node, false, false) {
            Context::Missing => (ContextKind::Missing, None),
            Context::Regular(kind, ty) => (kind, Some(ty)),
            Context::Argument { call, arg } => {
                (ContextKind::Invocation, engine.formal_of(call, arg))
            }
        })
    }

    #[must_use]
    pub fn receiver_class(self, enclosing: ClassId, declaring: ClassId) -> Option<ClassId> {
        self.with(|engine| engine.receiver_class(enclosing, declaring))
    }

    #[must_use]
    pub fn accepts_reference(self, lambda: Id, call: Id) -> bool {
        self.resolved(|engine| engine.accepts_reference(lambda, call))
    }

    #[must_use]
    pub fn constant(self, node: Id) -> Option<Folded> {
        self.resolved(|engine| engine.fold(node))
    }

    #[must_use]
    pub fn overridden(self, method: Id) -> Option<Rc<Sig>> {
        self.with(|engine| engine.override_of(method))
    }

    #[must_use]
    pub fn is_a(self, node: Id, name: &str) -> bool {
        let ty = self.type_of(node);
        self.is_subtype_of(ty, name)
    }

    #[must_use]
    pub fn is_subtype_of(self, ty: Ty, name: &str) -> bool {
        self.with(|engine| engine.is_a(ty, name))
    }

    #[must_use]
    pub fn is_kind_of(self, ty: Ty, name: &str) -> bool {
        self.with(|engine| engine.is_exactly(ty, name) || engine.is_kind_of_class(ty, name))
    }

    #[must_use]
    pub fn is_exactly(self, ty: Ty, name: &str) -> bool {
        self.with(|engine| engine.is_exactly(ty, name))
    }

    #[must_use]
    pub fn is_assignable(self, from: Ty, to: Ty) -> bool {
        self.with(|engine| engine.is_subtype(from, to))
    }

    #[must_use]
    pub fn is_convertible(self, from: Ty, to: Ty) -> bool {
        self.with(|engine| engine.converts_boxing(from, to))
    }

    #[must_use]
    pub fn is_castable(self, from: Ty, to: Ty) -> bool {
        self.with(|engine| engine.converts_in_cast(from, to))
    }

    #[must_use]
    pub fn matches(self, call: Id, signature: &str) -> bool {
        self.resolved(|engine| engine.matches_call(call, signature))
    }

    #[must_use]
    pub fn is_unresolved(self, ty: Ty) -> bool {
        self.with(|engine| engine.is_unresolved_type(ty))
    }

    #[must_use]
    pub fn supertypes(self, ty: Ty) -> Rc<[Ty]> {
        self.with(|engine| engine.supertypes(ty))
    }

    #[must_use]
    pub fn declared_methods(self, class: ClassId) -> Vec<(MethodId, Vec<Ty>)> {
        self.with(|engine| {
            let methods = &engine.members(class).methods;
            let erased = |method: &MethodId| {
                let raw = engine.raw_sig(*method);
                let params = raw.params.iter().map(|ty| engine.erasure(*ty));
                (*method, params.collect())
            };
            methods.iter().map(erased).collect()
        })
    }

    #[must_use]
    pub fn component(self, ty: Ty) -> Option<Ty> {
        self.with(|engine| engine.component(ty))
    }

    #[must_use]
    pub fn arguments(self, ty: Ty) -> Rc<[Ty]> {
        self.with(|engine| engine.args(ty))
    }

    #[must_use]
    pub fn erasure(self, ty: Ty) -> Ty {
        self.with(|engine| engine.erasure(ty))
    }

    #[must_use]
    pub fn is_type_variable(self, ty: Ty) -> bool {
        self.with(|engine| engine.is_type_var(ty))
    }

    #[must_use]
    pub fn describe(self, ty: Ty) -> String {
        self.with(|engine| {
            let mut text = String::new();
            engine.write_type(&mut text, ty, 0);
            text
        })
    }

    #[must_use]
    pub fn describe_method(self, sig: &Sig) -> String {
        self.with(|engine| {
            let mut text = String::new();
            engine.write_sig(&mut text, sig);
            text
        })
    }

    #[must_use]
    pub fn canonical_name(self, ty: Ty) -> Option<String> {
        self.with(|engine| engine.canonical_name(ty))
    }

    #[must_use]
    pub fn class_of(self, ty: Ty) -> Option<ClassId> {
        self.with(|engine| engine.class_of(ty))
    }

    #[must_use]
    pub fn declared_class(self, node: Id) -> Option<ClassId> {
        self.with(|engine| engine.class_of_node(node))
    }

    #[must_use]
    pub fn class(self, class: ClassId) -> ClassInfo {
        self.with(|engine| {
            let is_unresolved = engine.is_unresolved(class);
            let class = engine.class(class);
            ClassInfo {
                binary: class.binary.to_string(),
                canonical: class.canonical.as_deref().map(str::to_owned),
                simple: class.simple.to_string(),
                package: class.package.to_string(),
                flags: class.flags,
                is_unresolved,
            }
        })
    }

    #[must_use]
    pub fn method(self, method: MethodId) -> MethodInfo {
        self.with(|engine| MethodInfo {
            declaration: engine.method_declaration(method),
            owner: engine.method(method).owner,
            name: engine.method_name(method),
            flags: engine.method(method).flags,
        })
    }

    #[must_use]
    pub fn field(self, field: FieldId) -> FieldInfo {
        self.with(|engine| FieldInfo {
            declaration: engine.field_declaration(field),
            owner: engine.field(field).owner,
            name: engine.field(field).name.to_string(),
            flags: engine.field(field).flags,
        })
    }

    #[must_use]
    pub fn named_class(self, node: Id) -> Option<(ClassId, bool)> {
        self.resolved(|engine| engine.named_class(node))
    }

    #[must_use]
    pub fn searched_type(self, node: Id) -> Option<Ty> {
        self.resolved(|engine| engine.searched_by(node))
    }

    #[must_use]
    pub fn is_same(self, left: Ty, right: Ty) -> bool {
        self.with(|engine| engine.same(left, right))
    }

    #[expect(
        clippy::unused_self,
        reason = "it reads as a method of the engine like its siblings"
    )]
    #[must_use]
    pub fn is_same_variable(self, left: Variable, right: Variable) -> bool {
        match (left, right) {
            (Variable::Field { field: left, .. }, Variable::Field { field: right, .. }) => {
                left == right
            }
            _ => left == right,
        }
    }

    #[must_use]
    pub fn is_same_method(self, left: &Sig, right: &Sig) -> bool {
        self.with(|engine| engine.is_same_sig(left, right))
    }

    #[must_use]
    pub fn declared_type(self, class: ClassId) -> Ty {
        self.with(|engine| engine.declaration(class))
    }

    #[must_use]
    pub fn find_class(self, canonical: &str) -> Option<ClassId> {
        self.with(|engine| engine.find_canonical(canonical))
    }

    #[must_use]
    pub fn find_binary(self, binary: &str) -> Option<ClassId> {
        self.with(|engine| engine.find_class(binary))
    }

    #[must_use]
    pub fn member_class(self, class: ClassId, name: &str) -> Option<ClassId> {
        self.with(|engine| engine.declared_class(class, name))
    }

    #[must_use]
    pub fn outer_class(self, class: ClassId) -> Option<ClassId> {
        self.with(|engine| engine.class(class).outer)
    }

    #[must_use]
    pub fn is_below(self, class: ClassId, above: ClassId) -> bool {
        self.with(|engine| {
            let class = engine.type_of(class, true);
            let above = engine.type_of(above, true);
            engine.is_kind_of(above, class, 0)
        })
    }

    #[must_use]
    pub fn is_variable_in_scope(self, at: Id, name: &'s str) -> bool {
        self.resolved(|engine| engine.find_variable(at, name).is_some())
    }

    #[must_use]
    pub fn type_scope(self, at: Id, name: &'s str) -> Option<(Scope, Vec<Ty>)> {
        self.resolved(|engine| engine.type_scope(at, name))
    }

    #[must_use]
    pub fn unit_scopes(self, name: &str, limit: usize) -> Vec<(Scope, Vec<Ty>)> {
        self.resolved(|engine| engine.unit_scopes(name, limit))
    }

    #[must_use]
    pub fn variable_scope(self, at: Id, name: &'s str) -> Option<(Scope, Vec<Variable>)> {
        self.resolved(|engine| engine.variable_scope(at, name))
    }

    #[must_use]
    pub fn method_scope(self, at: Id, name: &'s str, method: MethodId) -> Option<Scope> {
        self.resolved(|engine| engine.scope_of_method(at, name, method))
    }

    #[must_use]
    pub fn methods_in_scope(self, at: Id, name: &'s str) -> Vec<Rc<Sig>> {
        self.resolved(|engine| engine.methods_in_scope(at, name))
    }

    #[must_use]
    pub fn annotation(self, modifiers: Id, name: &str) -> Option<Id> {
        self.with(|engine| engine.find_annotation(modifiers, name))
    }
}

impl Engine<'_, '_> {
    fn name_kind(&mut self, node: Id) -> NameKind {
        if self.source.role_of(node) == Role::Type {
            return NameKind::Type;
        }
        if !self.source.is_expression(node) || !self.is_named_node(node) {
            return NameKind::Other;
        }
        if !self.is_name(node) {
            return NameKind::Variable;
        }
        if !self.is_qualifier(node) {
            return NameKind::Variable;
        }
        match self.expression_name(node) {
            Some(Meaning::Variable(_) | Meaning::Field) => NameKind::Variable,
            Some(Meaning::Class { .. } | Meaning::TypeVar(_)) => NameKind::Type,
            _ => NameKind::Unresolved,
        }
    }

    fn named_class(&mut self, node: Id) -> Option<(ClassId, bool)> {
        let found = if self.source.role_of(node) == Role::Type {
            let mut top = node;
            while let Some(above) = self.file.parent(top)
                && self.source.role_of(above) == Role::Type
                && matches!(
                    self.file.data(above),
                    Data::MemberSelect { .. }
                        | Data::ParameterizedType { .. }
                        | Data::AnnotatedType { .. }
                )
                && !self.is_argument(above, top)
            {
                top = above;
            }
            _ = self.type_of_node(top);
            self.names.get(&node).copied()
        } else {
            self.expression_name(node)
        };
        match found {
            Some(Meaning::Class { sym, qualified, .. }) => Some((sym, qualified)),
            _ => None,
        }
    }

    fn is_argument(&self, above: Id, node: Id) -> bool {
        match self.file.data(above) {
            Data::ParameterizedType { args, .. } => args.contains(&node),
            Data::AnnotatedType { annotations, .. } => annotations.contains(&node),
            _ => false,
        }
    }

    fn searched_by(&mut self, node: Id) -> Option<Ty> {
        let call = self.call_of(node);
        match self.file.data(node) {
            Data::MethodInvocation { .. } if call.is_missing() => None,
            Data::MethodInvocation { .. } => {
                if let Some(expr) = self.qualifier(node) {
                    Some(self.typed(expr, 0))
                } else {
                    let class = self.enclosing(node)?;
                    Some(self.declaration(class))
                }
            }
            Data::MemberReference { expr, .. } => {
                let expr = self.strip(*expr);
                let searched = self.typed(expr, 0);
                let is_completed = self.typed(node, 0) != Ty::UNKNOWN;
                let is_lost = is_completed && self.is_unresolved_type(searched);
                (!is_lost).then_some(searched)
            }
            _ => None,
        }
    }

    fn is_named_node(&self, node: Id) -> bool {
        matches!(self.file.data(node), Data::Identifier { name } | Data::MemberSelect { name, .. }
            if !matches!(*name, "this" | "super" | "class"))
    }

    fn declaration_of(&self, variable: Variable) -> Option<Id> {
        match variable {
            Variable::Local(node) => Some(node),
            Variable::Field { field, .. } => self.field_declaration(field),
        }
    }

    fn any_type(&mut self, node: Id) -> Option<Ty> {
        match self.file.data(node) {
            Data::Variable(_) => Some(self.variable_type(node)),
            _ if self.source.role_of(node) == Role::Type => Some(self.type_of_node(node)),
            Data::DeconstructionPattern { .. } => Some(self.record_pattern_type(node)),
            _ if self.source.is_expression(node) => Some(self.typed(node, 0)),
            _ => None,
        }
    }

    fn resolve_names(&mut self) {
        if self.is_settled {
            return;
        }
        self.is_settled = true;
        let mut found: Map<Id, Vec<Id>> = Map::default();
        let file = self.file;
        for (node, _) in file.nodes() {
            _ = self.any_type(node);
        }
        for (node, _) in file.nodes() {
            if self.name_kind(node) != NameKind::Variable {
                continue;
            }
            if let Some(variable) = self.reference(node)
                && let Some(declaration) = self.declaration_of(variable)
                && variable_node(file, declaration).is_some()
            {
                found.entry(declaration).or_default().push(node);
            }
        }
        self.usages = found
            .into_iter()
            .map(|(node, usages)| (node, usages.into()))
            .collect();
    }

    fn formal_of(&mut self, call: Id, arg: Id) -> Option<Ty> {
        let at = self.argument_index(call, arg)?;
        let call = self.call_of(call);
        if call.is_failed {
            return None;
        }
        self.formal(&call.sig, at, call.is_varargs())
    }
}

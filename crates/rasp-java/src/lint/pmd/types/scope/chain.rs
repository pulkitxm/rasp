use super::{Reachable, Variable};
use crate::ast::Id;
use crate::lint::pmd::types::model::{ClassId, Engine, FieldOrigin, MethodId, Sig, Ty};
use crate::lint::pmd::types::source::{FrameKind, Source};
use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    OnDemand,
    SamePackage,
    JavaLang,
    Single,
    SameFile,
    Member,
    Enclosing,
    Inherited,
    TypeParameter,
    Local,
}

pub(crate) type Group<T> = Option<(Scope, Vec<T>)>;

impl<'s> Engine<'_, 's> {
    pub(crate) fn type_scope(&mut self, at: Id, name: &'s str) -> Group<Ty> {
        let position = self.source.position(at);
        let span = Source::covering(&self.source.types, name, position);
        let mut frame = self.source.frame_of(at);
        while let Some(current) = self.source.frames.get(frame as usize).copied() {
            if let Some(span) = span.filter(|span| span.frame == frame) {
                return Some(match self.class_of_node(span.node) {
                    Some(class) => (Scope::Local, vec![self.declaration(class)]),
                    None => (Scope::TypeParameter, vec![self.type_parameter(span.node)]),
                });
            }
            if current.kind == FrameKind::Unit {
                return self.unit_scopes(name, 1).into_iter().next();
            }
            let class = Self::source_class(current.class);
            if current.kind != FrameKind::Itself {
                let vars = self.class_vars(class);
                if let Some(var) = self.var_named(&vars, name) {
                    return Some((Scope::TypeParameter, vec![var]));
                }
            }
            if current.kind == FrameKind::Body
                && let Some(found) = self.member_types(class, name)
            {
                return Some(found);
            }
            if self.class(class).simple == name && !self.is_anonymous(class) {
                let scope = if current.kind == FrameKind::Body {
                    Scope::Enclosing
                } else {
                    Scope::Member
                };
                return Some((scope, vec![self.declaration(class)]));
            }
            frame = current.parent;
        }
        None
    }

    fn member_types(&mut self, class: ClassId, name: &'s str) -> Group<Ty> {
        if let Some(found) = self.member_scopes.get(&(class, name)) {
            return found.clone();
        }
        let ty = self.declaration(class);
        let found = match self.declared_class(class, name) {
            Some(member) => Some((Scope::Member, vec![self.member_class_type(ty, member)])),
            None => {
                let inherited = self.inherited(class, &mut |engine, ty| engine.own_class(ty, name));
                (!inherited.is_empty()).then_some((Scope::Inherited, inherited))
            }
        };
        if found.is_some() || self.source.inner.is_empty() {
            drop(self.member_scopes.insert((class, name), found.clone()));
        }
        found
    }

    fn inherited<T: Copy + PartialEq>(
        &mut self,
        class: ClassId,
        find: &mut dyn FnMut(&mut Self, Ty) -> Reachable<T>,
    ) -> Vec<T> {
        let ty = self.declaration(class);
        let mut pending = self.direct_supertypes(ty);
        pending.reverse();
        let mut seen = Vec::new();
        let mut found = Vec::new();
        while let Some(next) = pending.pop() {
            if seen.contains(&next) {
                continue;
            }
            seen.push(next);
            if let Some((member, flags, owner)) = find(self, next) {
                if self.reaches(flags, owner, Some(class), true) && !found.contains(&member) {
                    found.push(member);
                }
                continue;
            }
            let above = self.direct_supertypes(next);
            pending.extend(above.into_iter().rev());
        }
        found
    }

    pub(crate) fn unit_scopes(&mut self, name: &str, limit: usize) -> Vec<(Scope, Vec<Ty>)> {
        let mut found = Vec::new();
        for step in 0..6 {
            if found.len() >= limit {
                break;
            }
            let (scope, types) = match step {
                0 => (Scope::SameFile, self.own_types(name)),
                1 => (Scope::Single, self.types_imported_statically(name)),
                2 => (Scope::Single, self.types_imported(name)),
                3 => {
                    let package = self.source.package.clone();
                    (Scope::SamePackage, self.type_in(&package, name))
                }
                4 => (Scope::JavaLang, self.type_in("java.lang", name)),
                _ => (Scope::OnDemand, self.types_on_demand(name)),
            };
            if !types.is_empty() {
                found.push((scope, types));
            }
        }
        found
    }

    fn own_types(&mut self, name: &str) -> Vec<Ty> {
        let own = self.unit_class(name);
        own.map(|class| self.declaration(class))
            .into_iter()
            .collect()
    }

    fn types_imported(&mut self, name: &str) -> Vec<Ty> {
        let mut found = Vec::new();
        for import in self.import_named(name, false) {
            let class = match self.find_canonical(&import) {
                Some(class) => class,
                None => self.missing_class(&import, 0),
            };
            found.push(self.declaration(class));
        }
        found
    }

    fn types_imported_statically(&mut self, name: &str) -> Vec<Ty> {
        let mut found = Vec::new();
        for class in self.static_imports(name, false) {
            found.extend(self.member_class(class, name, None));
        }
        found
    }

    fn type_in(&mut self, package: &str, name: &str) -> Vec<Ty> {
        let class = if package.is_empty() {
            self.find_class(name)
        } else {
            self.find_class(&format!("{package}.{name}"))
        };
        class
            .map(|class| self.declaration(class))
            .into_iter()
            .collect()
    }

    fn types_on_demand(&mut self, name: &str) -> Vec<Ty> {
        let imports = self.imports(false, true);
        if imports.is_empty() {
            let mut found = Vec::new();
            for class in self.static_imports(name, true) {
                found.extend(self.importable(class, &mut |engine, ty| engine.own_class(ty, name)));
            }
            return found;
        }
        for import in imports {
            if let Some(class) = self.find_canonical(&format!("{import}.{name}")) {
                let owner = self.class(class).outer.unwrap_or(class);
                let flags = self.class(class).flags;
                if self.reaches(flags, owner, None, false) {
                    return vec![self.declaration(class)];
                }
            }
        }
        Vec::new()
    }

    pub(crate) fn variable_scope(&mut self, at: Id, name: &'s str) -> Group<Variable> {
        let position = self.source.position(at);
        let span = Source::covering(&self.source.variables, name, position);
        let mut frame = self.source.frame_of(at);
        while let Some(current) = self.source.frames.get(frame as usize).copied() {
            if let Some(span) = span.filter(|span| span.frame == frame) {
                return Some((Scope::Local, vec![Variable::Local(span.node)]));
            }
            if current.kind == FrameKind::Unit {
                return self.imported_fields(name);
            }
            if current.kind == FrameKind::Body {
                let found = self.member_fields(Self::source_class(current.class), name);
                if found.is_some() {
                    return found;
                }
            }
            frame = current.parent;
        }
        None
    }

    fn member_fields(&mut self, class: ClassId, name: &str) -> Group<Variable> {
        let own = self
            .declared_field(class, name)
            .filter(|field| !matches!(self.field(*field).origin, FieldOrigin::Logger));
        if let Some(field) = own {
            let owner = self.declaration(class);
            return Some((Scope::Member, vec![Variable::Field { owner, field }]));
        }
        let found = self.inherited(class, &mut |engine, ty| {
            let (field, flags, owner) = engine.own_field(ty, name)?;
            Some((Variable::Field { owner: ty, field }, flags, owner))
        });
        (!found.is_empty()).then_some((Scope::Inherited, found))
    }

    fn imported_fields(&mut self, name: &str) -> Group<Variable> {
        for (scope, on_demand) in [(Scope::Single, false), (Scope::OnDemand, true)] {
            let mut all = Vec::new();
            for class in self.static_imports(name, on_demand) {
                let found = if on_demand {
                    self.importable(class, &mut |engine, ty| {
                        let (field, flags, owner) = engine.own_field(ty, name)?;
                        Some(((ty, field), flags, owner))
                    })
                } else {
                    self.member_field(class, name, None)
                };
                all.extend(found.map(|(owner, field)| Variable::Field { owner, field }));
            }
            if !all.is_empty() {
                return Some((scope, all));
            }
        }
        None
    }

    pub(crate) fn scope_of_method(
        &mut self,
        at: Id,
        name: &'s str,
        method: MethodId,
    ) -> Option<Scope> {
        let has = |found: &[Rc<Sig>]| found.iter().any(|sig| sig.sym == method);
        let mut frame = self.source.frame_of(at);
        while let Some(current) = self.source.frames.get(frame as usize).copied() {
            if current.kind == FrameKind::Body {
                let class = Self::source_class(current.class);
                if has(&self.methods_in_class(class, name)) {
                    return Some(Scope::Member);
                }
            }
            frame = current.parent;
        }
        if has(&self.imported_methods(name, false)) {
            return Some(Scope::Single);
        }
        has(&self.imported_methods(name, true)).then_some(Scope::OnDemand)
    }
}

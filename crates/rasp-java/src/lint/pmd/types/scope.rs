mod chain;

use std::mem::replace;
use std::rc::Rc;

use super::model::{
    ClassId, ClassTy, Engine, FieldId, FieldOrigin, MethodId, Origin, Shape, Sig, Ty, access,
};
use super::source::{
    FrameKind, NONE, Source, class_node, dotted, has_more_names, header_rank, rank,
};
use crate::ast::{Data, Id};

pub use chain::{Group, Scope};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variable {
    Local(Id),
    Field { owner: Ty, field: FieldId },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Meaning {
    Variable(Variable),
    Class {
        sym: ClassId,
        outer: Option<Ty>,
        qualified: bool,
    },
    TypeVar(Ty),
    Package,
    Field,
}

type Reachable<T> = Option<(T, u32, ClassId)>;

const LONGEST: usize = 64;

impl<'s> Engine<'_, 's> {
    pub fn class_at(&self, frame: u32) -> Option<ClassId> {
        self.source.body_class(frame).map(Self::source_class)
    }

    pub const fn source_class(index: u32) -> ClassId {
        ClassId(ClassId::STRING.0 + 1 + index)
    }

    pub fn class_of_node(&self, node: Id) -> Option<ClassId> {
        self.source.class_of(node).map(Self::source_class)
    }

    pub fn enclosing(&self, node: Id) -> Option<ClassId> {
        self.source
            .enclosing(self.file, node)
            .and_then(|class| self.class_of_node(class))
    }

    pub fn reaches(
        &mut self,
        flags: u32,
        owner: ClassId,
        site: Option<ClassId>,
        inherited: bool,
    ) -> bool {
        match flags & access::VISIBILITY {
            access::PUBLIC => true,
            access::PRIVATE => {
                site.is_some_and(|site| self.nest_root(site) == self.nest_root(owner))
            }
            access::PROTECTED if inherited => true,
            _ => *self.class(owner).package == *self.source.package,
        }
    }

    fn is_below(&mut self, sub: Option<ClassId>, sup: ClassId) -> bool {
        sub.is_some_and(|sub| {
            let sub = self.type_of(sub, true);
            self.as_super(sub, sup).is_some()
        })
    }

    fn first_member<T: Copy>(
        &mut self,
        ty: Ty,
        site: Option<ClassId>,
        inherited: bool,
        find: &mut dyn FnMut(&mut Self, Ty) -> Reachable<T>,
    ) -> Option<T> {
        let mut pending = self.direct_supertypes(ty);
        pending.reverse();
        let mut seen = Vec::new();
        while let Some(next) = pending.pop() {
            if seen.contains(&next) {
                continue;
            }
            seen.push(next);
            if let Some((found, flags, owner)) = find(self, next) {
                let below = inherited || self.is_below(site, owner);
                if self.reaches(flags, owner, site, below) {
                    return Some(found);
                }
                continue;
            }
            let above = self.direct_supertypes(next);
            pending.extend(above.into_iter().rev());
        }
        None
    }

    fn own_field(&mut self, ty: Ty, name: &str) -> Option<(FieldId, u32, ClassId)> {
        let class = self.class_of(ty)?;
        let field = self.declared_field(class, name)?;
        Some((field, self.field(field).flags, class))
    }

    pub fn member_field(
        &mut self,
        ty: Ty,
        name: &str,
        site: Option<ClassId>,
    ) -> Option<(Ty, FieldId)> {
        match self.shape(ty).clone() {
            Shape::Class(_) => {
                if let Some((field, ..)) = self.own_field(ty, name) {
                    return Some((ty, field));
                }
                self.first_member(ty, site, false, &mut |engine, ty| {
                    let (field, flags, owner) = engine.own_field(ty, name)?;
                    Some(((ty, field), flags, owner))
                })
            }
            Shape::Var(var) => {
                let upper = self.upper_bound(var);
                self.member_field(upper, name, site)
            }
            Shape::Inter { parts, .. } => parts
                .iter()
                .find_map(|part| self.member_field(*part, name, site)),
            Shape::Array(_) if name == "length" => Some((ty, FieldId::LENGTH)),
            _ => None,
        }
    }

    fn own_class(&mut self, ty: Ty, name: &str) -> Option<(Ty, u32, ClassId)> {
        let class = self.class_of(ty)?;
        let member = self.declared_class(class, name)?;
        if matches!(self.class(member).origin, Origin::Builder) {
            return None;
        }
        let flags = self.class(member).flags;
        Some((self.member_class_type(ty, member), flags, class))
    }

    pub fn member_class_type(&mut self, owner: Ty, member: ClassId) -> Ty {
        if self.has(member, access::STATIC) {
            let raw = self.is_raw(owner);
            self.type_of(member, raw)
        } else {
            self.select_inner(owner, member, &[])
        }
    }

    pub fn member_class(&mut self, ty: Ty, name: &str, site: Option<ClassId>) -> Option<Ty> {
        if let Some((found, ..)) = self.own_class(ty, name) {
            return Some(found);
        }
        self.first_member(ty, site, false, &mut |engine, ty| {
            engine.own_class(ty, name)
        })
    }

    pub fn field_sig_type(&mut self, owner: Ty, field: FieldId) -> Ty {
        let ty = self.field_type(field);
        let subst = self.param_subst(owner);
        if self.is_raw(owner) {
            let formals: Vec<Ty> = subst.iter().map(|(var, _)| *var).collect();
            if self.mentions(ty, &formals) {
                return self.erasure(ty);
            }
            return ty;
        }
        self.subst(ty, &subst)
    }

    pub fn find_variable(&mut self, at: Id, name: &'s str) -> Option<Variable> {
        let position = self.source.position(at);
        let span = Source::covering(&self.source.variables, name, position);
        let mut frame = self.source.frame_of(at);
        while let Some(current) = self.source.frames.get(frame as usize).copied() {
            if let Some(span) = span.filter(|span| span.frame == frame) {
                return Some(Variable::Local(span.node));
            }
            match current.kind {
                FrameKind::Body => {
                    let class = Self::source_class(current.class);
                    if let Some((owner, field)) = self.class_scope_field(class, name) {
                        return Some(Variable::Field { owner, field });
                    }
                }
                FrameKind::Unit => {
                    return self
                        .unit_field(name)
                        .map(|(owner, field)| Variable::Field { owner, field });
                }
                _ => {}
            }
            frame = current.parent;
        }
        None
    }

    fn class_scope_field(&mut self, class: ClassId, name: &'s str) -> Option<(Ty, FieldId)> {
        if let Some(found) = self.scope_fields.get(&(class, name)) {
            return *found;
        }
        let ty = self.declaration(class);
        let own = self
            .declared_field(class, name)
            .filter(|field| !matches!(self.field(*field).origin, FieldOrigin::Logger));
        let found = match own {
            Some(field) => Some((ty, field)),
            None => self.first_member(ty, Some(class), true, &mut |engine, ty| {
                let (field, flags, owner) = engine.own_field(ty, name)?;
                Some(((ty, field), flags, owner))
            }),
        };
        self.scope_fields.insert((class, name), found);
        found
    }

    fn imports(&self, is_static: bool, on_demand: bool) -> Vec<String> {
        let imports = self.source.imports.iter();
        imports
            .filter(|import| import.is_static == is_static && import.on_demand == on_demand)
            .map(|import| import.name.clone())
            .collect()
    }

    fn import_named(&self, name: &str, is_static: bool) -> Vec<String> {
        let imports = self.source.imports.iter();
        imports
            .filter(|import| import.is_static == is_static && !import.on_demand)
            .filter(|import| import.name.rsplit('.').next() == Some(name))
            .map(|import| import.name.clone())
            .collect()
    }

    fn static_imports(&mut self, name: &str, on_demand: bool) -> Vec<Ty> {
        let mut imported = if on_demand {
            self.imports(true, true)
        } else {
            self.import_named(name, true)
        };
        if !on_demand {
            for import in &mut imported {
                import.truncate(import.rfind('.').unwrap_or(0));
            }
        }
        let mut found = Vec::new();
        for class in imported {
            if let Some(class) = self.find_canonical(&class) {
                found.push(self.declaration(class));
            }
        }
        found
    }

    fn unit_field(&mut self, name: &'s str) -> Option<(Ty, FieldId)> {
        if let Some(found) = self.unit_fields.get(name) {
            return *found;
        }
        let single = self.static_imports(name, false);
        let mut found = single
            .into_iter()
            .find_map(|class| self.member_field(class, name, None));
        if found.is_none() {
            let demand = self.static_imports(name, true);
            found = demand.into_iter().find_map(|class| {
                self.importable(class, &mut |engine, ty| {
                    let (field, flags, owner) = engine.own_field(ty, name)?;
                    Some(((ty, field), flags, owner))
                })
            });
        }
        self.unit_fields.insert(name, found);
        found
    }

    fn importable<T: Copy>(
        &mut self,
        ty: Ty,
        find: &mut dyn FnMut(&mut Self, Ty) -> Reachable<T>,
    ) -> Option<T> {
        let mut pending = vec![ty];
        let mut seen = Vec::new();
        while let Some(next) = pending.pop() {
            if seen.contains(&next) {
                continue;
            }
            seen.push(next);
            if let Some((found, flags, owner)) = find(self, next) {
                if flags & access::STATIC != 0 && self.reaches(flags, owner, None, false) {
                    return Some(found);
                }
                continue;
            }
            let above = self.direct_supertypes(next);
            pending.extend(above.into_iter().rev());
        }
        None
    }

    pub fn find_type(&mut self, at: Id, name: &'s str) -> Option<Ty> {
        let position = self.source.position(at);
        let span = Source::covering(&self.source.types, name, position);
        let mut frame = self.source.frame_of(at);
        while let Some(current) = self.source.frames.get(frame as usize).copied() {
            if let Some(span) = span.filter(|span| span.frame == frame) {
                return Some(match self.class_of_node(span.node) {
                    Some(class) => self.declaration(class),
                    None => self.type_parameter(span.node),
                });
            }
            if current.kind == FrameKind::Unit {
                return self.unit_type(name);
            }
            let class = Self::source_class(current.class);
            if current.kind != FrameKind::Itself {
                let vars = self.class_vars(class);
                if let Some(var) = self.var_named(&vars, name) {
                    return Some(var);
                }
            }
            if current.kind == FrameKind::Body
                && let Some(found) = self.class_scope_type(class, name)
            {
                return Some(found);
            }
            if self.class(class).simple == name && !self.is_anonymous(class) {
                return Some(self.declaration(class));
            }
            frame = current.parent;
        }
        None
    }

    fn class_scope_type(&mut self, class: ClassId, name: &'s str) -> Option<Ty> {
        if let Some(found) = self.scope_types.get(&(class, name)) {
            return *found;
        }
        let ty = self.declaration(class);
        let found = match self.own_class(ty, name) {
            Some((found, ..)) => Some(found),
            None => self.first_member(ty, Some(class), true, &mut |engine, ty| {
                engine.own_class(ty, name)
            }),
        };
        if found.is_some() || !self.source.inner.keys().any(|(_, inner, _)| *inner == name) {
            self.scope_types.insert((class, name), found);
        }
        found
    }

    fn unit_type(&mut self, name: &'s str) -> Option<Ty> {
        if let Some(found) = self.unit_types.get(name) {
            return *found;
        }
        let found = self.search_unit(name);
        self.unit_types.insert(name, found);
        found
    }

    fn unit_class(&self, name: &str) -> Option<ClassId> {
        let Data::CompilationUnit { types, .. } = self.file.data(self.file.root) else {
            return None;
        };
        let own = types
            .iter()
            .find(|id| class_node(self.file, **id).is_some_and(|class| class.name == name))?;
        self.class_of_node(*own)
    }

    fn search_unit(&mut self, name: &str) -> Option<Ty> {
        if let Some(class) = self.unit_class(name) {
            return Some(self.declaration(class));
        }
        if let Some(imported) = self.import_named(name, false).first() {
            let class = match self.find_canonical(imported) {
                Some(class) => class,
                None => self.missing_class(imported, 0),
            };
            return Some(self.declaration(class));
        }
        for class in self.static_imports(name, false) {
            if let Some(found) = self.member_class(class, name, None) {
                return Some(found);
            }
        }
        let package = self.source.package.clone();
        for package in [package.as_str(), "java.lang"] {
            let full = if package.is_empty() {
                name.to_owned()
            } else {
                format!("{package}.{name}")
            };
            if let Some(class) = self.find_class(&full) {
                return Some(self.declaration(class));
            }
        }
        for class in self.static_imports(name, true) {
            let found = self.importable(class, &mut |engine, ty| engine.own_class(ty, name));
            if found.is_some() {
                return found;
            }
        }
        for imported in self.imports(false, true) {
            if let Some(class) = self.find_canonical(&format!("{imported}.{name}")) {
                let owner = self.class(class).outer.unwrap_or(class);
                let flags = self.class(class).flags;
                if self.reaches(flags, owner, None, false) {
                    return Some(self.declaration(class));
                }
            }
        }
        None
    }

    fn is_inherited(&mut self, method: MethodId, class: ClassId) -> bool {
        let sym = self.method(method);
        let (owner, flags) = (sym.owner, sym.flags);
        if flags & access::STATIC != 0 && owner != class && self.is_interface(owner) {
            return false;
        }
        if owner == class || flags & (access::PUBLIC | access::PROTECTED) != 0 {
            return true;
        }
        if flags & access::PRIVATE != 0 {
            return false;
        }
        let package = Rc::clone(&self.class(owner).package);
        let mut current = Some(class);
        while let Some(class) = current.filter(|class| *class != owner) {
            if self.class(class).package != package {
                return false;
            }
            current = self.superclass_symbol(class);
        }
        true
    }

    pub fn methods_in_scope(&mut self, at: Id, name: &'s str) -> Vec<Rc<Sig>> {
        let mut frame = self.source.frame_of(at);
        while let Some(current) = self.source.frames.get(frame as usize).copied() {
            if current.kind == FrameKind::Body {
                let class = Self::source_class(current.class);
                let found = self.methods_in_class(class, name);
                if !found.is_empty() {
                    return found;
                }
            }
            if current.parent == NONE {
                break;
            }
            frame = current.parent;
        }
        let single = self.imported_methods(name, false);
        if single.is_empty() {
            return self.imported_methods(name, true);
        }
        single
    }

    fn imported_methods(&mut self, name: &str, on_demand: bool) -> Vec<Rc<Sig>> {
        let mut all = Vec::new();
        for class in self.static_imports(name, on_demand) {
            let found = self.methods_where(class, &mut |engine, method| {
                let sym = engine.method(method);
                let (flags, owner) = (sym.flags, sym.owner);
                flags & access::STATIC != 0
                    && sym.name == name
                    && engine.reaches(flags, owner, None, false)
            });
            all.extend(self.most_specific_sigs(found, class));
        }
        all
    }

    fn methods_in_class(&mut self, class: ClassId, name: &'s str) -> Vec<Rc<Sig>> {
        if let Some(found) = self.scope_methods.get(&(class, name)) {
            return found.to_vec();
        }
        let ty = self.declaration(class);
        let found = self.methods_where(ty, &mut |engine, method| {
            let sym = engine.method(method);
            let (flags, owner) = (sym.flags, sym.owner);
            sym.name == name
                && engine.reaches(flags, owner, Some(class), true)
                && engine.is_inherited(method, class)
        });
        let found = self.most_specific_sigs(found, ty);
        self.scope_methods
            .insert((class, name), found.as_slice().into());
        found
    }

    fn meaning_of(&self, ty: Ty) -> Meaning {
        match self.shape(ty) {
            Shape::Class(ClassTy { sym, outer, .. }) => Meaning::Class {
                sym: *sym,
                outer: *outer,
                qualified: false,
            },
            _ => Meaning::TypeVar(ty),
        }
    }

    pub fn is_name(&self, node: Id) -> bool {
        self.source.is_name(node)
    }

    pub fn expression_name(&mut self, node: Id) -> Option<Meaning> {
        if let Some(found) = self.names.get(&node) {
            return Some(*found);
        }
        if !self.is_name(node) {
            return None;
        }
        let before = replace(&mut self.here, node);
        let found = self.resolve_expression(node);
        self.here = before;
        found
    }

    fn resolve_expression(&mut self, node: Id) -> Option<Meaning> {
        let mut pending = Vec::new();
        let mut current = node;
        let mut meaning = loop {
            if let Some(found) = self.names.get(&current) {
                break *found;
            }
            match self.file.data(current) {
                Data::MemberSelect { expr, .. } => {
                    pending.push(current);
                    current = *expr;
                }
                Data::Identifier { name } => {
                    let found = self.first_name(current, name);
                    self.names.insert(current, found);
                    break found;
                }
                _ => return None,
            }
        };
        let site = self.class_at(self.source.frame_of(node));
        let mut prefix = String::new();
        let count = pending.len();
        while let Some(next) = pending.pop() {
            let Data::MemberSelect { expr, name } = self.file.data(next) else {
                continue;
            };
            meaning = match meaning {
                Meaning::Variable(_) | Meaning::Field => Meaning::Field,
                Meaning::Class { sym, .. } => {
                    let ty = self.declaration(sym);
                    self.failed |= self.reads_open_header(sym, name);
                    if self.member_field(ty, name, site).is_some() {
                        Meaning::Field
                    } else {
                        let inner = self.member_class(ty, name, site);
                        let inner = inner.and_then(|inner| self.class_of(inner));
                        inner.map_or(Meaning::Field, |sym| Meaning::Class {
                            sym,
                            outer: None,
                            qualified: false,
                        })
                    }
                }
                Meaning::TypeVar(_) => Meaning::Field,
                Meaning::Package if count - pending.len() > LONGEST => Meaning::Package,
                Meaning::Package
                    if prefix.is_empty() && has_more_names(self.file, *expr, LONGEST) =>
                {
                    Meaning::Package
                }
                Meaning::Package => {
                    if prefix.is_empty() {
                        prefix = dotted(self.file, *expr);
                    }
                    prefix.push('.');
                    prefix.push_str(name);
                    self.find_class(&prefix)
                        .map_or(Meaning::Package, |sym| Meaning::Class {
                            sym,
                            outer: None,
                            qualified: true,
                        })
                }
            };
            self.names.insert(next, meaning);
        }
        Some(meaning)
    }

    fn reads_open_header(&mut self, class: ClassId, name: &str) -> bool {
        if !matches!(self.class(class).origin, Origin::Source(_))
            || self.declared_field(class, name).is_some()
        {
            return false;
        }
        let here = rank(self.file, &self.source, self.here);
        let own = self.erased_type(class);
        let supertypes = self.supertypes(own);
        supertypes.iter().any(|ty| {
            let above = self
                .class_of(*ty)
                .map(|class| self.class(class).origin.clone());
            let Some(Origin::Source(node)) = above else {
                return false;
            };
            let header = header_rank(self.file, &self.source, node);
            header.is_some_and(|header| header > here)
        })
    }

    fn first_name(&mut self, node: Id, name: &'s str) -> Meaning {
        if let Some(variable) = self.find_variable(node, name) {
            return Meaning::Variable(variable);
        }
        if let Some(ty) = self.find_type(node, name) {
            return self.meaning_of(ty);
        }
        self.lombok_name(node, name).unwrap_or(Meaning::Package)
    }

    fn lombok_name(&mut self, node: Id, name: &str) -> Option<Meaning> {
        let is_select = |id: &Id| matches!(self.file.data(*id), Data::MemberSelect { .. });
        let call = self.file.ancestors(node).find(|id| !is_select(id))?;
        let Data::MethodInvocation { select, .. } = self.file.data(call) else {
            return None;
        };
        if self.source.position(*select) > self.source.position(node) {
            return None;
        }
        let boundary = self.source.boundary(call)?;
        let class = self.class_of_node(boundary)?;
        let owner = self.declaration(class);
        if let Some(field) = self.declared_field(class, name) {
            return Some(Meaning::Variable(Variable::Field { owner, field }));
        }
        let sym = self.declared_class(class, name)?;
        Some(Meaning::Class {
            sym,
            outer: None,
            qualified: false,
        })
    }

    pub fn type_name(&mut self, node: Id, arity: usize, is_qualifier: bool) -> Meaning {
        if let Some(found) = self.names.get(&node) {
            return *found;
        }
        let before = replace(&mut self.here, node);
        let found = self.resolve_type(node, arity, is_qualifier);
        self.here = before;
        found
    }

    fn resolve_type(&mut self, node: Id, arity: usize, is_qualifier: bool) -> Meaning {
        let mut pending = Vec::new();
        let mut current = node;
        let mut arity_here = arity;
        let mut arities = Vec::new();
        let mut meaning = loop {
            if let Some(found) = self.names.get(&current) {
                break *found;
            }
            match self.file.data(current) {
                Data::MemberSelect { expr, .. } => {
                    pending.push(current);
                    arities.push(arity_here);
                    arity_here = 0;
                    current = *expr;
                }
                Data::ParameterizedType { ty, args } => {
                    arity_here = args.len();
                    current = *ty;
                }
                Data::AnnotatedType { ty, .. } => current = *ty,
                Data::Identifier { name } => {
                    let found = self.find_type(current, name).map(|ty| self.meaning_of(ty));
                    let found = match found {
                        Some(Meaning::Class { sym, .. }) if self.is_unresolved(sym) => {
                            let name = self.class(sym).binary.to_string();
                            Meaning::Class {
                                sym: self.missing_class(&name, arity_here),
                                outer: None,
                                qualified: false,
                            }
                        }
                        Some(found) => found,
                        None if arity_here == 0 && (is_qualifier || !pending.is_empty()) => {
                            Meaning::Package
                        }
                        None => Meaning::Class {
                            sym: self.missing_class(name, arity_here),
                            outer: None,
                            qualified: false,
                        },
                    };
                    self.names.insert(current, found);
                    break found;
                }
                _ => break Meaning::Package,
            }
        };
        let site = self.class_at(self.source.frame_of(node));
        let mut prefix = String::new();
        let count = pending.len();
        while let Some(next) = pending.pop() {
            let arity = arities.pop().unwrap_or(0);
            let Data::MemberSelect { expr, name } = self.file.data(next) else {
                continue;
            };
            meaning = match meaning {
                Meaning::Package => {
                    if prefix.is_empty() {
                        prefix = dotted(self.file, *expr);
                    }
                    let done = count - pending.len();
                    if done <= LONGEST || pending.is_empty() {
                        prefix.push('.');
                        prefix.push_str(name);
                    }
                    let found = if done <= LONGEST {
                        self.find_class(&prefix)
                    } else {
                        None
                    };
                    match found {
                        None if is_qualifier || !pending.is_empty() => Meaning::Package,
                        found => Meaning::Class {
                            sym: match found {
                                Some(class) => class,
                                None => self.missing_class(&prefix, arity),
                            },
                            outer: None,
                            qualified: true,
                        },
                    }
                }
                Meaning::Class { sym, .. } => {
                    let ty = self.declaration(sym);
                    let inner = self.member_class(ty, name, site);
                    let sym = match inner.and_then(|inner| self.class_of(inner)) {
                        Some(sym) => sym,
                        None => self.missing_member(Some(sym), name, arity),
                    };
                    Meaning::Class {
                        sym,
                        outer: None,
                        qualified: false,
                    }
                }
                _ => Meaning::Class {
                    sym: self.missing_member(None, name, arity),
                    outer: None,
                    qualified: false,
                },
            };
            self.names.insert(next, meaning);
        }
        meaning
    }

    fn creation_qualifier(&self, node: Id) -> Option<Id> {
        let creation = self.file.parent(node)?;
        match self.file.data(creation) {
            Data::NewClass { enclosing, ty, .. } if *ty == node => *enclosing,
            _ => None,
        }
    }

    fn name_created(&mut self, name: Id, qualifier: Id) {
        let Data::Identifier { name: simple } = self.file.data(name) else {
            return;
        };
        if self.names.contains_key(&name) {
            return;
        }
        let outer = self.typed(qualifier, 0);
        let site = self.class_at(self.source.frame_of(name));
        let inner = self.member_class(outer, simple, site);
        let found = inner.and_then(|inner| self.class_of(inner));
        let meaning = found.map_or(Meaning::Package, |sym| {
            let owner = self.class(sym).outer;
            Meaning::Class {
                sym,
                outer: owner.and_then(|owner| self.as_super(outer, owner)),
                qualified: false,
            }
        });
        self.names.insert(name, meaning);
    }

    pub fn class_node_type(&mut self, node: Id) -> Ty {
        let mut name = node;
        let mut args: &[Id] = &[];
        loop {
            match self.file.data(name) {
                Data::ParameterizedType { ty, args: own } => {
                    args = own;
                    name = *ty;
                }
                Data::AnnotatedType { ty, .. } => name = *ty,
                _ => break,
            }
        }
        if let Some(outer) = self.creation_qualifier(node) {
            self.name_created(name, outer);
        }
        let (sym, implicit) = match self.type_name(name, args.len(), false) {
            Meaning::Class { sym, outer, .. } => (sym, outer),
            Meaning::TypeVar(ty) => return ty,
            _ => return Ty::UNKNOWN,
        };
        if !args.is_empty() && (self.is_frozen(sym) || self.class_vars(sym).len() != args.len()) {
            self.failed = true;
            return Ty::ERROR;
        }
        let args: Vec<Ty> = args.iter().map(|arg| self.type_of_node(*arg)).collect();
        let owner = self.class(sym).outer;
        let outer = match owner {
            Some(owner) if !self.has(sym, access::STATIC) => {
                let written = match self.file.data(name) {
                    Data::MemberSelect { expr, .. }
                        if !matches!(self.type_name(*expr, 0, true), Meaning::Package) =>
                    {
                        Some(self.class_node_type(*expr))
                    }
                    _ => implicit,
                };
                written.and_then(|outer| self.as_super(outer, owner))
            }
            _ => None,
        };
        match outer {
            Some(outer) => self.select_inner(outer, sym, &args),
            None => self.parameterise(sym, &args),
        }
    }
}

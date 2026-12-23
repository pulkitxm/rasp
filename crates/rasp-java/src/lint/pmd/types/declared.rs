use std::borrow::Cow;
use std::rc::Rc;

use super::model::{
    Bound, ClassId, ClassSym, Engine, FieldId, FieldOrigin, FieldSym, Members, MethodId,
    MethodOrigin, MethodSym, Origin, Owner, Prim, RawSig, Shape, State, Ty, Tys, VarId, access,
    next,
};
use super::scope::Meaning;
use super::source::{class_node, field_flags, flags_of, is_interface, reflect, variable_node};
use crate::ast::{Class, ClassKind, Data, Flags, Id, Method, WildcardKind};
use crate::lint::File;

const MOST_DIMENSIONS: usize = 255;

pub(super) fn is_varargs(file: &File<'_>, param: Id) -> bool {
    let ty = variable_node(file, param).and_then(|variable| variable.ty);
    ty.is_some_and(|ty| {
        let node = &file.ast[ty];
        file.text(node.start, node.end).ends_with("...")
    })
}

fn method_flags(file: &File<'_>, owner: &Class<'_>, method: &Method<'_>) -> u32 {
    let declared = flags_of(file, method.modifiers);
    let mut flags = reflect(declared);
    if method.constructor {
        if owner.kind == ClassKind::Enum {
            flags |= access::PRIVATE;
        }
    } else if is_interface(owner.kind) {
        if !declared.contains(Flags::PRIVATE) {
            flags |= access::PUBLIC;
        }
        if !declared.contains(Flags::DEFAULT) && !declared.contains(Flags::STATIC) {
            flags |= access::ABSTRACT;
        }
    }
    if method
        .params
        .last()
        .is_some_and(|last| is_varargs(file, *last))
    {
        flags |= access::VARARGS;
    }
    flags
}

impl<'s> State<'s> {
    fn push_field(&mut self, field: FieldSym<'s>) -> FieldId {
        let id = FieldId(next(self.fields.len()));
        self.fields.push(field);
        id
    }

    fn push_method(&mut self, method: MethodSym<'s>) -> MethodId {
        let id = MethodId(next(self.methods.len()));
        self.methods.push(method);
        id
    }
}

impl<'s> Engine<'_, 's> {
    pub(super) fn add_source_classes(&mut self) {
        let package: Rc<str> = self.source.package.as_str().into();
        for index in 0..self.source.classes.len() {
            let declared = &self.source.classes[index];
            let binary: Rc<str> = declared.binary.as_str().into();
            let node = declared.node;
            let class = ClassSym {
                binary: Rc::clone(&binary),
                simple: class_node(self.file, node)
                    .map_or("", |class| class.name)
                    .into(),
                package: Rc::clone(&package),
                canonical: declared.canonical.as_deref().map(Rc::from),
                flags: declared.flags,
                origin: Origin::Source(node),
                outer: declared.outer.map(Self::source_class),
                vars: None,
                superclass: None,
                interfaces: None,
                members: None,
            };
            let id = self.add_class(class);
            _ = self.by_name.insert(binary, Some(id));
            let params = class_node(self.file, node).map_or(&[][..], |class| &class.type_params);
            let vars = self.add_type_params(params, Owner::Class(id));
            self.classes[id.at()].vars = Some(vars);
        }
    }

    fn add_type_params(&mut self, params: &[Id], owner: Owner) -> Rc<[VarId]> {
        let file = self.file;
        params
            .iter()
            .filter_map(|param| {
                let Data::TypeParameter { name, .. } = file.data(*param) else {
                    return None;
                };
                let var = self.add_var(Cow::Borrowed(name), owner, Bound::Node(*param));
                _ = self.var_nodes.insert(*param, var);
                Some(var)
            })
            .collect()
    }

    pub(super) fn type_parameter(&mut self, node: Id) -> Ty {
        if !self.var_nodes.contains_key(&node)
            && let Some(class) = self.enclosing(node)
        {
            drop(self.members(class));
        }
        let var = self.var_nodes.get(&node).copied();
        var.map_or(Ty::UNKNOWN, |var| self.vars[var.at()].ty)
    }

    pub(super) fn source_params(&self, node: Id) -> &[Id] {
        match self.file.data(node) {
            Data::Method(method) => &method.params,
            _ => &[],
        }
    }

    pub(super) fn source_members(&mut self, class: ClassId, node: Id) -> Members {
        let mut members = Members::default();
        let file = self.file;
        let Some(declared) = class_node(file, node) else {
            return members;
        };
        let is_record = declared.kind == ClassKind::Record;
        let anonymous = self.is_anonymous(class);
        let is_enum = declared.kind == ClassKind::Enum && !anonymous;
        let bare = |name: Cow<'s, str>, flags, origin| MethodSym {
            owner: class,
            name,
            flags,
            origin,
            vars: None,
            raw: None,
        };
        if is_record {
            let last = declared.record_components.last();
            let varargs = last.is_some_and(|last| is_varargs(file, *last));
            let flags = access::PUBLIC | if varargs { access::VARARGS } else { 0 };
            let origin = MethodOrigin::RecordConstructor(node);
            let canonical = self.push_method(bare("<init>".into(), flags, origin));
            members.constructors.push(canonical);
        }
        let constants = declared.members.iter().filter(|member| {
            variable_node(file, **member).is_some_and(|variable| variable.enum_constant)
        });
        let others = declared.members.iter().filter(|member| {
            variable_node(file, **member).is_none_or(|variable| !variable.enum_constant)
        });
        for member in declared
            .record_components
            .iter()
            .chain(constants)
            .chain(others)
        {
            match file.data(*member) {
                Data::Variable(variable) => {
                    let field = self.push_field(FieldSym {
                        owner: class,
                        name: variable.name.into(),
                        flags: field_flags(file, *member, variable),
                        origin: FieldOrigin::Source(*member),
                        ty: None,
                    });
                    _ = self.field_nodes.insert(*member, field);
                    members.fields.push(field);
                    if declared.record_components.contains(member) {
                        members.components.push(field);
                    }
                }
                Data::Class(_) => members.classes.extend(self.class_of_node(*member)),
                Data::Method(method) if method.compact => {
                    if let Some(canonical) = members.constructors.first() {
                        _ = self.method_nodes.insert(*member, *canonical);
                    }
                }
                Data::Method(method) => {
                    let flags = method_flags(file, declared, method);
                    let name = if method.constructor {
                        "<init>"
                    } else {
                        method.name
                    };
                    let origin = MethodOrigin::Source(*member);
                    let id = self.push_method(bare(name.into(), flags, origin));
                    let vars = self.add_type_params(&method.type_params, Owner::Method(id));
                    self.methods[id.at()].vars = Some(vars);
                    _ = self.method_nodes.insert(*member, id);
                    if method.constructor {
                        members.constructors.push(id);
                    } else {
                        members.methods.push(id);
                    }
                }
                _ => {}
            }
        }
        for component in &declared.record_components {
            let name = variable_node(file, *component).map_or("", |variable| variable.name);
            let explicit = declared.members.iter().any(|member| {
                matches!(file.data(*member), Data::Method(method)
                    if method.name == name && method.params.is_empty() && !method.constructor)
            });
            if !explicit {
                let origin = MethodOrigin::Accessor(*component);
                let accessor = self.push_method(bare(name.into(), access::PUBLIC, origin));
                members.methods.push(accessor);
            }
        }
        if members.constructors.is_empty() && !is_interface(declared.kind) && !anonymous {
            let flags = if is_enum {
                access::PRIVATE
            } else {
                self.class(class).flags & access::VISIBILITY
            };
            let origin = MethodOrigin::DefaultConstructor;
            let default = self.push_method(bare("<init>".into(), flags, origin));
            members.constructors.push(default);
        }
        if is_enum {
            let flags = access::PUBLIC | access::STATIC;
            for (name, origin) in [
                ("values", MethodOrigin::Values),
                ("valueOf", MethodOrigin::ValueOf),
            ] {
                let id = self.push_method(bare(name.into(), flags, origin));
                members.methods.push(id);
            }
        }
        self.classes[class.at()].members = Some(Rc::new(members.clone()));
        self.add_lombok(class, declared, &mut members);
        members
    }

    pub(super) fn find_annotation(&mut self, modifiers: Id, name: &str) -> Option<Id> {
        let simple = name.rsplit('.').next().unwrap_or(name);
        let Data::Modifiers { annotations, .. } = self.file.data(modifiers) else {
            return None;
        };
        annotations.iter().copied().find(|annotation| {
            let Data::Annotation { ty, .. } = self.file.data(*annotation) else {
                return false;
            };
            let (Data::Identifier { name: own } | Data::MemberSelect { name: own, .. }) =
                self.file.data(*ty)
            else {
                return false;
            };
            *own == simple
                && matches!(self.type_name(*ty, 0, false), Meaning::Class { sym, .. }
                    if self.class(sym).canonical.as_deref() == Some(name))
        })
    }

    fn add_lombok(&mut self, class: ClassId, declared: &Class<'s>, members: &mut Members) {
        let file = self.file;
        let has_any = |modifiers: Id| matches!(file.data(modifiers), Data::Modifiers { annotations, .. } if !annotations.is_empty());
        let logs = self.find_annotation(declared.modifiers, "lombok.extern.slf4j.Slf4j");
        if logs.is_some() {
            let field = self.push_field(FieldSym {
                owner: class,
                name: "log".into(),
                flags: access::PRIVATE | access::STATIC | access::FINAL,
                origin: FieldOrigin::Logger,
                ty: None,
            });
            members.fields.push(field);
        }
        let whole = self.find_annotation(declared.modifiers, "lombok.Getter");
        let data = whole.is_none()
            && ["lombok.Data", "lombok.Value"]
                .iter()
                .any(|name| self.find_annotation(declared.modifiers, name).is_some());
        for member in &declared.members {
            let Data::Variable(variable) = file.data(*member) else {
                continue;
            };
            if whole.is_none() && !data && !has_any(variable.modifiers) {
                continue;
            }
            if field_flags(file, *member, variable) & access::STATIC != 0 {
                continue;
            }
            let own = self.find_annotation(variable.modifiers, "lombok.Getter");
            let visibility = own.or(whole).map_or_else(
                || data.then_some(access::PUBLIC),
                |annotation| getter_access(file, annotation),
            );
            let Some(flags) = visibility else {
                continue;
            };
            let boolean = variable.ty.is_some_and(
                |ty| matches!(file.data(ty), Data::PrimitiveType { name } if *name == "boolean"),
            );
            let name = getter_name(variable.name, boolean);
            let taken = members.methods.clone();
            let taken = taken
                .into_iter()
                .any(|method| self.method(method).name == name && self.arity(method) == 0);
            if !taken {
                let getter = self.push_method(MethodSym {
                    owner: class,
                    name: name.into(),
                    flags,
                    origin: MethodOrigin::Accessor(*member),
                    vars: None,
                    raw: None,
                });
                members.methods.push(getter);
            }
        }
        if is_interface(declared.kind) || self.is_anonymous(class) || declared.name.is_empty() {
            return;
        }
        self.add_builder(class, declared.modifiers, declared.name.to_owned(), members);
        for member in &declared.members {
            if let Data::Method(method) = file.data(*member)
                && has_any(method.modifiers)
            {
                let returned = method.return_type.and_then(|ty| builder_base(file, ty));
                let base = returned.unwrap_or_else(|| declared.name.to_owned());
                self.add_builder(class, method.modifiers, base, members);
            }
        }
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "the signature is shared with other callbacks"
    )]
    fn add_builder(&mut self, class: ClassId, modifiers: Id, base: String, members: &mut Members) {
        let Some(annotation) = self.find_annotation(modifiers, "lombok.Builder") else {
            return;
        };
        let configured = annotation_value(self.file, annotation, "builderClassName")
            .map(|value| {
                let node = &self.file.ast[value];
                self.file.text(node.start, node.end).trim_matches('"')
            })
            .filter(|value| !value.is_empty());
        let simple =
            configured.map_or_else(|| format!("{base}Builder"), |name| name.replace('*', &base));
        let taken = |class: &ClassId| self.class(*class).simple == simple.as_str();
        if members.classes.iter().any(taken) {
            return;
        }
        let owner = self.class(class);
        let canonical = owner.canonical.as_ref();
        let builder = ClassSym {
            binary: format!("{}${simple}", owner.binary).into(),
            package: Rc::clone(&owner.package),
            canonical: canonical.map(|owner| format!("{owner}.{simple}").into()),
            simple: simple.into(),
            flags: access::PUBLIC | access::STATIC,
            origin: Origin::Builder,
            outer: Some(class),
            vars: Some(Rc::from([])),
            superclass: None,
            interfaces: None,
            members: Some(Rc::default()),
        };
        let builder = self.add_class(builder);
        members.classes.push(builder);
    }

    pub(super) fn load_source_header(&mut self, class: ClassId, node: Id) {
        self.classes[class.at()].superclass = Some(Some(Ty::OBJECT));
        self.classes[class.at()].interfaces = Some(self.none());
        let Some(declared) = class_node(self.file, node) else {
            return;
        };
        let (mut superclass, mut interfaces) = if self.is_anonymous(class) {
            self.anonymous_header(node)
        } else {
            self.named_header(class, declared)
        };
        superclass = superclass.filter(|ty| !self.leads_to(*ty, class));
        interfaces.retain(|ty| !self.leads_to(*ty, class));
        self.classes[class.at()].superclass = Some(superclass);
        self.classes[class.at()].interfaces = Some(interfaces.into());
    }

    fn named_header(&mut self, class: ClassId, declared: &Class<'s>) -> (Option<Ty>, Vec<Ty>) {
        let mut interfaces = Vec::new();
        let superclass = match declared.kind {
            ClassKind::Enum => {
                let own = self.declaration(class);
                self.find_class("java.lang.Enum")
                    .map(|sym| self.parameterise(sym, &[own]))
            }
            ClassKind::Record => self
                .find_class("java.lang.Record")
                .map(|sym| self.declaration(sym)),
            ClassKind::Class => declared
                .extends
                .map_or(Some(Ty::OBJECT), |ty| Some(self.type_of_node(ty))),
            ClassKind::Annotation => {
                if let Some(sym) = self.find_class("java.lang.annotation.Annotation") {
                    interfaces.push(self.declaration(sym));
                }
                Some(Ty::OBJECT)
            }
            ClassKind::Interface => Some(Ty::OBJECT),
            ClassKind::Implicit => None,
        };
        let written: Vec<Ty> = declared
            .implements
            .iter()
            .map(|ty| self.type_of_node(*ty))
            .collect();
        interfaces.extend(written);
        interfaces.retain(|ty| self.is_class_type(*ty));
        (superclass.filter(|ty| self.is_class_type(*ty)), interfaces)
    }

    fn anonymous_header(&mut self, node: Id) -> (Option<Ty>, Vec<Ty>) {
        let Some(creation) = self.file.parent(node) else {
            return (None, Vec::new());
        };
        if let Some(enumeration) = self.constant_owner(creation) {
            return (Some(self.declaration(enumeration)), Vec::new());
        }
        let Data::NewClass { ty, .. } = self.file.data(creation) else {
            return (None, Vec::new());
        };
        let written = self.type_of_node(*ty);
        if self.is_interface_type(written) {
            return (Some(Ty::OBJECT), vec![written]);
        }
        let created = self.expression_type(creation);
        let superclass = if self.is_class_type(created) && !self.is_interface_type(created) {
            created
        } else {
            Ty::OBJECT
        };
        (Some(superclass), Vec::new())
    }

    fn constant_owner(&self, creation: Id) -> Option<ClassId> {
        let constant = self.file.parent(creation)?;
        let variable = variable_node(self.file, constant)?;
        if !variable.enum_constant {
            return None;
        }
        self.enclosing(constant)
    }

    pub(super) fn anonymous_superclass(&mut self, class: ClassId) -> Option<ClassId> {
        let Origin::Source(node) = self.class(class).origin else {
            return None;
        };
        if !self.is_anonymous(class) {
            return None;
        }
        let creation = self.file.parent(node)?;
        if let Some(owner) = self.constant_owner(creation) {
            return Some(owner);
        }
        let Data::NewClass { ty, .. } = self.file.data(creation) else {
            return None;
        };
        let written = self.type_of_node(*ty);
        let superclass = self.class_of(written);
        Some(
            superclass
                .filter(|class| !self.is_interface(*class))
                .unwrap_or(ClassId::OBJECT),
        )
    }

    #[expect(
        clippy::needless_pass_by_ref_mut,
        reason = "the caller lends exclusive access on purpose"
    )]
    fn leads_to(&mut self, from: Ty, class: ClassId) -> bool {
        let mut seen = Vec::new();
        let mut pending: Vec<ClassId> = self.class_of(from).into_iter().collect();
        while let Some(next) = pending.pop() {
            if next == class {
                return true;
            }
            if seen.contains(&next) || !matches!(self.class(next).origin, Origin::Source(_)) {
                continue;
            }
            seen.push(next);
            let superclass = self.class(next).superclass.flatten();
            let interfaces = self.class(next).interfaces.clone();
            for ty in superclass
                .iter()
                .chain(interfaces.iter().flat_map(|all| all.iter()))
            {
                pending.extend(self.class_of(*ty));
            }
        }
        false
    }

    pub(super) fn component_types(&mut self, node: Id) -> Tys {
        let Some(class) = class_node(self.file, node) else {
            return self.none();
        };
        class
            .record_components
            .iter()
            .map(|component| self.variable_type(*component))
            .collect()
    }

    pub(super) fn source_sig(&mut self, method: MethodId, node: Id) -> RawSig {
        let owner = self.method(method).owner;
        let Data::Method(declared) = self.file.data(node) else {
            return RawSig {
                params: self.none(),
                ret: Ty::UNKNOWN,
                thrown: self.none(),
            };
        };
        RawSig {
            params: declared
                .params
                .iter()
                .map(|param| self.variable_type(*param))
                .collect(),
            ret: match declared.return_type {
                Some(ty) => self.type_of_node(ty),
                None => self.declaration(owner),
            },
            thrown: declared
                .throws
                .iter()
                .map(|ty| self.type_of_node(*ty))
                .collect(),
        }
    }

    #[expect(
        clippy::match_same_arms,
        reason = "arms are listed by meaning and keep their order"
    )]
    pub(super) fn type_of_node(&mut self, node: Id) -> Ty {
        if let Some(ty) = self.node_types.get(&node) {
            return *ty;
        }
        let ty = match self.file.data(node) {
            Data::Identifier { .. }
            | Data::MemberSelect { .. }
            | Data::ParameterizedType { .. } => self.class_node_type(node),
            Data::PrimitiveType { name } => Prim::named(name).map_or(Ty::VOID, Prim::ty),
            Data::ArrayType { .. } => self.array_node_type(node),
            Data::AnnotatedType { ty, .. } => self.type_of_node(*ty),
            Data::UnionType { alternatives } => {
                let types: Vec<Ty> = alternatives
                    .iter()
                    .map(|ty| self.type_of_node(*ty))
                    .collect();
                self.lub(&types)
            }
            Data::IntersectionType { bounds } => self.bound_of(bounds),
            Data::TypeParameter { bounds, .. } => self.bound_of(bounds),
            Data::Wildcard { kind, bound } => bound.as_ref().map_or(Ty::ANY, |bound| {
                let bound = self.type_of_node(*bound);
                self.wildcard(*kind != WildcardKind::Super, bound)
            }),
            _ => Ty::UNKNOWN,
        };
        _ = self.node_types.insert(node, ty);
        ty
    }

    fn bound_of(&mut self, bounds: &[Id]) -> Ty {
        if bounds.is_empty() {
            return Ty::OBJECT;
        }
        let types: Vec<Ty> = bounds.iter().map(|ty| self.type_of_node(*ty)).collect();
        self.glb(&types).unwrap_or(Ty::ERROR)
    }

    fn array_node_type(&mut self, node: Id) -> Ty {
        let mut dimensions = 0;
        let mut element = node;
        loop {
            match self.file.data(element) {
                Data::ArrayType { element: inner } => {
                    dimensions += 1;
                    element = *inner;
                }
                Data::AnnotatedType { ty, .. } => element = *ty,
                _ => break,
            }
        }
        if dimensions > MOST_DIMENSIONS {
            return Ty::ERROR;
        }
        let mut ty = self.type_of_node(element);
        for _ in 0..dimensions {
            ty = self.array(ty);
        }
        ty
    }

    pub(super) fn is_inferred(&mut self, node: Id) -> bool {
        let Some(variable) = variable_node(self.file, node) else {
            return false;
        };
        let Some(ty) = variable.ty else {
            return !variable.enum_constant;
        };
        self.is_lombok_type(ty, "val") || self.is_lombok_type(ty, "var")
    }

    pub(super) fn is_lombok_type(&mut self, ty: Id, wanted: &str) -> bool {
        let (Data::Identifier { name } | Data::MemberSelect { name, .. }) = self.file.data(ty)
        else {
            return false;
        };
        *name == wanted && {
            let ty = self.type_of_node(ty);
            let class = self.class_of(ty);
            class.is_some_and(|class| {
                self.class(class).binary.strip_prefix("lombok.") == Some(wanted)
            })
        }
    }

    pub(super) fn variable_type(&mut self, node: Id) -> Ty {
        if let Some(ty) = self.node_types.get(&node) {
            return *ty;
        }
        let Some(variable) = variable_node(self.file, node) else {
            return Ty::ERROR;
        };
        if variable.enum_constant {
            let owner = self.enclosing(node);
            return owner.map_or(Ty::ERROR, |owner| self.declaration(owner));
        }
        if self.is_inferred(node) {
            if !self.unsettled.insert(node) {
                let Some(ty) = self.inferred_param(node) else {
                    return Ty::ERROR;
                };
                _ = self.node_types.insert(node, ty);
                return ty;
            }
            let ty = self.inferred_type(node);
            _ = self.unsettled.remove(&node);
            return *self.node_types.entry(node).or_insert(ty);
        }
        let ty = variable.ty.map_or(Ty::ERROR, |ty| self.type_of_node(ty));
        _ = self.node_types.insert(node, ty);
        ty
    }

    pub(super) fn induced_class(&mut self, ty: Ty, primary: Ty, interfaces: &[Ty]) -> Ty {
        if let Some(class) = self.induced.get(&ty) {
            return self.declaration(*class);
        }
        let interface = if primary == Ty::OBJECT {
            access::INTERFACE
        } else {
            0
        };
        let class = self.add_class(ClassSym {
            binary: "".into(),
            simple: "".into(),
            package: "".into(),
            canonical: None,
            flags: access::PUBLIC | interface,
            origin: Origin::Induced {
                primary,
                interfaces: interfaces.into(),
            },
            outer: None,
            vars: Some(Rc::from([])),
            superclass: None,
            interfaces: None,
            members: Some(Rc::default()),
        });
        _ = self.induced.insert(ty, class);
        self.declaration(class)
    }

    pub(super) fn elements_of(&mut self, iterable: Ty) -> Ty {
        let ty = self.capture(iterable);
        if let Shape::Array(component) = self.shape(ty) {
            return *component;
        }
        let Some(iterable) = self.find_class("java.lang.Iterable") else {
            return Ty::ERROR;
        };
        match self.as_super(ty, iterable) {
            Some(found) if self.is_raw(found) => Ty::OBJECT,
            Some(found) if self.is_class_type(found) => {
                let component = self.args(found).first().copied();
                component.map_or(Ty::ERROR, |component| self.project_up(component))
            }
            _ => Ty::ERROR,
        }
    }
}

fn getter_name(field: &str, boolean: bool) -> String {
    let prefixed = field
        .strip_prefix("is")
        .and_then(|rest| rest.chars().next());
    if boolean && prefixed.is_some_and(|c| !c.is_lowercase()) {
        return field.to_owned();
    }
    let mut chars = field.chars();
    let first = chars.next().map(|c| c.to_uppercase().next().unwrap_or(c));
    let prefix = if boolean { "is" } else { "get" };
    let first = first.into_iter().collect::<String>();
    format!("{prefix}{first}{}", chars.as_str())
}

pub(super) fn annotation_value(file: &File<'_>, annotation: Id, name: &str) -> Option<Id> {
    let Data::Annotation { args, .. } = file.data(annotation) else {
        return None;
    };
    args.iter().find_map(|arg| match file.data(*arg) {
        Data::Assignment { target, value } => {
            matches!(file.data(*target), Data::Identifier { name: own } if *own == name)
                .then_some(*value)
        }
        _ => (name == "value").then_some(*arg),
    })
}

fn getter_access(file: &File<'_>, annotation: Id) -> Option<u32> {
    let value = annotation_value(file, annotation, "value").map(|value| file.data(value));
    let value = match value {
        Some(Data::NewArray {
            initializers: Some(values),
            ..
        }) => values.first().map(|value| file.data(*value)),
        value => value,
    };
    let Some(Data::Identifier { name } | Data::MemberSelect { name, .. }) = value else {
        return Some(access::PUBLIC);
    };
    match *name {
        "PROTECTED" => Some(access::PROTECTED),
        "PACKAGE" => Some(0),
        "PRIVATE" => Some(access::PRIVATE),
        "NONE" => None,
        _ => Some(access::PUBLIC),
    }
}

fn builder_base(file: &File<'_>, ty: Id) -> Option<String> {
    match file.data(ty) {
        Data::ParameterizedType { ty, .. } | Data::AnnotatedType { ty, .. } => {
            builder_base(file, *ty)
        }
        Data::Identifier { name } | Data::MemberSelect { name, .. } => Some((*name).to_owned()),
        Data::PrimitiveType { name } => {
            let (first, rest) = name.split_at_checked(1)?;
            Some(format!("{}{rest}", first.to_uppercase()))
        }
        _ => None,
    }
}

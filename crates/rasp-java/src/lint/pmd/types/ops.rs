use std::rc::Rc;

use super::infer::BoundKind;
use super::model::{
    Bound, ClassId, ClassTy, Engine, HAS_CAPTURE, HAS_INFER, HAS_VAR, Kind, MethodId, MethodOrigin,
    Owner, Param, Shape, Sig, Subst, Ty, Tys, VarId, access,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Conversion {
    Never,
    Unchecked,
    UncheckedSilent,
    Subtyping,
}

impl Conversion {
    pub const fn when(condition: bool) -> Self {
        if condition {
            Self::Subtyping
        } else {
            Self::Never
        }
    }

    pub fn never(self) -> bool {
        self == Self::Never
    }

    pub fn somehow(self) -> bool {
        self != Self::Never
    }

    pub fn by_subtyping(self) -> bool {
        self == Self::Subtyping
    }

    pub fn silent(self) -> bool {
        self >= Self::UncheckedSilent
    }
}

const DEEPEST: u32 = 100;
const MOST_CONVERSIONS: u32 = 100_000;
const MOST_MERGED: u32 = 1000;

impl<'s> Engine<'_, 's> {
    pub fn class_shape(&self, ty: Ty) -> Option<&ClassTy> {
        match self.shape(ty) {
            Shape::Class(class) => Some(class),
            _ => None,
        }
    }

    pub fn class_of(&self, ty: Ty) -> Option<ClassId> {
        self.class_shape(ty).map(|class| class.sym)
    }

    pub fn is_class_type(&self, ty: Ty) -> bool {
        matches!(self.shape(ty), Shape::Class(_))
    }

    pub fn component(&self, ty: Ty) -> Option<Ty> {
        match self.shape(ty) {
            Shape::Array(component) => Some(*component),
            _ => None,
        }
    }

    pub fn element(&self, ty: Ty) -> Ty {
        let mut element = ty;
        while let Some(component) = self.component(element) {
            element = component;
        }
        element
    }

    pub fn is_type_var(&self, ty: Ty) -> bool {
        matches!(self.shape(ty), Shape::Var(_))
    }

    pub fn is_infer(&self, ty: Ty) -> bool {
        matches!(self.shape(ty), Shape::Infer(_))
    }

    pub fn is_wild(&self, ty: Ty) -> bool {
        matches!(self.shape(ty), Shape::Wild { .. })
    }

    pub fn is_interface_type(&self, ty: Ty) -> bool {
        self.class_of(ty)
            .is_some_and(|class| self.is_interface(class))
    }

    pub fn is_raw(&self, ty: Ty) -> bool {
        self.class_shape(self.element(ty))
            .is_some_and(|class| class.kind == Kind::Raw)
    }

    pub fn is_parameterized(&self, ty: Ty) -> bool {
        self.class_shape(ty)
            .is_some_and(|class| class.kind == Kind::Parameterized)
    }

    pub fn is_generic_type(&self, ty: Ty) -> bool {
        self.class_shape(ty)
            .is_some_and(|class| class.kind != Kind::Plain)
    }

    pub fn has_missing_symbol(&self, ty: Ty) -> bool {
        self.class_of(ty)
            .is_some_and(|class| self.is_unresolved(class))
    }

    pub fn has_missing_element(&self, ty: Ty) -> bool {
        self.has_missing_symbol(self.element(ty))
    }

    pub fn is_unresolved_type(&self, ty: Ty) -> bool {
        ty.is_special() || self.has_missing_symbol(ty)
    }

    pub fn array(&mut self, component: Ty) -> Ty {
        self.intern(Shape::Array(component))
    }

    pub fn wildcard(&mut self, upper: bool, bound: Ty) -> Ty {
        self.intern(Shape::Wild { upper, bound })
    }

    pub fn class_type(&mut self, sym: ClassId, outer: Option<Ty>, args: &[Ty], raw: bool) -> Ty {
        if sym <= ClassId::LAST_SHARED {
            return Ty(Ty::OBJECT.0 + sym.0);
        }
        let mut args = args;
        if !args.is_empty() && !self.is_unresolved(sym) && self.class_vars(sym).len() != args.len()
        {
            args = &[];
        }
        let outer = outer.or_else(|| {
            if self.has(sym, access::STATIC) {
                return None;
            }
            let outer = self.class(sym).outer?;
            Some(self.type_of(outer, false))
        });
        let kind = if outer.is_some_and(|outer| self.is_raw(outer)) {
            Kind::Raw
        } else if !args.is_empty() {
            Kind::Parameterized
        } else if !self.is_generic(sym) {
            Kind::Plain
        } else if raw {
            Kind::Raw
        } else {
            Kind::Declared
        };
        self.intern(Shape::Class(ClassTy {
            sym,
            outer,
            args: args.into(),
            kind,
            erased: kind == Kind::Raw,
        }))
    }

    pub fn type_of(&mut self, sym: ClassId, erased: bool) -> Ty {
        self.class_type(sym, None, &[], erased)
    }

    pub fn declaration(&mut self, sym: ClassId) -> Ty {
        self.type_of(sym, false)
    }

    pub fn parameterise(&mut self, sym: ClassId, args: &[Ty]) -> Ty {
        self.class_type(sym, None, args, true)
    }

    pub fn select_inner(&mut self, outer: Ty, sym: ClassId, args: &[Ty]) -> Ty {
        let raw = self.is_raw(outer);
        self.class_type(sym, Some(outer), args, raw)
    }

    pub fn erased_type(&mut self, sym: ClassId) -> Ty {
        if sym <= ClassId::LAST_SHARED {
            return self.type_of(sym, true);
        }
        let outer = match self.class(sym).outer {
            Some(outer) if !self.has(sym, access::STATIC) => Some(self.erased_type(outer)),
            _ => None,
        };
        let raw = outer.is_some_and(|outer| self.is_raw(outer)) || self.is_generic(sym);
        let args = self.none();
        self.intern(Shape::Class(ClassTy {
            sym,
            outer,
            args,
            kind: if raw { Kind::Raw } else { Kind::Plain },
            erased: true,
        }))
    }

    pub fn with_args(&mut self, ty: Ty, args: &[Ty]) -> Ty {
        let Some(class) = self.class_shape(ty).cloned() else {
            return ty;
        };
        if let Some(outer) = class.outer {
            return self.select_inner(outer, class.sym, args);
        }
        if args.is_empty() && class.args.is_empty() && !self.is_generic(class.sym) {
            return ty;
        }
        self.class_type(class.sym, None, args, true)
    }

    pub fn args(&mut self, ty: Ty) -> Tys {
        let Some(class) = self.class_shape(ty) else {
            return self.none();
        };
        if class.kind != Kind::Declared {
            return Rc::clone(&class.args);
        }
        let sym = class.sym;
        self.formals(sym)
    }

    pub fn formals(&mut self, sym: ClassId) -> Tys {
        let vars = self.class_vars(sym);
        vars.iter().map(|var| self.vars[var.at()].ty).collect()
    }

    pub fn generic_declaration(&mut self, ty: Ty) -> Ty {
        match self.class_shape(ty) {
            Some(class) if matches!(class.kind, Kind::Raw | Kind::Parameterized) => {
                let sym = class.sym;
                self.declaration(sym)
            }
            _ => ty,
        }
    }

    pub fn erasure(&mut self, ty: Ty) -> Ty {
        match self.shape(ty).clone() {
            Shape::Class(class) => {
                let whole = matches!(class.kind, Kind::Raw | Kind::Plain) && class.outer.is_none();
                if whole
                    || class.erased && class.sym > ClassId::LAST_SHARED && class.outer.is_none()
                {
                    ty
                } else {
                    self.erased_type(class.sym)
                }
            }
            Shape::Array(component) => {
                let erased = self.erasure(component);
                self.array(erased)
            }
            Shape::Var(var) => {
                let upper = self.upper_bound(var);
                self.erasure(upper)
            }
            Shape::Inter { primary, .. } => self.erasure(primary),
            _ => ty,
        }
    }

    pub fn param_subst(&mut self, ty: Ty) -> Subst {
        if let Some(subst) = &self.types[ty.at()].subst {
            return Rc::clone(subst);
        }
        let mut pairs = Vec::new();
        if let Some(class) = self.class_shape(ty).cloned() {
            if class.erased {
                for var in self.formals(class.sym).iter() {
                    pairs.push((*var, self.erasure(*var)));
                }
            } else if class.kind == Kind::Parameterized {
                let formals = self.formals(class.sym);
                pairs.extend(formals.iter().copied().zip(class.args.iter().copied()));
            }
            if let Some(outer) = class.outer {
                let local: Subst = pairs.as_slice().into();
                for (var, value) in self.param_subst(outer).iter() {
                    let value = self.subst(*value, &local);
                    pairs.retain(|(known, _)| known != var);
                    pairs.push((*var, value));
                }
            }
        }
        let subst: Subst = pairs.into();
        self.types[ty.at()].subst = Some(Rc::clone(&subst));
        subst
    }

    pub fn subst(&mut self, ty: Ty, subst: &[(Ty, Ty)]) -> Ty {
        if subst.is_empty() {
            return ty;
        }
        self.map_vars(ty, HAS_VAR | HAS_INFER, &mut |_, var| {
            subst
                .iter()
                .find(|(from, _)| *from == var)
                .map_or(var, |(_, to)| *to)
        })
    }

    pub fn subst_all(&mut self, types: &[Ty], subst: &[(Ty, Ty)]) -> Tys {
        types.iter().map(|ty| self.subst(*ty, subst)).collect()
    }

    pub fn map_vars(
        &mut self,
        ty: Ty,
        mask: u8,
        change: &mut dyn FnMut(&mut Self, Ty) -> Ty,
    ) -> Ty {
        if self.flags(ty) & mask == 0 {
            return ty;
        }
        match self.shape(ty).clone() {
            Shape::Var(_) | Shape::Infer(_) => change(self, ty),
            Shape::Array(component) => {
                let mapped = self.map_vars(component, mask, change);
                self.array(mapped)
            }
            Shape::Wild { upper, bound } => {
                let mapped = self.map_vars(bound, mask, change);
                if mapped.is_primitive() || self.is_wild(mapped) {
                    return mapped;
                }
                self.wildcard(upper, mapped)
            }
            Shape::Class(class) => {
                let outer = class.outer.map(|outer| self.map_vars(outer, mask, change));
                let args = self.args(ty);
                let mapped: Vec<Ty> = args
                    .iter()
                    .map(|arg| self.map_vars(*arg, mask, change))
                    .collect();
                if outer == class.outer && *mapped == *args {
                    return ty;
                }
                match outer {
                    Some(outer) => self.select_inner(outer, class.sym, &mapped),
                    None => self.with_args(ty, &mapped),
                }
            }
            Shape::Inter { primary, parts } => {
                let interfaces = Self::interfaces_of(primary, &parts);
                let mapped = self.map_vars(primary, mask, change);
                let bounds: Vec<Ty> = interfaces
                    .iter()
                    .map(|part| self.map_vars(*part, mask, change))
                    .collect();
                if mapped == primary && bounds == interfaces {
                    return ty;
                }
                self.intern(Shape::Inter {
                    primary: mapped,
                    parts: bounds.into(),
                })
            }
            _ => ty,
        }
    }

    pub fn interfaces_of(primary: Ty, parts: &[Ty]) -> &[Ty] {
        if primary == Ty::OBJECT {
            parts
        } else {
            parts.get(1..).unwrap_or_default()
        }
    }

    pub fn mentions(&mut self, ty: Ty, vars: &[Ty]) -> bool {
        if vars.is_empty() || self.flags(ty) & (HAS_VAR | HAS_INFER) == 0 {
            return false;
        }
        match self.shape(ty).clone() {
            Shape::Var(_) | Shape::Infer(_) => vars.contains(&ty),
            Shape::Array(component) => self.mentions(component, vars),
            Shape::Wild { bound, .. } => self.mentions(bound, vars),
            Shape::Class(class) => {
                class.outer.is_some_and(|outer| self.mentions(outer, vars)) || {
                    let args = self.args(ty);
                    args.iter().any(|arg| self.mentions(*arg, vars))
                }
            }
            Shape::Inter { parts, .. } => parts.iter().any(|part| self.mentions(*part, vars)),
            _ => false,
        }
    }

    fn canon(&mut self, ty: Ty) -> Ty {
        if let Some(canon) = self.types[ty.at()].canon {
            return canon;
        }
        let canon = match self.shape(ty).clone() {
            Shape::Class(class) => {
                let outer = class.outer.map(|outer| self.canon(outer));
                let args: Tys = self.args(ty).iter().map(|arg| self.canon(*arg)).collect();
                self.intern(Shape::Class(ClassTy {
                    sym: class.sym,
                    outer,
                    kind: if args.is_empty() {
                        Kind::Plain
                    } else {
                        Kind::Parameterized
                    },
                    args,
                    erased: class.erased,
                }))
            }
            Shape::Array(component) => {
                let component = self.canon(component);
                self.array(component)
            }
            Shape::Wild { upper, bound } => {
                let bound = self.canon(bound);
                self.wildcard(upper, bound)
            }
            Shape::Inter { primary, parts } => {
                let primary = self.canon(primary);
                let mut parts: Vec<Ty> = parts.iter().map(|part| self.canon(*part)).collect();
                parts.sort_unstable();
                self.intern(Shape::Inter {
                    primary,
                    parts: parts.into(),
                })
            }
            _ => ty,
        };
        self.types[ty.at()].canon = Some(canon);
        self.types[canon.at()].canon = Some(canon);
        canon
    }

    pub fn same(&mut self, t: Ty, s: Ty) -> bool {
        self.is_same(t, s, true)
    }

    pub fn is_same(&mut self, t: Ty, s: Ty, pure: bool) -> bool {
        if t == s {
            return true;
        }
        if (self.flags(t) | self.flags(s)) & HAS_INFER == 0 {
            return self.canon(t) == self.canon(s);
        }
        let (t, s) = if pure || self.is_infer(t) {
            (t, s)
        } else {
            (s, t)
        };
        match (self.shape(t).clone(), self.shape(s).clone()) {
            (Shape::Infer(_), other) => {
                if pure {
                    let bounds = self.bounds(t, BoundKind::Eq);
                    let s = self.canon(s);
                    return bounds.iter().any(|bound| self.canon(*bound) == s);
                }
                match other {
                    Shape::Prim(_) => return false,
                    Shape::Wild { upper: true, bound } => {
                        self.add_bound(t, BoundKind::Upper, bound);
                    }
                    Shape::Wild { bound, .. } => self.add_bound(t, BoundKind::Lower, bound),
                    _ => self.add_bound(t, BoundKind::Eq, s),
                }
                true
            }
            (Shape::Class(a), Shape::Class(b)) => {
                let outer = match (a.outer, b.outer) {
                    (Some(a), Some(b)) => self.is_same(a, b, pure),
                    (None, None) => true,
                    _ => false,
                };
                a.sym == b.sym && a.erased == b.erased && outer && {
                    let (left, right) = (self.args(t), self.args(s));
                    self.are_same(&left, &right, pure)
                }
            }
            (Shape::Array(a), Shape::Array(b)) => self.is_same(a, b, pure),
            (
                Shape::Wild { upper, bound },
                Shape::Wild {
                    upper: other_upper,
                    bound: other,
                },
            ) => upper == other_upper && self.is_same(bound, other, pure),
            (
                Shape::Inter { primary, parts },
                Shape::Inter {
                    primary: other,
                    parts: others,
                },
            ) => {
                parts.len() == others.len()
                    && self.is_same(primary, other, pure)
                    && parts
                        .iter()
                        .all(|part| others.iter().any(|other| self.is_same(*part, *other, pure)))
            }
            _ => false,
        }
    }

    pub fn are_same(&mut self, left: &[Ty], right: &[Ty], pure: bool) -> bool {
        left.len() == right.len()
            && left
                .iter()
                .zip(right)
                .all(|(left, right)| self.is_same(*left, *right, pure))
    }

    pub fn contains(&mut self, types: &[Ty], ty: Ty) -> bool {
        types.contains(&ty) || types.iter().any(|known| self.same(*known, ty))
    }

    pub fn superclass(&mut self, ty: Ty) -> Option<Ty> {
        if ty == Ty::OBJECT {
            return None;
        }
        if let Some(superclass) = self.types[ty.at()].superclass {
            return superclass;
        }
        let class = self.class_shape(ty)?;
        let (sym, erased) = (class.sym, class.erased);
        let superclass = if erased {
            self.superclass_symbol(sym)
                .map(|superclass| self.erased_type(superclass))
        } else {
            let subst = self.param_subst(ty);
            self.declared_superclass(sym)
                .map(|superclass| self.subst(superclass, &subst))
        };
        self.types[ty.at()].superclass = Some(superclass);
        superclass
    }

    pub fn interfaces(&mut self, ty: Ty) -> Tys {
        if let Some(interfaces) = &self.types[ty.at()].interfaces {
            return Rc::clone(interfaces);
        }
        let Some(class) = self.class_shape(ty) else {
            return self.none();
        };
        let (sym, erased) = (class.sym, class.erased);
        let declared = self.declared_interfaces(sym);
        let interfaces: Tys = if erased {
            let symbols: Vec<_> = declared
                .iter()
                .filter_map(|ty| self.class_of(*ty))
                .collect();
            symbols.iter().map(|sym| self.erased_type(*sym)).collect()
        } else {
            let subst = self.param_subst(ty);
            self.subst_all(&declared, &subst)
        };
        self.types[ty.at()].interfaces = Some(Rc::clone(&interfaces));
        interfaces
    }

    pub fn direct_supertypes(&mut self, ty: Ty) -> Vec<Ty> {
        let mut found: Vec<Ty> = self.superclass(ty).into_iter().collect();
        for interface in self.interfaces(ty).iter() {
            if !self.contains(&found, *interface) {
                found.push(*interface);
            }
        }
        found
    }

    pub fn walk_supertypes(&mut self, ty: Ty) -> Vec<Ty> {
        let mut found = Vec::new();
        let mut seen = Vec::new();
        let mut pending = std::collections::VecDeque::from([ty]);
        while let Some(top) = pending.pop_front() {
            found.push(top);
            if let Some(superclass) = self.superclass(top)
                && !self.contains(&seen, superclass)
            {
                seen.push(superclass);
                pending.push_front(superclass);
            }
            for interface in self.interfaces(top).iter() {
                if !self.contains(&seen, *interface) {
                    seen.push(*interface);
                    pending.push_back(*interface);
                }
            }
        }
        found
    }

    pub fn supertypes(&mut self, ty: Ty) -> Tys {
        if let Some(supertypes) = &self.types[ty.at()].supertypes {
            return Rc::clone(supertypes);
        }
        let mut found = Vec::new();
        self.collect_supertypes(ty, &mut found);
        let found: Tys = found.into();
        if self.flags(ty) & HAS_CAPTURE == 0 {
            self.types[ty.at()].supertypes = Some(Rc::clone(&found));
        }
        found
    }

    fn collect_supertypes(&mut self, ty: Ty, found: &mut Vec<Ty>) {
        if self.contains(found, ty) {
            return;
        }
        match self.shape(ty).clone() {
            Shape::Var(var) => {
                found.push(ty);
                let upper = self.upper_bound(var);
                self.collect_supertypes(upper, found);
            }
            Shape::Wild { upper, bound } => {
                self.collect_supertypes(if upper { bound } else { Ty::OBJECT }, found);
            }
            Shape::Class(class) => {
                found.push(ty);
                if let Some(superclass) = self.superclass(ty) {
                    self.collect_supertypes(superclass, found);
                }
                let interfaces = self.interfaces(ty);
                for interface in interfaces.iter() {
                    self.collect_supertypes(*interface, found);
                }
                if interfaces.is_empty()
                    && self.is_interface(class.sym)
                    && !found.contains(&Ty::OBJECT)
                {
                    found.push(Ty::OBJECT);
                }
            }
            Shape::Inter { parts, .. } => {
                for part in parts.iter() {
                    self.collect_supertypes(*part, found);
                }
            }
            Shape::Array(component) => {
                found.push(ty);
                for component in self.supertypes(component).iter() {
                    let array = self.array(*component);
                    if !self.contains(found, array) {
                        found.push(array);
                    }
                }
                for own in [Ty::CLONEABLE, Ty::SERIALIZABLE, Ty::OBJECT] {
                    if !found.contains(&own) {
                        found.push(own);
                    }
                }
            }
            Shape::Prim(_) => {
                found.push(ty);
                if ty.is_numeric() {
                    let wider = (Ty::BYTE.0..=Ty::DOUBLE.0).map(Ty);
                    found.extend(wider.filter(|to| *to != ty && Self::widens(ty, *to)));
                }
            }
            _ => found.push(ty),
        }
    }

    pub const fn widens(from: Ty, to: Ty) -> bool {
        if from.0 == to.0 {
            return true;
        }
        if !from.is_numeric() || !to.is_numeric() || to.0 == Ty::CHAR.0 {
            return false;
        }
        if from.0 == Ty::CHAR.0 {
            to.0 >= Ty::INT.0
        } else {
            to.0 > from.0
        }
    }

    pub fn as_super(&mut self, ty: Ty, target: ClassId) -> Option<Ty> {
        if !ty.is_primitive() && target == ClassId::OBJECT {
            return Some(Ty::OBJECT);
        }
        self.find_super(ty, target, 0, &mut Vec::new())
    }

    fn find_super(
        &mut self,
        ty: Ty,
        target: ClassId,
        depth: u32,
        without: &mut Vec<Ty>,
    ) -> Option<Ty> {
        if depth > DEEPEST {
            return None;
        }
        match self.shape(ty).clone() {
            Shape::Class(class) => {
                if class.sym == target {
                    return Some(ty);
                }
                if without.contains(&ty) {
                    return None;
                }
                let superclass = self.superclass(ty);
                let found =
                    superclass.and_then(|next| self.find_super(next, target, depth + 1, without));
                if found.is_some() || !self.is_interface(target) && !self.is_unresolved(target) {
                    return found;
                }
                let interfaces = self.interfaces(ty);
                let found = interfaces
                    .iter()
                    .find_map(|next| self.find_super(*next, target, depth + 1, without));
                if found.is_none() {
                    without.push(ty);
                }
                found
            }
            Shape::Inter { parts, .. } => parts
                .iter()
                .find_map(|part| self.find_super(*part, target, depth + 1, without)),
            Shape::Var(var) => {
                let upper = self.upper_bound(var);
                self.find_super(upper, target, depth + 1, without)
            }
            Shape::Array(_) => {
                let declared = self.declaration(target);
                self.is_subtype(ty, declared).then_some(declared)
            }
            _ => None,
        }
    }

    pub fn is_subtype(&mut self, t: Ty, s: Ty) -> bool {
        self.convert(t, s).by_subtyping()
    }

    pub fn convert(&mut self, t: Ty, s: Ty) -> Conversion {
        self.converts(t, s, false, true)
    }

    pub fn convert_pure(&mut self, t: Ty, s: Ty) -> Conversion {
        self.converts(t, s, true, false)
    }

    fn lowest_bound(&self, ty: Ty) -> Ty {
        match self.shape(ty) {
            Shape::Wild { upper: true, .. } => Ty::NULL,
            Shape::Wild { bound, .. } => self.lowest_bound(*bound),
            Shape::Var(var) => match self.vars[var.at()].bound {
                Bound::Capture { lower, .. } => self.lowest_bound(lower),
                _ => ty,
            },
            _ => ty,
        }
    }

    fn converts(&mut self, t: Ty, s: Ty, pure: bool, capture: bool) -> Conversion {
        if t == s {
            return Conversion::Subtyping;
        }
        if s == Ty::OBJECT {
            return Conversion::when(!t.is_primitive());
        }
        if s == Ty::VOID || t == Ty::VOID {
            return Conversion::Never;
        }
        if self.conversions.depth == 0 {
            self.conversions.steps = 0;
        }
        if self.conversions.depth >= DEEPEST || self.conversions.steps >= MOST_CONVERSIONS {
            return Conversion::Never;
        }
        self.conversions.depth += 1;
        self.conversions.steps += 1;
        let found = self.converts_within(t, s, pure, capture);
        self.conversions.depth -= 1;
        found
    }

    fn converts_within(&mut self, t: Ty, s: Ty, pure: bool, capture: bool) -> Conversion {
        if self.is_infer(s) {
            if !pure {
                self.add_bound(s, BoundKind::Lower, t);
            }
            return Conversion::Subtyping;
        }
        if self.is_wild(s) || self.captured(s).is_some() {
            let lower = self.lowest_bound(s);
            if lower != Ty::NULL {
                return self.converts(t, lower, pure, false);
            }
        } else if self.has_missing_symbol(t) {
            if self.class_of(t) == self.class_of(s) {
                return self.args_contained(t, s, pure);
            }
            return Conversion::when(self.is_class_type(s));
        } else if let Shape::Inter { parts, .. } = self.shape(s) {
            let parts = Rc::clone(parts);
            let mut result = Conversion::Subtyping;
            for part in parts.iter() {
                let found = self.converts(t, *part, pure, false);
                if found.never() {
                    return found;
                }
                result = result.min(found);
            }
            return result;
        }
        let t = if capture { self.capture(t) } else { t };
        self.converts_by_shape(t, s, pure)
    }

    fn converts_by_shape(&mut self, t: Ty, s: Ty, pure: bool) -> Conversion {
        match self.shape(t).clone() {
            Shape::Var(var) => {
                if s.is_special() {
                    return Conversion::Subtyping;
                }
                if self.captured(s).is_some() || self.is_wild(s) {
                    let lower = self.lowest_bound(s);
                    return self.converts(t, lower, pure, false);
                }
                let upper = self.upper_bound(var);
                self.converts(upper, s, pure, false)
            }
            Shape::Null => Conversion::when(!s.is_primitive()),
            Shape::Unknown | Shape::Error => {
                if !pure && !matches!(self.shape(s), Shape::Unknown | Shape::Error | Shape::Void) {
                    self.converts_by_shape(s, t, pure);
                }
                Conversion::Subtyping
            }
            Shape::Void | Shape::Wild { .. } => Conversion::Never,
            Shape::Infer(_) => {
                if s == Ty::NULL || s.is_primitive() {
                    return Conversion::Never;
                }
                if !pure {
                    self.add_bound(t, BoundKind::Upper, s);
                }
                Conversion::Subtyping
            }
            Shape::Class(_) => self.class_converts(t, s, pure),
            Shape::Inter { parts, .. } => {
                let others: Tys = match self.shape(s) {
                    Shape::Inter { parts, .. } => Rc::clone(parts),
                    _ => Rc::from([s]),
                };
                for part in parts.iter() {
                    for other in others.iter() {
                        let found = self.converts(*part, *other, pure, false);
                        if found.somehow() {
                            return found;
                        }
                    }
                }
                Conversion::Never
            }
            Shape::Array(component) => {
                if s == Ty::CLONEABLE || s == Ty::SERIALIZABLE {
                    return Conversion::Subtyping;
                }
                if s.is_special() {
                    if !pure {
                        let element = self.element(t);
                        self.converts_by_shape(element, s, pure);
                    }
                    return Conversion::Subtyping;
                }
                let Some(other) = self.component(s) else {
                    return Conversion::Never;
                };
                if component.is_primitive() || other.is_primitive() {
                    return Conversion::when(component == other);
                }
                self.converts(component, other, pure, false)
            }
            Shape::Prim(_) => Conversion::when(Self::widens(t, s)),
        }
    }

    fn class_converts(&mut self, t: Ty, s: Ty, pure: bool) -> Conversion {
        if s.is_special() {
            if !pure {
                for arg in self.args(t).iter() {
                    self.arg_contains(*arg, s, pure);
                }
            }
            return Conversion::Subtyping;
        }
        let Some(target) = self.class_of(s) else {
            return Conversion::Never;
        };
        let Some(declared) = self.as_super(t, target) else {
            return Conversion::Never;
        };
        if self.is_raw(s) {
            return Conversion::Subtyping;
        }
        self.args_contained(declared, s, pure)
    }

    pub fn is_unbounded(&self, ty: Ty) -> bool {
        ty == Ty::ANY
    }

    fn args_contained(&mut self, t: Ty, s: Ty, pure: bool) -> Conversion {
        let (args, wanted) = (self.args(t), self.args(s));
        if args.is_empty() {
            if wanted.is_empty() {
                let erased = |ty: Option<&ClassTy>| ty.is_some_and(|class| class.erased);
                if erased(self.class_shape(t)) && !erased(self.class_shape(s)) {
                    return Conversion::UncheckedSilent;
                }
                return Conversion::Subtyping;
            }
            return if wanted.iter().all(|arg| self.is_unbounded(*arg)) {
                Conversion::UncheckedSilent
            } else {
                Conversion::Unchecked
            };
        }
        if wanted.is_empty() {
            return Conversion::Subtyping;
        }
        if args.len() != wanted.len() {
            return Conversion::Never;
        }
        let mut result = Conversion::Subtyping;
        for (arg, wanted) in args.iter().zip(wanted.iter()) {
            let found = self.arg_contains(*wanted, *arg, pure);
            if found.never() {
                return found;
            }
            result = result.min(found);
        }
        result
    }

    fn arg_contains(&mut self, s: Ty, t: Ty, pure: bool) -> Conversion {
        if self.is_same(s, t, pure) {
            return Conversion::Subtyping;
        }
        let Shape::Wild { upper, bound } = *self.shape(s) else {
            return Conversion::Never;
        };
        if let Some((_, wild)) = self.captured(t)
            && self.same(wild, s)
        {
            return Conversion::Subtyping;
        }
        if upper {
            let t = self.wild_upper(t);
            self.converts(t, bound, pure, false)
        } else {
            let mut t = t;
            while let Shape::Wild { upper, bound } = *self.shape(t) {
                t = if upper { Ty::NULL } else { bound };
            }
            self.converts(bound, t, pure, false)
        }
    }

    fn wild_upper(&mut self, ty: Ty) -> Ty {
        match *self.shape(ty) {
            Shape::Wild { upper: true, bound } => self.wild_upper(bound),
            Shape::Wild { bound, .. } => match self.var_of(bound) {
                Some(var) => self.upper_bound(var),
                None => ty,
            },
            Shape::Var(var) if self.captured(ty).is_some() => {
                let upper = self.upper_bound(var);
                self.wild_upper(upper)
            }
            _ => ty,
        }
    }

    pub fn is_wild_parameterized(&mut self, ty: Ty) -> bool {
        self.class_shape(ty)
            .is_some_and(|class| class.args.iter().any(|arg| self.is_wild(*arg)))
    }

    pub fn capture(&mut self, ty: Ty) -> Ty {
        let Some(class) = self.class_shape(ty).cloned() else {
            return ty;
        };
        let outer = class.outer.map(|outer| self.capture(outer));
        if outer == class.outer && !self.is_wild_parameterized(ty) {
            return ty;
        }
        let args = self.args(ty);
        let formals = self.formals(class.sym);
        let fresh: Vec<Ty> = args
            .iter()
            .map(|arg| {
                if !self.is_wild(*arg) {
                    return *arg;
                }
                self.fresh_capture(*arg, Ty::NULL, Ty::OBJECT)
            })
            .collect();
        let formed = formals.len() == fresh.len();
        let subst: Vec<(Ty, Ty)> = if formed {
            formals.iter().copied().zip(fresh.iter().copied()).collect()
        } else {
            Vec::new()
        };
        for (index, (arg, fresh)) in args.iter().zip(&fresh).enumerate() {
            let Shape::Wild { upper, bound } = *self.shape(*arg) else {
                continue;
            };
            let previous = match formals.get(index).and_then(|formal| self.var_of(*formal)) {
                Some(var) if formed => self.upper_bound(var),
                _ => Ty::OBJECT,
            };
            let mut top = self.subst(previous, &subst);
            if upper && *arg != Ty::ANY {
                top = self.glb(&[top, bound]).unwrap_or(bound);
            }
            let lower = if upper { Ty::NULL } else { bound };
            if let Some(var) = self.var_of(*fresh) {
                let var = &mut self.vars[var.at()];
                var.upper = Some(top);
                var.bound = Bound::Capture { wild: *arg, lower };
            }
        }
        match outer {
            Some(outer) => self.select_inner(outer, class.sym, &fresh),
            None => self.with_args(ty, &fresh),
        }
    }

    pub fn fresh_capture(&mut self, wild: Ty, lower: Ty, upper: Ty) -> Ty {
        let owner = Owner::Class(ClassId::OBJECT);
        let var = self.add_var("capture".into(), owner, Bound::Capture { wild, lower });
        self.vars[var.at()].upper = Some(upper);
        self.vars[var.at()].ty
    }

    pub fn same_symbol(&mut self, t: Ty, s: Ty) -> bool {
        match (self.shape(t).clone(), self.shape(s).clone()) {
            (Shape::Class(a), Shape::Class(b)) => a.sym == b.sym,
            (Shape::Array(a), Shape::Array(b)) => {
                let bare = |engine: &mut Self, ty| {
                    if matches!(engine.shape(ty), Shape::Inter { .. } | Shape::Infer(_))
                        || engine.captured(ty).is_some()
                    {
                        engine.erasure(ty)
                    } else {
                        ty
                    }
                };
                let (a, b) = (bare(self, a), bare(self, b));
                self.same_symbol(a, b)
            }
            (Shape::Var(a), Shape::Var(b)) => {
                a == b || self.captured(t).is_some() && self.captured(s).is_some()
            }
            (Shape::Inter { .. } | Shape::Null | Shape::Wild { .. }, other) => {
                matches!(
                    other,
                    Shape::Inter { .. } | Shape::Null | Shape::Wild { .. }
                )
            }
            _ => t == s,
        }
    }

    pub fn most_specific(&mut self, types: &[Ty]) -> Vec<Ty> {
        let mut result = Vec::new();
        for v in types {
            let beaten = types.iter().any(|w| {
                if self.same(*w, *v) || self.has_missing_element(*w) {
                    return false;
                }
                let found = self.converts(*w, *v, true, false);
                found.by_subtyping() || found.silent() && !self.same_symbol(*w, *v)
            });
            if !beaten && !self.contains(&result, *v) {
                result.push(*v);
            }
        }
        result
    }

    fn is_exclusive_bound(&self, ty: Ty) -> bool {
        !self.is_interface_type(ty) && !self.is_infer(ty) && !self.is_unresolved_type(ty)
    }

    pub fn glb(&mut self, types: &[Ty]) -> Option<Ty> {
        if let [only] = types {
            return Some(*only);
        }
        let mut flat = Vec::new();
        for ty in types {
            match self.shape(*ty) {
                Shape::Inter { parts, .. } => flat.extend(parts.iter().copied()),
                Shape::Prim(_) | Shape::Wild { .. } => return None,
                _ if *ty == Ty::OBJECT => {}
                _ => flat.push(*ty),
            }
        }
        match flat.as_slice() {
            [] => return Some(Ty::OBJECT),
            [only] => return Some(*only),
            _ => {}
        }
        let specific = self.most_specific(&flat);
        if let [only] = specific.as_slice() {
            return Some(*only);
        }
        let mut primary = None;
        let mut parts = Vec::new();
        for ty in specific {
            if !self.is_exclusive_bound(ty) {
                parts.push(ty);
                continue;
            }
            let Some(known) = primary else {
                primary = Some(ty);
                continue;
            };
            if let (Some(a), Some(b)) = (self.component(ty), self.component(known)) {
                let component = if self.same(a, b) {
                    a
                } else {
                    self.glb(&[a, b])?
                };
                primary = Some(self.array(component));
                continue;
            }
            let (own, other) = (self.erasure(ty), self.erasure(known));
            if self.converts(own, other, true, false).silent() {
                primary = Some(ty);
            } else if !self.converts(other, own, true, false).silent() {
                return None;
            }
        }
        let primary = primary.unwrap_or(Ty::OBJECT);
        if primary != Ty::OBJECT {
            parts.insert(0, primary);
        }
        if let [only] = parts.as_slice() {
            return Some(*only);
        }
        Some(self.intern(Shape::Inter {
            primary,
            parts: parts.into(),
        }))
    }

    pub fn lub(&mut self, types: &[Ty]) -> Ty {
        self.merged = 0;
        self.lub_with(types, &mut Vec::new())
    }

    fn lub_with(&mut self, types: &[Ty], active: &mut Vec<(Ty, Ty)>) -> Ty {
        let mut us: Vec<Ty> = Vec::new();
        for ty in types {
            if *ty != Ty::NULL && !self.contains(&us, *ty) {
                us.push(*ty);
            }
        }
        match us.as_slice() {
            [] => return Ty::NULL,
            [only] => return *only,
            _ => {}
        }
        let mut union: Vec<Ty> = Vec::new();
        let mut erased: Option<Vec<Ty>> = None;
        for u in us {
            let supers = self.supertypes(u.boxed());
            let mut own: Vec<Ty> = Vec::new();
            for ty in supers.iter() {
                let bare = if self.is_type_var(*ty) {
                    *ty
                } else {
                    self.erasure(*ty)
                };
                if !self.contains(&own, bare) {
                    own.push(bare);
                }
                if !self.contains(&union, *ty) {
                    union.push(*ty);
                }
            }
            erased = Some(match erased {
                Some(known) => known
                    .into_iter()
                    .filter(|ty| self.contains(&own, *ty))
                    .collect(),
                None => own,
            });
        }
        let specific = self.most_specific(&erased.unwrap_or_default());
        let mut best = Vec::new();
        for ty in specific {
            let mut found = ty;
            if self.is_raw(ty) && self.is_class_type(ty) {
                let mut merged = None;
                for candidate in &union {
                    if !self.is_class_type(*candidate) || self.is_raw(*candidate) {
                        continue;
                    }
                    let bare = self.erasure(*candidate);
                    if self.same(bare, ty) {
                        merged = Some(match merged {
                            Some(known) => self.least_containing(known, *candidate, active),
                            None => *candidate,
                        });
                    }
                }
                found = merged.unwrap_or(ty);
            }
            best.push(found);
        }
        if best.is_empty() {
            return Ty::OBJECT;
        }
        self.glb(&best).unwrap_or(Ty::ERROR)
    }

    fn least_containing(&mut self, t: Ty, s: Ty, active: &mut Vec<(Ty, Ty)>) -> Ty {
        let (left, right) = (self.args(t), self.args(s));
        let args: Vec<Ty> = left
            .iter()
            .zip(right.iter())
            .map(|(left, right)| self.least_argument(*left, *right, active))
            .collect();
        self.with_args(t, &args)
    }

    fn least_argument(&mut self, t: Ty, s: Ty, active: &mut Vec<(Ty, Ty)>) -> Ty {
        let repeated = active
            .clone()
            .iter()
            .any(|(left, right)| self.same(*left, t) && self.same(*right, s));
        self.merged += 1;
        if repeated || self.merged > MOST_MERGED {
            return Ty::ANY;
        }
        if self.same(t, s) {
            return t;
        }
        active.push((t, s));
        let bound = |engine: &Self, ty: Ty, wanted: bool| match *engine.shape(ty) {
            Shape::Wild { upper, bound } if upper == wanted => bound,
            Shape::Wild { upper: true, .. } => Ty::NULL,
            Shape::Wild { .. } => Ty::OBJECT,
            _ => ty,
        };
        let result = match (self.shape(t).clone(), self.shape(s).clone()) {
            (Shape::Wild { upper: true, .. }, Shape::Wild { upper: false, .. }) => Ty::ANY,
            (_, Shape::Wild { upper: false, .. }) => {
                let parts = [bound(self, t, false), bound(self, s, false)];
                let lower = self.glb(&parts).unwrap_or(Ty::ERROR);
                self.wildcard(false, lower)
            }
            _ => {
                let parts = [bound(self, t, true), bound(self, s, true)];
                let upper = self.lub_with(&parts, active);
                self.wildcard(true, upper)
            }
        };
        active.pop();
        result
    }

    pub fn project_up(&mut self, ty: Ty) -> Ty {
        if self.flags(ty) & HAS_CAPTURE == 0 {
            return ty;
        }
        self.project(ty, true, &mut Stops::default()).unwrap_or(ty)
    }

    fn project(&mut self, ty: Ty, up: bool, stops: &mut Stops) -> Option<Ty> {
        match self.shape(ty).clone() {
            Shape::Null if !up => None,
            Shape::Var(var) => self.project_var(ty, var, up, stops),
            Shape::Wild { upper, bound } => {
                let above = self.project(bound, true, stops).unwrap_or(bound);
                if above == bound {
                    return Some(ty);
                }
                if upper == up {
                    return Some(self.wildcard(upper, above));
                }
                match self.project(bound, false, stops) {
                    Some(below) => Some(self.wildcard(upper, below)),
                    None if up => Some(Ty::ANY),
                    None => None,
                }
            }
            Shape::Class(class) if class.kind == Kind::Parameterized => {
                self.project_args(ty, &class, up, stops)
            }
            Shape::Inter { parts, .. } => {
                let mapped = parts
                    .iter()
                    .map(|part| self.project(*part, up, stops))
                    .collect::<Option<Vec<Ty>>>()?;
                if *mapped == *parts {
                    return Some(ty);
                }
                Some(self.glb(&mapped).unwrap_or(ty))
            }
            Shape::Array(component) => {
                let mapped = self.project(component, up, stops)?;
                Some(self.array(mapped))
            }
            _ => Some(ty),
        }
    }

    fn project_var(&mut self, ty: Ty, var: VarId, up: bool, stops: &mut Stops) -> Option<Ty> {
        if self.captured(ty).is_none() {
            return Some(ty);
        }
        let bound = if up {
            self.upper_bound(var)
        } else {
            self.lower_bound(var)
        };
        let entered = stops.seen.contains(&ty);
        let stack = if entered {
            &mut stops.again
        } else {
            &mut stops.fresh
        };
        if stack.contains(&ty) {
            return up.then_some(ty);
        }
        stack.push(ty);
        let result = self.project(bound, up, stops);
        let stack = if entered {
            &mut stops.again
        } else {
            &mut stops.fresh
        };
        stack.retain(|active| *active != ty);
        result
    }

    fn project_args(&mut self, ty: Ty, class: &ClassTy, up: bool, stops: &mut Stops) -> Option<Ty> {
        let formals = self.formals(class.sym);
        let mut args = Vec::with_capacity(class.args.len());
        let mut changed = false;
        for (index, arg) in class.args.iter().enumerate() {
            let is_var = self.is_type_var(*arg);
            let above = if is_var && stops.seen.contains(arg) {
                Some(*arg)
            } else {
                if is_var {
                    stops.seen.push(*arg);
                }
                self.project(*arg, up, stops)
            };
            if above == Some(*arg) {
                if self.captured(*arg).is_some() {
                    args.push(Ty::ANY);
                    changed = true;
                } else {
                    args.push(*arg);
                }
                continue;
            }
            if !up {
                return None;
            }
            let above = above.unwrap_or(*arg);
            changed = true;
            if self.is_wild(above) {
                args.push(above);
                continue;
            }
            let formal = formals.get(index).and_then(|formal| self.var_of(*formal));
            let bound = match formal {
                Some(var) => self.upper_bound(var),
                None => Ty::OBJECT,
            };
            let covered = above == Ty::OBJECT
                || !self.mentions(bound, &formals) && self.is_subtype(bound, above);
            args.push(if covered {
                match self.project(*arg, false, stops) {
                    Some(below) => self.wildcard(false, below),
                    None => Ty::ANY,
                }
            } else {
                self.wildcard(true, above)
            });
        }
        Some(if changed {
            self.with_args(ty, &args)
        } else {
            ty
        })
    }

    pub fn sig_of(&mut self, owner: Ty, sym: MethodId) -> Rc<Sig> {
        if let Some(sig) = self.sigs.get(&(owner, sym)) {
            return Rc::clone(sig);
        }
        let raw = self.raw_sig(sym);
        let sig = if self.component(owner).is_some() {
            Sig {
                owner,
                sym,
                vars: Rc::from([]),
                params: Rc::clone(&raw.params),
                ret: owner,
                thrown: self.none(),
                adapted: None,
            }
        } else {
            let is_accessor = matches!(self.method(sym).origin, MethodOrigin::Accessor(_));
            let subst = self.param_subst(owner);
            let erased = self.is_raw(owner);
            let formals: Vec<Ty> = subst.iter().map(|(var, _)| *var).collect();
            let mut adapt = |ty: Ty| {
                if !erased {
                    self.subst(ty, &subst)
                } else if self.mentions(ty, &formals) {
                    self.erasure(ty)
                } else {
                    ty
                }
            };
            let params = raw.params.iter().map(|ty| adapt(*ty)).collect();
            let ret = if is_accessor { raw.ret } else { adapt(raw.ret) };
            let thrown = raw.thrown.iter().map(|ty| adapt(*ty)).collect();
            let vars = self.method_vars(sym);
            let vars = vars
                .iter()
                .map(|var| {
                    let upper = self.upper_bound(*var);
                    Param {
                        var: self.vars[var.at()].ty,
                        bound: self.subst(upper, &subst),
                    }
                })
                .collect();
            Sig {
                owner,
                sym,
                vars,
                params,
                ret,
                thrown,
                adapted: None,
            }
        };
        let sig = Rc::new(sig);
        self.sigs.insert((owner, sym), Rc::clone(&sig));
        sig
    }

    pub fn erased_sig(&mut self, sig: &Rc<Sig>) -> Rc<Sig> {
        if sig.sym == MethodId::UNRESOLVED {
            return Rc::clone(sig);
        }
        let owner = self.erasure(sig.owner);
        if self.component(owner).is_some() {
            return self.sig_of(owner, sig.sym);
        }
        Rc::new(Sig {
            owner,
            sym: sig.sym,
            vars: Rc::from([]),
            params: sig.params.iter().map(|ty| self.erasure(*ty)).collect(),
            ret: self.erasure(sig.ret),
            thrown: sig.thrown.iter().map(|ty| self.erasure(*ty)).collect(),
            adapted: None,
        })
    }

    pub fn subst_sig(&mut self, sig: &Rc<Sig>, subst: &[(Ty, Ty)]) -> Rc<Sig> {
        if subst.is_empty() || sig.sym == MethodId::UNRESOLVED {
            return Rc::clone(sig);
        }
        Rc::new(Sig {
            params: self.subst_all(&sig.params, subst),
            ret: self.subst(sig.ret, subst),
            thrown: self.subst_all(&sig.thrown, subst),
            vars: Rc::clone(&sig.vars),
            adapted: Some(Self::adapted(sig)),
            ..**sig
        })
    }

    pub fn adapted(sig: &Rc<Sig>) -> Rc<Sig> {
        Rc::clone(sig.adapted.as_ref().unwrap_or(sig))
    }

    pub fn same_vars(&mut self, m1: &Sig, m2: &Sig) -> bool {
        if m1.vars.len() != m2.vars.len() {
            return false;
        }
        let subst: Vec<(Ty, Ty)> = m2
            .vars
            .iter()
            .zip(m1.vars.iter())
            .map(|(from, to)| (from.var, to.var))
            .collect();
        m1.vars.iter().zip(m2.vars.iter()).all(|(p1, p2)| {
            let bound = self.subst(p2.bound, &subst);
            self.same(p1.bound, bound)
        })
    }

    fn same_name(&self, m1: &Sig, m2: &Sig) -> bool {
        self.method(m1.sym).name == self.method(m2.sym).name
    }

    fn same_signature(&mut self, m1: &Sig, m2: &Sig) -> bool {
        if !self.same_name(m1, m2) || m1.params.len() != m2.params.len() || !self.same_vars(m1, m2)
        {
            return false;
        }
        let subst: Vec<(Ty, Ty)> = m2
            .vars
            .iter()
            .zip(m1.vars.iter())
            .map(|(from, to)| (from.var, to.var))
            .collect();
        m1.params.iter().zip(m2.params.iter()).all(|(p1, p2)| {
            let p2 = self.subst(*p2, &subst);
            self.same(*p1, p2)
        })
    }

    pub fn is_same_sig(&mut self, m1: &Sig, m2: &Sig) -> bool {
        self.same(m1.owner, m2.owner) && self.same_signature(m1, m2)
    }

    pub fn is_sub_signature(&mut self, m1: &Rc<Sig>, m2: &Rc<Sig>) -> bool {
        if m1.params.len() != m2.params.len() || !self.same_name(m1, m2) {
            return false;
        }
        match (m1.vars.is_empty(), m2.vars.is_empty()) {
            (false, true) => false,
            (true, false) => {
                let m2 = self.erased_sig(m2);
                self.same_signature(m1, &m2)
            }
            _ => self.same_signature(m1, m2),
        }
    }

    pub fn override_equivalent(&mut self, m1: &Rc<Sig>, m2: &Rc<Sig>) -> bool {
        if m1.params.len() != m2.params.len() {
            return false;
        }
        if Rc::ptr_eq(m1, m2) {
            return true;
        }
        if !self.same_name(m1, m2) {
            return false;
        }
        let same = m1.params.iter().zip(m2.params.iter()).all(|(p1, p2)| {
            let (p1, p2) = (self.erasure(*p1), self.erasure(*p2));
            self.same(p1, p2)
        });
        same && (m1.vars.is_empty() || m2.vars.is_empty() || self.same_vars(m1, m2))
    }

    pub fn is_return_substitutable(&mut self, m1: &Rc<Sig>, m2: &Rc<Sig>) -> bool {
        let (r1, r2) = (m1.ret, m2.ret);
        if r1 == Ty::VOID || r1.is_primitive() {
            return r1 == r2;
        }
        if self.same_vars(m1, m2) {
            let subst: Vec<(Ty, Ty)> = m1
                .vars
                .iter()
                .zip(m2.vars.iter())
                .map(|(from, to)| (from.var, to.var))
                .collect();
            let r1 = self.subst(r1, &subst);
            if self.convert(r1, r2).somehow() {
                return true;
            }
        }
        !self.same_signature(m1, m2) && {
            let r2 = self.erasure(r2);
            self.same(r1, r2)
        }
    }

    pub fn is_overridable_in(&self, method: MethodId, origin: Option<ClassId>) -> bool {
        let method = self.method(method);
        if method.name == "<init>" {
            return false;
        }
        let interface = origin.is_some_and(|origin| self.is_interface(origin));
        match method.flags & access::VISIBILITY {
            access::PUBLIC => true,
            access::PROTECTED => !interface,
            0 => {
                !interface
                    && origin.is_some_and(|origin| {
                        self.class(origin).package == self.class(method.owner).package
                    })
            }
            _ => false,
        }
    }

    pub fn is_default_method(&self, method: MethodId) -> bool {
        let method = self.method(method);
        let mask = access::ABSTRACT | access::PUBLIC | access::STATIC;
        method.flags & mask == access::PUBLIC && self.is_interface(method.owner)
    }

    pub fn is_abstract(&self, method: MethodId) -> bool {
        self.method(method).flags & access::ABSTRACT != 0
    }

    pub fn is_static(&self, method: MethodId) -> bool {
        self.method(method).flags & access::STATIC != 0
    }

    pub fn overrides(&mut self, m1: &Rc<Sig>, m2: &Rc<Sig>, origin: Ty) -> bool {
        if self.method(m1.sym).name == "<init>" || self.method(m2.sym).name == "<init>" {
            return self.is_same_sig(m1, m2);
        }
        let own = self.class_of(m1.owner);
        let Some(other) = self.class_of(m2.owner) else {
            return false;
        };
        if self.is_overridable_in(m2.sym, own)
            && let Some(owner) = self.as_super(m1.owner, other)
        {
            let m2 = self.sig_of(owner, m2.sym);
            if self.is_sub_signature(m1, &m2) {
                return true;
            }
        }
        let Some(own) = own else {
            return false;
        };
        let site = self.class_of(origin);
        if self.is_abstract(m1.sym)
            || !self.is_abstract(m2.sym) && !self.is_default_method(m2.sym)
            || !self.is_overridable_in(m2.sym, site)
        {
            return false;
        }
        let (Some(a), Some(b)) = (self.as_super(origin, own), self.as_super(origin, other)) else {
            return false;
        };
        let (m1, m2) = (self.sig_of(a, m1.sym), self.sig_of(b, m2.sym));
        self.is_sub_signature(&m1, &m2)
    }

    fn shadows(&self, m1: MethodId, m2: MethodId, site: Ty) -> Option<bool> {
        let (c1, c2) = (self.method(m1).owner, self.method(m2).owner);
        let mut class = self.class_of(site);
        let (mut first, mut second) = (None, None);
        let mut height = 0;
        while let Some(current) = class {
            if current == c1 {
                first = Some(height);
            }
            if current == c2 {
                second = Some(height);
            }
            class = self.class(current).outer;
            height += 1;
        }
        let (first, second) = (first?, second?);
        (first != second).then_some(first < second)
    }

    pub fn always_precedes(&mut self, m1: &Rc<Sig>, m2: &Rc<Sig>, site: Ty) -> Option<bool> {
        if self.overrides(m1, m2, site) {
            return Some(true);
        }
        if self.overrides(m2, m1, site) {
            return Some(false);
        }
        let (a1, a2) = (self.is_abstract(m1.sym), self.is_abstract(m2.sym));
        if a1 != a2 {
            return Some(!a1);
        }
        if a1 {
            let c1 = !self.is_interface(self.method(m1.sym).owner);
            let c2 = !self.is_interface(self.method(m2.sym).owner);
            return if c1 && c2 { None } else { Some(c1) };
        }
        let flags = self.method(m1.sym).flags | self.method(m2.sym).flags;
        if flags & access::PRIVATE != 0 && self.is_class_type(site) {
            return self.shadows(m1.sym, m2.sym, site);
        }
        None
    }

    pub fn most_specific_sigs(&mut self, sigs: Vec<Rc<Sig>>, site: Ty) -> Vec<Rc<Sig>> {
        let mut kept: Vec<Rc<Sig>> = Vec::new();
        'next: for sig in sigs {
            let mut at = 0;
            while let Some(existing) = kept.get(at).cloned() {
                let wins = if self.override_equivalent(&existing, &sig) {
                    self.always_precedes(&existing, &sig, site)
                } else {
                    None
                };
                match wins {
                    Some(true) => continue 'next,
                    Some(false) => {
                        kept.remove(at);
                    }
                    None => at += 1,
                }
            }
            kept.push(sig);
        }
        kept
    }

    pub fn methods_where(
        &mut self,
        ty: Ty,
        accept: &mut dyn FnMut(&mut Self, MethodId) -> bool,
    ) -> Vec<Rc<Sig>> {
        let mut found = Vec::new();
        self.collect_methods(ty, accept, &mut found);
        found
    }

    fn collect_methods(
        &mut self,
        ty: Ty,
        accept: &mut dyn FnMut(&mut Self, MethodId) -> bool,
        found: &mut Vec<Rc<Sig>>,
    ) {
        match self.shape(ty).clone() {
            Shape::Class(_) => {
                for owner in self.walk_supertypes(ty) {
                    self.collect_declared(owner, accept, found);
                }
            }
            Shape::Var(var) => {
                let upper = self.upper_bound(var);
                self.collect_methods(upper, accept, found);
            }
            Shape::Wild { upper, bound } => {
                self.collect_methods(if upper { bound } else { Ty::OBJECT }, accept, found);
            }
            Shape::Inter { parts, .. } => {
                for part in parts.iter() {
                    self.collect_methods(*part, accept, found);
                }
            }
            Shape::Array(_) => {
                self.collect_declared(ty, accept, found);
                self.collect_methods(Ty::OBJECT, accept, found);
            }
            _ => {}
        }
    }

    pub fn collect_declared(
        &mut self,
        owner: Ty,
        accept: &mut dyn FnMut(&mut Self, MethodId) -> bool,
        found: &mut Vec<Rc<Sig>>,
    ) {
        if self.component(owner).is_some() {
            if accept(self, MethodId::ARRAY_CLONE) {
                found.push(self.sig_of(owner, MethodId::ARRAY_CLONE));
            }
            return;
        }
        let Some(class) = self.class_of(owner) else {
            return;
        };
        for method in &self.members(class).methods {
            if accept(self, *method) {
                found.push(self.sig_of(owner, *method));
            }
        }
    }

    pub fn is_accessible(&mut self, method: MethodId, site: ClassId) -> bool {
        let flags = self.method(method).flags;
        if flags & access::PUBLIC != 0 {
            return true;
        }
        let owner = self.method(method).owner;
        if flags & access::PRIVATE != 0 {
            return self.nest_root(site) == self.nest_root(owner);
        }
        if self.class(site).package == self.class(owner).package {
            return true;
        }
        if flags & access::PROTECTED == 0 {
            return false;
        }
        let mut class = Some(site);
        for _ in 0..DEEPEST {
            let Some(current) = class else {
                return false;
            };
            if current == owner {
                return true;
            }
            class = self.superclass_symbol(current);
        }
        false
    }

    pub fn methods_of(
        &mut self,
        ty: Ty,
        name: &str,
        only_static: bool,
        site: ClassId,
    ) -> Vec<Rc<Sig>> {
        let of_interface = self.is_interface_type(ty);
        let mut accept = |engine: &mut Engine<'_, 's>, method: MethodId| {
            engine.method(method).name == name
                && (!only_static
                    || engine.is_static(method)
                        && (of_interface || !engine.is_interface(engine.method(method).owner)))
                && engine.is_accessible(method, site)
        };
        if only_static && of_interface {
            let mut found = Vec::new();
            self.collect_declared(ty, &mut accept, &mut found);
            return found;
        }
        let found = self.methods_where(ty, &mut accept);
        self.most_specific_sigs(found, ty)
    }

    pub fn member_source(&mut self, ty: Ty) -> Ty {
        match self.shape(ty).clone() {
            Shape::Var(var) => {
                let upper = self.upper_bound(var);
                self.member_source(upper)
            }
            Shape::Inter { parts, .. } => {
                let parts: Vec<Ty> = parts.iter().map(|part| self.member_source(*part)).collect();
                self.glb(&parts).unwrap_or(ty)
            }
            _ => self.capture(ty),
        }
    }

    pub fn as_class_type(&mut self, ty: Ty) -> Option<Ty> {
        match self.shape(ty).clone() {
            Shape::Class(_) => Some(ty),
            Shape::Inter { primary, parts } if self.is_class_type(primary) => {
                Some(self.induced_class(ty, primary, Self::interfaces_of(primary, &parts)))
            }
            _ => None,
        }
    }

    pub fn non_wildcard(&mut self, ty: Ty) -> Option<Ty> {
        let class = self.class_shape(ty)?;
        let sym = class.sym;
        let args = self.args(ty);
        if !args.iter().any(|arg| self.is_wild(*arg)) {
            return Some(ty);
        }
        let formals = self.formals(sym);
        let mut found = Vec::new();
        for (arg, formal) in args.iter().zip(formals.iter()) {
            let Shape::Wild { upper, bound } = *self.shape(*arg) else {
                found.push(*arg);
                continue;
            };
            let limit = match self.var_of(*formal) {
                Some(var) => self.upper_bound(var),
                None => Ty::OBJECT,
            };
            if self.mentions(limit, &formals) {
                return None;
            }
            found.push(if *arg == Ty::ANY {
                limit
            } else if upper {
                self.glb(&[bound, limit])?
            } else {
                bound
            });
        }
        Some(self.with_args(ty, &found))
    }

    pub fn functional_method(&mut self, ty: Ty) -> Option<Rc<Sig>> {
        let candidate = self.as_class_type(ty)?;
        if self.is_parameterized(candidate) {
            let candidate = self.non_wildcard(candidate)?;
            return self.function_of(candidate);
        }
        if self.is_raw(candidate) {
            let declared = self.generic_declaration(candidate);
            let function = self.function_of(declared)?;
            return Some(self.erased_sig(&function));
        }
        self.function_of(candidate)
    }

    fn function_of(&mut self, ty: Ty) -> Option<Rc<Sig>> {
        let class = self.class_of(ty)?;
        if !self.is_interface(class) || self.has(class, access::ANNOTATION) {
            return None;
        }
        let found = self.methods_where(ty, &mut |engine, method| !engine.is_static(method));
        let mut groups: Vec<Vec<Rc<Sig>>> = Vec::new();
        for sig in found {
            if self.is_declared_in_object(&sig) {
                continue;
            }
            let known = groups
                .iter()
                .position(|group| group.first().is_some_and(|m| self.same_name(m, &sig)));
            match known.and_then(|at| groups.get_mut(at)) {
                Some(group) => group.push(sig),
                None => groups.push(vec![sig]),
            }
        }
        let mut candidates = Vec::new();
        for group in groups {
            for sig in self.most_specific_sigs(group, ty) {
                if self.is_abstract(sig.sym) {
                    candidates.push(sig);
                }
            }
        }
        if let [only] = candidates.as_slice() {
            return Some(Rc::clone(only));
        }
        let mut best: Option<Rc<Sig>> = None;
        for candidate in &candidates {
            let fits = candidates.iter().all(|other| {
                self.is_sub_signature(candidate, other)
                    && self.is_return_substitutable(candidate, other)
            });
            if !fits {
                continue;
            }
            let better = match &best {
                Some(best) => self.is_subtype(candidate.ret, best.ret),
                None => true,
            };
            if better {
                best = Some(Rc::clone(candidate));
            }
        }
        best
    }

    fn is_declared_in_object(&mut self, sig: &Rc<Sig>) -> bool {
        let methods = self.members(ClassId::OBJECT);
        methods.methods.iter().any(|method| {
            self.method(*method).flags & access::PUBLIC != 0
                && self.method(*method).name == self.method(sig.sym).name
                && {
                    let own = self.sig_of(Ty::OBJECT, *method);
                    self.same_signature(sig, &own)
                }
        })
    }

    pub fn unary_promotion(ty: Ty) -> Ty {
        let ty = ty.unboxed();
        if ty == Ty::BYTE || ty == Ty::SHORT || ty == Ty::CHAR {
            return Ty::INT;
        }
        if ty.is_numeric() || ty == Ty::UNKNOWN {
            ty
        } else {
            Ty::ERROR
        }
    }

    pub fn binary_promotion(t: Ty, s: Ty) -> Ty {
        let (t, s) = (t.unboxed(), s.unboxed());
        for wide in [Ty::DOUBLE, Ty::FLOAT, Ty::LONG] {
            if t == wide || s == wide {
                return wide;
            }
        }
        if t.is_numeric() && s.is_numeric() {
            Ty::INT
        } else {
            Ty::ERROR
        }
    }

    pub fn converts_boxing(&mut self, t: Ty, s: Ty) -> bool {
        if t.is_special() {
            return true;
        }
        if self.is_infer(t) || self.is_infer(s) {
            return self.is_subtype(t.boxed(), s.boxed());
        }
        if t.is_primitive() == s.is_primitive() {
            return self.is_subtype(t, s);
        }
        let t = if t.is_primitive() {
            t.boxed()
        } else {
            t.unboxed()
        };
        self.convert(t, s).somehow()
    }

    pub fn converts_in_cast(&mut self, t: Ty, s: Ty) -> bool {
        if t.is_special() || t.is_primitive() == s.is_primitive() {
            return self.converts_boxing(t, s);
        }
        let s = if t.is_primitive() { s } else { s.boxed() };
        self.is_subtype(t.boxed(), s)
    }
}

#[derive(Debug, Default)]
struct Stops {
    seen: Vec<Ty>,
    fresh: Vec<Ty>,
    again: Vec<Ty>,
}

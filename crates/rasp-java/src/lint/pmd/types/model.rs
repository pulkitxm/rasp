use crate::arena::Arena;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};
use std::ops::{Deref, DerefMut};
use std::rc::Rc;

use super::constant::Folded;
use super::infer::Inference;
use super::scope::{Group, Meaning};
use super::source::{Rank, Source, rank};
use super::table::{self, Entry};
use crate::ast::Id;
use crate::lint::File;

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Fast(u64);

impl Hasher for Fast {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let word = chunk
                .iter()
                .fold(0_u64, |word, byte| word << 8 | u64::from(*byte));
            self.write_u64(word);
        }
    }

    fn write_u8(&mut self, value: u8) {
        self.write_u64(u64::from(value));
    }

    fn write_u32(&mut self, value: u32) {
        self.write_u64(u64::from(value));
    }

    fn write_u64(&mut self, value: u64) {
        self.0 = (self.0.rotate_left(5) ^ value).wrapping_mul(0x517c_c1b7_2722_0a95);
    }

    fn write_usize(&mut self, value: usize) {
        self.write_u64(value as u64);
    }
}

pub(super) type Map<K, V> = HashMap<K, V, BuildHasherDefault<Fast>>;
pub(super) type Name<'s> = Cow<'s, str>;
pub(super) type Tys = Rc<[Ty]>;
pub(super) type Subst = Rc<[(Ty, Ty)]>;

macro_rules! ids {
    ($($vis:vis $name:ident)*) => {$(
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        $vis struct $name(pub u32);

        impl $name {
            $vis const fn at(self) -> usize {
                self.0 as usize
            }
        }
    )*};
}

ids!(pub Ty pub ClassId pub MethodId pub FieldId pub(crate) VarId);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum Prim {
    Boolean,
    Char,
    Byte,
    Short,
    Int,
    Long,
    Float,
    Double,
}

pub(super) const PRIMS: [(Prim, &str, &str); 8] = [
    (Prim::Boolean, "boolean", "java.lang.Boolean"),
    (Prim::Char, "char", "java.lang.Character"),
    (Prim::Byte, "byte", "java.lang.Byte"),
    (Prim::Short, "short", "java.lang.Short"),
    (Prim::Int, "int", "java.lang.Integer"),
    (Prim::Long, "long", "java.lang.Long"),
    (Prim::Float, "float", "java.lang.Float"),
    (Prim::Double, "double", "java.lang.Double"),
];

impl Prim {
    #[expect(
        clippy::indexing_slicing,
        reason = "the table lists every primitive in declaration order"
    )]
    pub(super) const fn name(self) -> &'static str {
        PRIMS[self as usize].1
    }

    pub(super) const fn ty(self) -> Ty {
        Ty(Ty::BOOLEAN.0 + self as u32)
    }

    pub(super) fn named(name: &str) -> Option<Self> {
        PRIMS
            .iter()
            .find(|(_, own, _)| *own == name)
            .map(|(prim, _, _)| *prim)
    }
}

impl Ty {
    pub(crate) const NULL: Self = Self(0);
    pub(crate) const VOID: Self = Self(1);
    pub(crate) const UNKNOWN: Self = Self(2);
    pub(crate) const ERROR: Self = Self(3);
    pub(crate) const BOOLEAN: Self = Self(4);
    pub(crate) const CHAR: Self = Self(5);
    pub(crate) const BYTE: Self = Self(6);
    pub(crate) const SHORT: Self = Self(7);
    pub(crate) const INT: Self = Self(8);
    pub(crate) const LONG: Self = Self(9);
    pub(crate) const FLOAT: Self = Self(10);
    pub(crate) const DOUBLE: Self = Self(11);
    pub(crate) const OBJECT: Self = Self(12);
    pub(crate) const SERIALIZABLE: Self = Self(13);
    pub(crate) const CLONEABLE: Self = Self(14);
    pub(crate) const BOXED_VOID: Self = Self(15);
    pub(crate) const STRING: Self = Self(24);
    pub(crate) const ANY: Self = Self(25);

    #[must_use]
    pub(crate) const fn is_special(self) -> bool {
        self.0 == Self::UNKNOWN.0 || self.0 == Self::ERROR.0
    }

    #[must_use]
    pub(crate) const fn is_primitive(self) -> bool {
        self.0 >= Self::BOOLEAN.0 && self.0 <= Self::DOUBLE.0
    }

    #[must_use]
    pub(crate) const fn is_numeric(self) -> bool {
        self.0 > Self::BOOLEAN.0 && self.0 <= Self::DOUBLE.0
    }

    #[must_use]
    pub(crate) const fn boxed(self) -> Self {
        if self.is_primitive() {
            Self(self.0 - Self::BOOLEAN.0 + Self::BOXED_VOID.0 + 1)
        } else {
            self
        }
    }

    #[must_use]
    pub(crate) const fn unboxed(self) -> Self {
        if self.0 > Self::BOXED_VOID.0 && self.0 <= Self::BOXED_VOID.0 + 8 {
            Self(self.0 - Self::BOXED_VOID.0 - 1 + Self::BOOLEAN.0)
        } else {
            self
        }
    }
}

impl ClassId {
    pub(crate) const OBJECT: Self = Self(0);
    pub(crate) const STRING: Self = Self(12);
    pub(crate) const LAST_SHARED: Self = Self(11);
}

impl MethodId {
    pub(crate) const UNRESOLVED: Self = Self(0);
    pub(crate) const ARRAY_CLONE: Self = Self(1);
    pub(crate) const ARRAY_NEW: Self = Self(2);
}

impl FieldId {
    pub(crate) const LENGTH: Self = Self(0);
}

const SHARED: [&str; 13] = [
    "java.lang.Object",
    "java.io.Serializable",
    "java.lang.Cloneable",
    "java.lang.Void",
    "java.lang.Boolean",
    "java.lang.Character",
    "java.lang.Byte",
    "java.lang.Short",
    "java.lang.Integer",
    "java.lang.Long",
    "java.lang.Float",
    "java.lang.Double",
    "java.lang.String",
];

pub mod access {
    pub const PUBLIC: u32 = 1;
    pub const PRIVATE: u32 = 2;
    pub const PROTECTED: u32 = 4;
    pub const STATIC: u32 = 8;
    pub const FINAL: u32 = 0x10;
    pub const VARARGS: u32 = 0x80;
    pub const INTERFACE: u32 = 0x200;
    pub const ABSTRACT: u32 = 0x400;
    pub const ANNOTATION: u32 = 0x2000;
    pub const ENUM: u32 = 0x4000;
    pub const VISIBILITY: u32 = PUBLIC | PRIVATE | PROTECTED;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Kind {
    Raw,
    Declared,
    Parameterized,
    Plain,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct ClassTy {
    pub sym: ClassId,
    pub outer: Option<Ty>,
    pub args: Tys,
    pub kind: Kind,
    pub erased: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum Shape {
    Null,
    Void,
    Unknown,
    Error,
    Prim(Prim),
    Class(ClassTy),
    Array(Ty),
    Var(VarId),
    Wild { upper: bool, bound: Ty },
    Inter { primary: Ty, parts: Tys },
    Infer(u32),
}

pub(super) const HAS_VAR: u8 = 1;
pub(super) const HAS_INFER: u8 = 2;
pub(super) const HAS_CAPTURE: u8 = 4;

#[expect(
    clippy::option_option,
    reason = "a missing answer and an answer of nothing differ"
)]
#[derive(Debug, Clone)]
pub(super) struct TypeData {
    pub shape: Shape,
    pub flags: u8,
    pub canon: Option<Ty>,
    pub superclass: Option<Option<Ty>>,
    pub interfaces: Option<Tys>,
    pub subst: Option<Subst>,
    pub supertypes: Option<Tys>,
}

#[expect(
    variant_size_differences,
    reason = "boxing the large variant would cost an allocation on a hot path"
)]
#[derive(Debug, Clone)]
pub(super) enum Origin {
    Source(Id),
    Table(Entry),
    Missing,
    Builder,
    Induced { primary: Ty, interfaces: Tys },
}

#[expect(
    clippy::option_option,
    reason = "a missing answer and an answer of nothing differ"
)]
#[derive(Debug, Clone)]
pub(super) struct ClassSym<'s> {
    pub binary: Rc<str>,
    pub simple: Name<'s>,
    pub package: Rc<str>,
    pub canonical: Option<Rc<str>>,
    pub flags: u32,
    pub origin: Origin,
    pub outer: Option<ClassId>,
    pub vars: Option<Rc<[VarId]>>,
    pub superclass: Option<Option<Ty>>,
    pub interfaces: Option<Tys>,
    pub members: Option<Rc<Members>>,
}

#[derive(Debug, Default, Clone)]
pub(super) struct Members {
    pub fields: Vec<FieldId>,
    pub methods: Vec<MethodId>,
    pub constructors: Vec<MethodId>,
    pub classes: Vec<ClassId>,
    pub components: Vec<FieldId>,
}

#[expect(
    variant_size_differences,
    reason = "boxing the large variant would cost an allocation on a hot path"
)]
#[derive(Debug, Clone, Copy)]
pub(super) enum MethodOrigin {
    Source(Id),
    Table(&'static str),
    DefaultConstructor,
    RecordConstructor(Id),
    Accessor(Id),
    Values,
    ValueOf,
    ArrayClone,
    ArrayNew,
    Unresolved,
}

#[derive(Debug, Clone)]
pub(super) struct MethodSym<'s> {
    pub owner: ClassId,
    pub name: Name<'s>,
    pub flags: u32,
    pub origin: MethodOrigin,
    pub vars: Option<Rc<[VarId]>>,
    pub raw: Option<Rc<RawSig>>,
}

#[derive(Debug, Clone)]
pub(super) struct RawSig {
    pub params: Tys,
    pub ret: Ty,
    pub thrown: Tys,
}

#[expect(
    variant_size_differences,
    reason = "boxing the large variant would cost an allocation on a hot path"
)]
#[derive(Debug, Clone, Copy)]
pub(super) enum FieldOrigin {
    Source(Id),
    Table {
        ty: &'static str,
        value: Option<&'static str>,
    },
    Length,
    Logger,
}

#[derive(Debug, Clone)]
pub(super) struct FieldSym<'s> {
    pub owner: ClassId,
    pub name: Name<'s>,
    pub flags: u32,
    pub origin: FieldOrigin,
    pub ty: Option<Ty>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Owner {
    Class(ClassId),
    Method(MethodId),
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Bound {
    Node(Id),
    Table(&'static str),
    Object,
    Capture { wild: Ty, lower: Ty },
}

#[derive(Debug, Clone)]
pub(super) struct VarSym<'s> {
    pub name: Name<'s>,
    pub owner: Owner,
    pub bound: Bound,
    pub upper: Option<Ty>,
    pub ty: Ty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Param {
    pub var: Ty,
    pub bound: Ty,
}

#[expect(
    clippy::partial_pub_fields,
    reason = "the private fields keep their invariants"
)]
#[derive(Debug, Clone)]
pub struct Sig {
    pub owner: Ty,
    pub sym: MethodId,
    pub(crate) vars: Rc<[Param]>,
    pub params: Tys,
    pub ret: Ty,
    pub thrown: Tys,
    pub adapted: Option<Rc<Self>>,
}

#[derive(Debug)]
pub(super) struct State<'s> {
    pub types: Arena<TypeData>,
    pub shapes: Map<Shape, Ty>,
    pub classes: Arena<ClassSym<'s>>,
    pub methods: Arena<MethodSym<'s>>,
    pub fields: Arena<FieldSym<'s>>,
    pub vars: Arena<VarSym<'s>>,
    pub by_name: Map<Rc<str>, Option<ClassId>>,
    pub missing: Map<Rc<str>, ClassId>,
    pub induced: Map<Ty, ClassId>,
    pub sigs: Map<(Ty, MethodId), Rc<Sig>>,
    pub names: Map<Id, Meaning>,
    pub node_types: Map<Id, Ty>,
    pub var_nodes: Map<Id, VarId>,
    pub field_nodes: Map<Id, FieldId>,
    pub method_nodes: Map<Id, MethodId>,
    pub scope_fields: Map<(ClassId, &'s str), Option<(Ty, FieldId)>>,
    pub scope_types: Map<(ClassId, &'s str), Option<Ty>>,
    pub member_scopes: Map<(ClassId, &'s str), Group<Ty>>,
    pub scope_methods: Map<(ClassId, &'s str), Rc<[Rc<Sig>]>>,
    pub unit_fields: Map<&'s str, Option<(Ty, FieldId)>>,
    pub unit_types: Map<&'s str, Option<Ty>>,
    pub source: Source<'s>,
    pub inference: Inference,
    pub constants: Map<Id, Option<Folded>>,
    pub joined_text: usize,
    pub usages: Map<Id, Rc<[Id]>>,
    pub overridden: Map<Id, Rc<Sig>>,
    pub resolved_classes: HashSet<ClassId>,
    pub unsettled: HashSet<Id>,
    pub here: Id,
    pub is_settled: bool,
    pub no_types: Tys,
    pub unresolved: Rc<Sig>,
}

#[derive(Debug)]
pub(super) struct Engine<'a, 's> {
    pub file: &'a File<'s>,
    pub state: &'a mut State<'s>,
}

impl<'s> Deref for Engine<'_, 's> {
    type Target = State<'s>;

    fn deref(&self) -> &State<'s> {
        self.state
    }
}

impl<'s> DerefMut for Engine<'_, 's> {
    fn deref_mut(&mut self) -> &mut State<'s> {
        self.state
    }
}

pub(super) fn next(len: usize) -> u32 {
    u32::try_from(len).unwrap_or(u32::MAX)
}

impl<'s> State<'s> {
    pub(super) fn new(source: Source<'s>) -> Self {
        let none: Tys = Rc::from([]);
        let unresolved = Rc::new(Sig {
            owner: Ty::UNKNOWN,
            sym: MethodId::UNRESOLVED,
            vars: Rc::from([]),
            params: Rc::clone(&none),
            ret: Ty::UNKNOWN,
            thrown: Rc::clone(&none),
            adapted: None,
        });
        Self {
            types: Arena::default(),
            shapes: Map::default(),
            classes: Arena::default(),
            methods: Arena::default(),
            fields: Arena::default(),
            vars: Arena::default(),
            by_name: Map::default(),
            missing: Map::default(),
            induced: Map::default(),
            sigs: Map::default(),
            names: Map::default(),
            node_types: Map::default(),
            var_nodes: Map::default(),
            field_nodes: Map::default(),
            method_nodes: Map::default(),
            scope_fields: Map::default(),
            scope_types: Map::default(),
            member_scopes: Map::default(),
            scope_methods: Map::default(),
            unit_fields: Map::default(),
            unit_types: Map::default(),
            source,
            inference: Inference::default(),
            constants: Map::default(),
            joined_text: 0,
            usages: Map::default(),
            overridden: Map::default(),
            resolved_classes: HashSet::new(),
            unsettled: HashSet::new(),
            here: Id(0),
            is_settled: false,
            no_types: none,
            unresolved,
        }
    }
}

impl<'s> Engine<'_, 's> {
    pub(super) fn prepare(&mut self) {
        for shape in [Shape::Null, Shape::Void, Shape::Unknown, Shape::Error] {
            _ = self.intern(shape);
        }
        for (prim, _, _) in PRIMS {
            _ = self.intern(Shape::Prim(prim));
        }
        for name in SHARED {
            let entry = table::find(&name.replace('.', "/"));
            let sym = match entry {
                Some(entry) => self.add_table_class(name.into(), entry, None),
                None => self.add_missing(name),
            };
            _ = self.by_name.insert(name.into(), Some(sym));
            let shape = ClassTy {
                sym,
                outer: None,
                args: self.none(),
                kind: Kind::Plain,
                erased: false,
            };
            _ = self.intern(Shape::Class(shape));
        }
        _ = self.intern(Shape::Wild {
            upper: true,
            bound: Ty::OBJECT,
        });
        let special = |name: &'static str, flags, origin| MethodSym {
            owner: ClassId::OBJECT,
            name: name.into(),
            flags,
            origin,
            vars: Some(Rc::from([])),
            raw: None,
        };
        let shared = access::PUBLIC | access::FINAL;
        self.methods = vec![
            special("(*unknown method*)", 1, MethodOrigin::Unresolved),
            special("clone", shared, MethodOrigin::ArrayClone),
            special("<init>", shared, MethodOrigin::ArrayNew),
        ]
        .into();
        self.fields.push(FieldSym {
            owner: ClassId::OBJECT,
            name: "length".into(),
            flags: shared,
            origin: FieldOrigin::Length,
            ty: Some(Ty::INT),
        });
        self.add_source_classes();
    }

    pub(super) fn none(&self) -> Tys {
        Rc::clone(&self.no_types)
    }

    pub(super) fn intern(&mut self, shape: Shape) -> Ty {
        if let Some(ty) = self.shapes.get(&shape) {
            return *ty;
        }
        let flags = match &shape {
            Shape::Class(class) => {
                let of_args = |flags, ty: &Ty| flags | self.flags(*ty);
                let flags = class.args.iter().fold(0, of_args);
                let own = if class.kind == Kind::Declared {
                    HAS_VAR
                } else {
                    0
                };
                flags | own | class.outer.map_or(0, |outer| self.flags(outer))
            }
            Shape::Array(component) => self.flags(*component),
            Shape::Wild { bound, .. } => self.flags(*bound),
            Shape::Inter { primary, parts } => parts
                .iter()
                .fold(self.flags(*primary), |flags, ty| flags | self.flags(*ty)),
            Shape::Var(var) => match self.vars.find(var.at()).map(|var| var.bound) {
                Some(Bound::Capture { .. }) => HAS_VAR | HAS_CAPTURE,
                _ => HAS_VAR,
            },
            Shape::Infer(_) => HAS_INFER,
            _ => 0,
        };
        let ty = Ty(next(self.types.len()));
        self.types.push(TypeData {
            shape: shape.clone(),
            flags,
            canon: None,
            superclass: None,
            interfaces: None,
            subst: None,
            supertypes: None,
        });
        _ = self.shapes.insert(shape, ty);
        ty
    }

    pub(super) fn shape(&self, ty: Ty) -> &Shape {
        &self.types[ty.at()].shape
    }

    pub(super) fn flags(&self, ty: Ty) -> u8 {
        self.types[ty.at()].flags
    }

    pub(super) fn class(&self, class: ClassId) -> &ClassSym<'s> {
        &self.classes[class.at()]
    }

    pub(super) fn method(&self, method: MethodId) -> &MethodSym<'s> {
        &self.methods[method.at()]
    }

    pub(super) fn field(&self, field: FieldId) -> &FieldSym<'s> {
        &self.fields[field.at()]
    }

    pub(super) fn has(&self, class: ClassId, flags: u32) -> bool {
        self.class(class).flags & flags == flags
    }

    pub(super) fn is_unresolved(&self, class: ClassId) -> bool {
        matches!(self.class(class).origin, Origin::Missing)
    }

    pub(super) fn is_interface(&self, class: ClassId) -> bool {
        self.has(class, access::INTERFACE)
    }

    pub(super) fn is_anonymous(&self, class: ClassId) -> bool {
        let class = self.class(class);
        class.simple.is_empty() && class.outer.is_some()
    }

    pub(super) fn add_class(&mut self, class: ClassSym<'s>) -> ClassId {
        let id = ClassId(next(self.classes.len()));
        self.classes.push(class);
        id
    }

    fn add_table_class(
        &mut self,
        binary: Rc<str>,
        entry: Entry,
        outer: Option<ClassId>,
    ) -> ClassId {
        let canonical = if entry.nested.contains('.') {
            let package = entry.package.replace('/', ".");
            Rc::from(format!("{package}.{}", entry.nested))
        } else {
            Rc::clone(&binary)
        };
        self.add_class(ClassSym {
            simple: entry
                .nested
                .rsplit_once('.')
                .map_or(entry.nested, |(_, name)| name)
                .into(),
            package: entry.package.replace('/', ".").into(),
            canonical: Some(canonical),
            binary,
            flags: entry.flags,
            origin: Origin::Table(entry),
            outer,
            vars: None,
            superclass: None,
            interfaces: None,
            members: None,
        })
    }

    fn add_missing(&mut self, name: &str) -> ClassId {
        let (package, simple) = name.rsplit_once('.').unwrap_or((name, name));
        let object = Some(Some(Ty::OBJECT));
        let class = ClassSym {
            binary: name.into(),
            simple: Cow::Owned(simple.to_owned()),
            package: package.into(),
            canonical: Some(name.into()),
            flags: access::PUBLIC,
            origin: Origin::Missing,
            outer: None,
            vars: None,
            superclass: object,
            interfaces: Some(self.none()),
            members: Some(Rc::new(Members::default())),
        };
        self.add_class(class)
    }

    fn written_arity(&mut self, class: ClassId) -> usize {
        let simple = self.class(class).simple.to_string();
        let known = self.source.arities.get(simple.as_str()).cloned();
        let written = known.into_iter().flatten().find(|written| {
            let meaning = self.type_name(written.node, written.count, false);
            matches!(meaning, Meaning::Class { sym, .. } if sym == class)
        });
        written.map_or(0, |written| written.count)
    }

    pub(super) fn missing_class(&mut self, name: &str, arity: usize) -> ClassId {
        let class = if let Some(class) = self.missing.get(name) {
            *class
        } else {
            let class = self.add_missing(name);
            _ = self.missing.insert(name.into(), class);
            class
        };
        if self.class(class).vars.is_none() {
            self.classes[class.at()].vars = Some(Rc::from([]));
            let arity = if arity == 0 {
                self.written_arity(class)
            } else {
                arity
            };
            let vars = (0..arity)
                .map(|index| {
                    let name = Cow::Owned(format!("T{index}"));
                    self.add_var(name, Owner::Class(class), Bound::Object)
                })
                .collect();
            self.classes[class.at()].vars = Some(vars);
        }
        class
    }

    pub(super) fn missing_member(
        &mut self,
        outer: Option<ClassId>,
        name: &str,
        arity: usize,
    ) -> ClassId {
        let owner = outer.map(|outer| {
            let class = self.class(outer);
            class.canonical.clone().unwrap_or_else(|| "null".into())
        });
        let owner = owner.as_deref().unwrap_or("error");
        let name = format!("{owner}.{name}");
        let is_new = !self.missing.contains_key(name.as_str());
        let class = self.missing_class(&name, arity);
        if is_new {
            self.classes[class.at()].outer = outer.filter(|outer| self.is_unresolved(*outer));
        }
        class
    }

    pub(super) fn add_var(&mut self, name: Name<'s>, owner: Owner, bound: Bound) -> VarId {
        let var = VarId(next(self.vars.len()));
        self.vars.push(VarSym {
            name,
            owner,
            bound,
            upper: None,
            ty: Ty::ERROR,
        });
        let ty = self.intern(Shape::Var(var));
        self.vars[var.at()].ty = ty;
        var
    }

    pub(super) fn find_class(&mut self, binary: &str) -> Option<ClassId> {
        if let Some(found) = self.by_name.get(binary) {
            return *found;
        }
        let entry = table::find(&binary.replace('.', "/"));
        let outer = entry.and_then(|entry| {
            let (outer, _) = entry.nested.rsplit_once('.')?;
            let package = entry.package.replace('/', ".");
            self.find_class(&format!("{package}.{}", outer.replace('.', "$")))
        });
        let found = entry.map(|entry| self.add_table_class(binary.into(), entry, outer));
        _ = self.by_name.insert(binary.into(), found);
        found
    }

    pub(super) fn find_canonical(&mut self, name: &str) -> Option<ClassId> {
        if let Some(found) = self.find_class(name) {
            return Some(found);
        }
        let mut dots = name.rmatch_indices('.').map(|(at, _)| at);
        let (outer, rest) = dots.find_map(|at| {
            let (outer, rest) = name.split_at_checked(at)?;
            Some((self.find_class(outer)?, rest.get(1..)?))
        })?;
        rest.split('.')
            .try_fold(outer, |outer, simple| self.declared_class(outer, simple))
    }

    pub(super) fn first_use(&self, outer: ClassId, simple: &str) -> Option<(Rank, usize)> {
        let known = self.class(outer);
        let canonical = known.canonical.as_deref().unwrap_or_default();
        let is_class = known.outer.is_some() || self.source.imports_class(canonical);
        let first = [false, true].map(|is_generic| {
            let key = (known.simple.as_ref(), simple, is_generic);
            let first = self.source.inner.get(&key).copied();
            first.filter(|_| is_class || is_generic)
        });
        first.into_iter().flatten().min()
    }

    pub(super) fn is_frozen(&self, class: ClassId) -> bool {
        let known = self.class(class);
        matches!(known.origin, Origin::Missing)
            && known.outer.is_some_and(|outer| {
                let first = self.first_use(outer, &known.simple);
                first.is_some_and(|(_, count)| count == 0)
            })
    }

    pub(super) fn declared_class(&mut self, outer: ClassId, simple: &str) -> Option<ClassId> {
        match self.class(outer).origin {
            Origin::Table(_) => {
                let name = format!("{}${simple}", self.class(outer).binary);
                self.find_class(&name)
            }
            Origin::Source(_) => {
                let members = self.members(outer);
                members
                    .classes
                    .iter()
                    .find(|class| self.class(**class).simple == simple)
                    .copied()
            }
            Origin::Missing => {
                let first = self.first_use(outer, simple);
                let here = rank(self.file, &self.source, self.here);
                let is_used = first.is_some_and(|(first, _)| first <= here);
                is_used.then(|| self.missing_member(Some(outer), simple, 0))
            }
            _ => None,
        }
    }

    pub(super) fn nest_root(&self, class: ClassId) -> ClassId {
        let mut root = class;
        while let Some(outer) = self.class(root).outer {
            root = outer;
        }
        root
    }

    pub(super) fn class_vars(&mut self, class: ClassId) -> Rc<[VarId]> {
        if let Some(vars) = &self.class(class).vars {
            return Rc::clone(vars);
        }
        let vars = match self.class(class).origin {
            Origin::Table(entry) => {
                self.classes[class.at()].vars = Some(Rc::from([]));
                self.table_vars(entry.header, Owner::Class(class)).0
            }
            _ => Rc::from([]),
        };
        self.classes[class.at()].vars = Some(Rc::clone(&vars));
        vars
    }

    pub(super) fn is_generic(&mut self, class: ClassId) -> bool {
        class > ClassId::LAST_SHARED && !self.class_vars(class).is_empty()
    }

    pub(super) fn declared_superclass(&mut self, class: ClassId) -> Option<Ty> {
        if let Some(superclass) = self.class(class).superclass {
            return superclass;
        }
        self.load_header(class);
        self.class(class).superclass.flatten()
    }

    pub(super) fn declared_interfaces(&mut self, class: ClassId) -> Tys {
        if let Some(interfaces) = &self.class(class).interfaces {
            return Rc::clone(interfaces);
        }
        self.load_header(class);
        let interfaces = self.class(class).interfaces.clone();
        interfaces.unwrap_or_else(|| self.none())
    }

    fn load_header(&mut self, class: ClassId) {
        match self.class(class).origin.clone() {
            Origin::Table(entry) => self.load_table_header(class, entry.header),
            Origin::Source(node) => self.load_source_header(class, node),
            Origin::Induced {
                primary,
                interfaces,
            } => {
                self.classes[class.at()].superclass = Some(Some(primary));
                self.classes[class.at()].interfaces = Some(interfaces);
            }
            Origin::Builder | Origin::Missing => {
                self.classes[class.at()].superclass = Some(Some(Ty::OBJECT));
                self.classes[class.at()].interfaces = Some(self.none());
            }
        }
    }

    pub(super) fn superclass_symbol(&mut self, class: ClassId) -> Option<ClassId> {
        if let Some(superclass) = self.anonymous_superclass(class) {
            return Some(superclass);
        }
        let superclass = self.declared_superclass(class)?;
        self.class_of(superclass)
    }

    pub(super) fn members(&mut self, class: ClassId) -> Rc<Members> {
        if let Some(members) = &self.class(class).members {
            return Rc::clone(members);
        }
        let mut members = Members::default();
        if let Origin::Source(node) = self.class(class).origin {
            members = self.source_members(class, node);
        } else if let Origin::Table(entry) = self.class(class).origin {
            for member in entry.members() {
                match member.kind {
                    b'F' => {
                        let (ty, value) = member
                            .rest
                            .split_once(" =")
                            .map_or((member.rest, None), |(ty, value)| (ty, Some(value)));
                        members.fields.push(FieldId(next(self.fields.len())));
                        self.fields.push(FieldSym {
                            owner: class,
                            name: member.name.into(),
                            flags: member.flags,
                            origin: FieldOrigin::Table { ty, value },
                            ty: None,
                        });
                    }
                    b'M' => {
                        let method = MethodId(next(self.methods.len()));
                        if member.name == "<init>" {
                            members.constructors.push(method);
                        } else {
                            members.methods.push(method);
                        }
                        self.methods.push(MethodSym {
                            owner: class,
                            name: member.name.into(),
                            flags: member.flags,
                            origin: MethodOrigin::Table(member.rest),
                            vars: None,
                            raw: None,
                        });
                    }
                    _ => {}
                }
            }
        }
        let members = Rc::new(members);
        self.classes[class.at()].members = Some(Rc::clone(&members));
        members
    }

    pub(super) fn declared_field(&mut self, class: ClassId, name: &str) -> Option<FieldId> {
        let members = self.members(class);
        let mut fields = members.fields.iter().copied();
        fields.find(|field| self.field(*field).name == name)
    }

    pub(super) fn method_vars(&mut self, method: MethodId) -> Rc<[VarId]> {
        if let Some(vars) = &self.method(method).vars {
            return Rc::clone(vars);
        }
        let vars = match self.method(method).origin {
            MethodOrigin::Table(sig) => self.table_vars(sig, Owner::Method(method)).0,
            _ => Rc::from([]),
        };
        self.methods[method.at()].vars = Some(Rc::clone(&vars));
        vars
    }

    pub(super) fn raw_sig(&mut self, method: MethodId) -> Rc<RawSig> {
        if let Some(raw) = &self.method(method).raw {
            return Rc::clone(raw);
        }
        let owner = self.method(method).owner;
        let mut raw = RawSig {
            params: self.none(),
            ret: Ty::UNKNOWN,
            thrown: self.none(),
        };
        match self.method(method).origin {
            MethodOrigin::Table(sig) => raw = self.table_sig(method, sig),
            MethodOrigin::Source(node) => raw = self.source_sig(method, node),
            MethodOrigin::RecordConstructor(node) => {
                raw.params = self.component_types(node);
                raw.ret = self.declaration(owner);
            }
            MethodOrigin::Accessor(node) => raw.ret = self.variable_type(node),
            MethodOrigin::DefaultConstructor => raw.ret = self.declaration(owner),
            MethodOrigin::Values => {
                let own = self.declaration(owner);
                raw.ret = self.intern(Shape::Array(own));
            }
            MethodOrigin::ValueOf => {
                raw.params = Rc::from([Ty::STRING]);
                raw.ret = self.declaration(owner);
            }
            MethodOrigin::ArrayNew => raw.params = Rc::from([Ty::INT]),
            MethodOrigin::ArrayClone | MethodOrigin::Unresolved => {}
        }
        let raw = Rc::new(raw);
        self.methods[method.at()].raw = Some(Rc::clone(&raw));
        raw
    }

    pub(super) fn arity(&mut self, method: MethodId) -> usize {
        if let MethodOrigin::Source(node) = self.method(method).origin {
            return self.source_params(node).len();
        }
        self.raw_sig(method).params.len()
    }

    pub(super) fn field_type(&mut self, field: FieldId) -> Ty {
        if let Some(ty) = self.field(field).ty {
            return ty;
        }
        let owner = self.field(field).owner;
        let ty = match self.field(field).origin {
            FieldOrigin::Source(node) => return self.variable_type(node),
            FieldOrigin::Table { ty, .. } => self.table_type(ty, Owner::Class(owner)),
            FieldOrigin::Length => Ty::INT,
            FieldOrigin::Logger => {
                let logger = self.find_canonical("org.slf4j.Logger");
                logger.map_or(Ty::UNKNOWN, |logger| self.declaration(logger))
            }
        };
        self.fields[field.at()].ty = Some(ty);
        ty
    }

    pub(super) fn var_of(&self, ty: Ty) -> Option<VarId> {
        match self.shape(ty) {
            Shape::Var(var) => Some(*var),
            _ => None,
        }
    }

    pub(super) fn upper_bound(&mut self, var: VarId) -> Ty {
        let sym = &self.vars[var.at()];
        if let Some(upper) = sym.upper {
            return upper;
        }
        let (bound, owner) = (sym.bound, sym.owner);
        self.vars[var.at()].upper = Some(Ty::OBJECT);
        let upper = match bound {
            Bound::Node(node) => self.type_of_node(node),
            Bound::Table(sig) => self.table_bound(sig, owner),
            Bound::Object | Bound::Capture { .. } => Ty::OBJECT,
        };
        self.vars[var.at()].upper = Some(upper);
        upper
    }

    pub(super) fn lower_bound(&self, var: VarId) -> Ty {
        match self.vars[var.at()].bound {
            Bound::Capture { lower, .. } => lower,
            _ => Ty::NULL,
        }
    }

    pub(super) fn captured(&self, ty: Ty) -> Option<(VarId, Ty)> {
        let var = self.var_of(ty)?;
        match self.vars[var.at()].bound {
            Bound::Capture { wild, .. } => Some((var, wild)),
            _ => None,
        }
    }
}

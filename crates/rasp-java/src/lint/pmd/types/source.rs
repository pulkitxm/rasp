use crate::arena::Arena;
use std::cmp::Reverse;

use super::model::{Map, access};
use super::role::{Role, role_of};
use crate::ast::{BinaryOp, Class, ClassKind, Data, Flags, Id, LiteralKind, UnaryOp, Variable};
use crate::lint::File;

pub(super) const NONE: u32 = u32::MAX;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FrameKind {
    Unit,
    Header,
    Itself,
    Body,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Frame {
    pub kind: FrameKind,
    pub class: u32,
    pub parent: u32,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Span {
    pub from: u32,
    pub to: u32,
    pub node: Id,
    pub frame: u32,
    pub outer: u32,
}

#[derive(Debug)]
pub(super) struct Declared {
    pub node: Id,
    pub outer: Option<u32>,
    pub binary: String,
    pub canonical: Option<String>,
    pub flags: u32,
}

type Names<'s> = Map<&'s str, Vec<Span>>;

#[derive(Debug)]
pub(super) struct Import {
    pub name: String,
    pub is_static: bool,
    pub on_demand: bool,
}

const MOST_SPELLINGS: usize = 32;

#[expect(
    clippy::partial_pub_fields,
    reason = "the private fields keep their invariants"
)]
#[derive(Debug, Clone, Copy)]
pub(super) struct Arity<'s> {
    outer: &'s str,
    pub node: Id,
    pub count: usize,
}

#[expect(
    clippy::partial_pub_fields,
    reason = "the private fields keep their invariants"
)]
#[derive(Debug, Default)]
pub(super) struct Source<'s> {
    pub package: String,
    pub imports: Vec<Import>,
    pub position: Arena<u32>,
    pub last: Arena<u32>,
    pub frame: Arena<u32>,
    pub role: Arena<Role>,
    boundary: Arena<u32>,
    names: Arena<bool>,
    pub frames: Vec<Frame>,
    pub classes: Arena<Declared>,
    pub class_index: Map<Id, u32>,
    pub variables: Names<'s>,
    pub types: Names<'s>,
    pub arities: Map<&'s str, Vec<Arity<'s>>>,
    pub inner: Map<(&'s str, &'s str, bool), (Rank, usize)>,
}

#[derive(Debug, Default, Clone)]
struct Bindings {
    yes: Vec<Id>,
    no: Vec<Id>,
}

struct Collector<'a, 's> {
    file: &'a File<'s>,
    source: Source<'s>,
    bindings: Map<Id, Bindings>,
    anonymous: Map<u32, u32>,
    local: Map<(u32, &'s str), u32>,
    here: u32,
}

pub(super) fn collect<'s>(file: &File<'s>) -> Source<'s> {
    let count = file.ast.len();
    let source = Source {
        position: vec![0; count].into(),
        last: vec![0; count].into(),
        frame: vec![NONE; count].into(),
        role: vec![Role::Other; count].into(),
        boundary: vec![NONE; count].into(),
        names: vec![false; count].into(),
        frames: vec![Frame {
            kind: FrameKind::Unit,
            class: NONE,
            parent: NONE,
        }],
        ..Source::default()
    };
    let mut collector = Collector {
        file,
        source,
        bindings: Map::default(),
        anonymous: Map::default(),
        local: Map::default(),
        here: 0,
    };
    collector.run();
    let mut source = collector.source;
    let names = source.variables.values_mut();
    names
        .chain(source.types.values_mut())
        .for_each(|spans| nest(spans));
    source
}

fn nest(spans: &mut [Span]) {
    spans.sort_by_key(|span| (span.from, Reverse(span.to)));
    let mut open: Vec<(u32, u32)> = Vec::new();
    for (at, span) in spans.iter_mut().enumerate() {
        while open.last().is_some_and(|&(_, to)| to <= span.from) {
            _ = open.pop();
        }
        span.outer = open.last().map_or(NONE, |&(outer, _)| outer);
        open.push((u32::try_from(at).unwrap_or(NONE), span.to));
    }
}

pub(super) type Rank = (u32, u32);

pub(super) fn rank(file: &File<'_>, source: &Source<'_>, node: Id) -> Rank {
    let mut round = 0;
    let mut at = source.position(node);
    let mut child = node;
    let mut is_header = matches!(file.data(node), Data::MemberSelect { .. });
    let mut is_member = false;
    for above in file.ancestors(node) {
        match file.data(above) {
            Data::Class(class) => {
                if is_header && !class.members.contains(&child) && class.modifiers != child {
                    let outer = source.enclosing(file, above);
                    at = outer.map_or(0, |outer| source.position(outer));
                } else if is_member {
                    at = source.position(above);
                }
                is_header = false;
                is_member = false;
            }
            Data::NewClass { body, .. } if *body == Some(child) => {
                let owner = file
                    .parent(above)
                    .and_then(|owner| variable_node(file, owner));
                round += u32::from(!owner.is_some_and(|owner| owner.enum_constant));
            }
            Data::Variable(variable) => {
                is_member = is_header && variable.ty == Some(child);
                let parent = file.parent(above).map(|parent| file.data(parent));
                if is_member && matches!(parent, Some(Data::Block { .. } | Data::Case { .. })) {
                    at = source.last(above);
                }
                is_header = false;
            }
            Data::MemberSelect { .. }
            | Data::ParameterizedType { .. }
            | Data::ArrayType { .. }
            | Data::AnnotatedType { .. }
            | Data::Wildcard { .. }
            | Data::TypeParameter { .. } => {}
            _ => {
                is_header = false;
                is_member = false;
            }
        }
        child = above;
    }
    (round, at)
}

impl<'s> Source<'s> {
    pub(super) fn boundary(&self, node: Id) -> Option<Id> {
        let found = self.boundary.find(node.0 as usize).copied();
        found.filter(|id| *id != NONE).map(Id)
    }

    pub(super) fn enclosing(&self, file: &File<'_>, node: Id) -> Option<Id> {
        let mut found = self.boundary(node)?;
        while !matches!(file.data(found), Data::Class(_)) {
            found = self.boundary(found)?;
        }
        Some(found)
    }

    pub(super) fn imports_class(&self, name: &str) -> bool {
        self.imports
            .iter()
            .any(|import| !import.is_static && !import.on_demand && import.name == name)
    }

    pub(super) fn is_name(&self, node: Id) -> bool {
        self.names.find(node.0 as usize).copied().unwrap_or(false)
    }

    pub(super) fn position(&self, node: Id) -> u32 {
        self.position[node.0 as usize]
    }

    pub(super) fn last(&self, node: Id) -> u32 {
        self.last[node.0 as usize]
    }

    pub(super) fn frame_of(&self, node: Id) -> u32 {
        self.frame[node.0 as usize]
    }

    pub(super) fn role_of(&self, node: Id) -> Role {
        self.role[node.0 as usize]
    }

    pub(super) fn is_expression(&self, node: Id) -> bool {
        self.role_of(node) == Role::Expression
    }

    pub(super) fn covering(names: &Names<'s>, name: &str, position: u32) -> Option<Span> {
        let spans = names.get(name)?;
        let next = spans.partition_point(|span| span.from <= position);
        let mut span = spans.get(next.checked_sub(1)?)?;
        while span.to <= position {
            span = spans.get(span.outer as usize)?;
        }
        Some(*span)
    }

    pub(super) fn body_class(&self, frame: u32) -> Option<u32> {
        let mut frame = self.frames.get(frame as usize)?;
        while frame.kind != FrameKind::Body {
            frame = self.frames.get(frame.parent as usize)?;
        }
        Some(frame.class)
    }

    pub(super) fn class_of(&self, node: Id) -> Option<u32> {
        self.class_index.get(&node).copied()
    }
}

fn simple_name<'s>(file: &File<'s>, name: Id) -> &'s str {
    match file.data(name) {
        Data::MemberSelect { name, .. } | Data::Identifier { name } => name,
        Data::AnnotatedType { ty, .. } | Data::ParameterizedType { ty, .. } => {
            simple_name(file, *ty)
        }
        _ => "",
    }
}

pub fn dotted(file: &File<'_>, name: Id) -> String {
    let mut parts = Vec::new();
    let mut current = Some(name);
    while let Some(id) = current {
        current = match file.data(id) {
            Data::MemberSelect { expr, name } => {
                parts.push(*name);
                Some(*expr)
            }
            Data::Identifier { name } => {
                parts.push(name);
                None
            }
            Data::AnnotatedType { ty, .. } | Data::ParameterizedType { ty, .. } => Some(*ty),
            _ => None,
        };
    }
    parts.reverse();
    parts.join(".")
}

pub(super) fn has_more_names(file: &File<'_>, name: Id, count: usize) -> bool {
    let mut current = name;
    for _ in 0..count {
        current = match file.data(current) {
            Data::MemberSelect { expr, .. } => *expr,
            Data::AnnotatedType { ty, .. } | Data::ParameterizedType { ty, .. } => *ty,
            _ => return false,
        };
    }
    true
}

fn import(file: &File<'_>, node: Id) -> Option<Import> {
    let Data::Import {
        is_static,
        is_module: false,
        name,
    } = file.data(node)
    else {
        return None;
    };
    let mut name = dotted(file, *name);
    let on_demand = name.ends_with(".*");
    if on_demand {
        name.truncate(name.len() - 2);
    }
    Some(Import {
        name,
        is_static: *is_static,
        on_demand,
    })
}

pub(super) fn class_node<'a, 's>(file: &'a File<'s>, node: Id) -> Option<&'a Class<'s>> {
    match file.data(node) {
        Data::Class(class) => Some(class),
        _ => None,
    }
}

pub(super) fn variable_node<'a, 's>(file: &'a File<'s>, node: Id) -> Option<&'a Variable<'s>> {
    match file.data(node) {
        Data::Variable(variable) => Some(variable),
        _ => None,
    }
}

pub(super) fn flags_of(file: &File<'_>, modifiers: Id) -> Flags {
    match file.data(modifiers) {
        Data::Modifiers { flags, .. } => *flags,
        _ => Flags::default(),
    }
}

pub(super) const fn reflect(flags: Flags) -> u32 {
    const PAIRS: [(Flags, u32); 11] = [
        (Flags::PUBLIC, access::PUBLIC),
        (Flags::PRIVATE, access::PRIVATE),
        (Flags::PROTECTED, access::PROTECTED),
        (Flags::STATIC, access::STATIC),
        (Flags::FINAL, access::FINAL),
        (Flags::ABSTRACT, access::ABSTRACT),
        (Flags::SYNCHRONIZED, 0x20),
        (Flags::VOLATILE, 0x40),
        (Flags::TRANSIENT, 0x80),
        (Flags::NATIVE, 0x100),
        (Flags::STRICTFP, 0x800),
    ];
    let mut found = 0;
    let mut pairs: &[_] = &PAIRS;
    while let [(flag, bits), rest @ ..] = pairs {
        if flags.contains(*flag) {
            found |= *bits;
        }
        pairs = rest;
    }
    found
}

pub(super) const fn is_interface(kind: ClassKind) -> bool {
    matches!(kind, ClassKind::Interface | ClassKind::Annotation)
}

fn has_constant_body(file: &File<'_>, member: Id) -> bool {
    let init = variable_node(file, member)
        .filter(|variable| variable.enum_constant)
        .and_then(|variable| variable.init);
    init.is_some_and(|init| matches!(file.data(init), Data::NewClass { body: Some(_), .. }))
}

pub(super) fn is_anonymous(file: &File<'_>, class: Id) -> bool {
    let parent = file.parent(class);
    parent.is_some_and(|parent| matches!(file.data(parent), Data::NewClass { .. }))
}

pub(super) fn is_local(file: &File<'_>, class: Id) -> bool {
    file.parent(class).is_some_and(|parent| {
        !matches!(
            file.data(parent),
            Data::Class(_) | Data::CompilationUnit { .. } | Data::NewClass { .. }
        )
    })
}

fn is_in_static_member(file: &File<'_>, class: Id) -> bool {
    let mut below = class;
    for id in file.ancestors(class) {
        match file.data(id) {
            Data::Method(method) => {
                return flags_of(file, method.modifiers).contains(Flags::STATIC);
            }
            Data::Class(owner) => {
                return match file.data(below) {
                    Data::Variable(variable) => {
                        variable.enum_constant
                            || is_interface(owner.kind)
                            || flags_of(file, variable.modifiers).contains(Flags::STATIC)
                    }
                    Data::Block { is_static, .. } => *is_static,
                    _ => false,
                };
            }
            _ => below = id,
        }
    }
    false
}

fn class_flags(file: &File<'_>, source: &Source<'_>, node: Id, class: &Class<'_>) -> u32 {
    let mut flags = reflect(flags_of(file, class.modifiers));
    if is_anonymous(file, node) {
        if is_in_static_member(file, node) {
            flags |= access::STATIC;
        }
        return flags;
    }
    let owner = source
        .enclosing(file, node)
        .and_then(|owner| class_node(file, owner));
    if owner.is_some_and(|owner| is_interface(owner.kind)) {
        flags |= access::PUBLIC | access::STATIC;
    }
    let is_top = file
        .parent(node)
        .is_some_and(|parent| matches!(file.data(parent), Data::CompilationUnit { .. }));
    if is_interface(class.kind) {
        flags |= access::ABSTRACT | access::INTERFACE;
        if class.kind == ClassKind::Annotation {
            flags |= access::ANNOTATION;
        }
    }
    let is_record = class.kind == ClassKind::Record;
    let is_enum = class.kind == ClassKind::Enum;
    if !is_top && (is_interface(class.kind) || is_record || is_enum) {
        flags |= access::STATIC;
    }
    let extended = class
        .members
        .iter()
        .any(|member| has_constant_body(file, *member));
    if is_record || is_enum && !extended {
        flags |= access::FINAL;
    }
    if is_enum {
        flags |= access::ENUM;
    }
    flags
}

pub(super) fn field_flags(file: &File<'_>, node: Id, variable: &Variable<'_>) -> u32 {
    let flags = reflect(flags_of(file, variable.modifiers));
    let constant = access::PUBLIC | access::STATIC | access::FINAL;
    let owner = file.parent(node).and_then(|owner| class_node(file, owner));
    match owner {
        _ if variable.enum_constant => flags | constant,
        Some(owner) if owner.record_components.contains(&node) => {
            flags | access::PRIVATE | access::FINAL
        }
        Some(owner) if is_interface(owner.kind) => flags | constant,
        _ => flags,
    }
}

impl<'s> Collector<'_, 's> {
    fn run(&mut self) {
        let file = self.file;
        let order: Vec<Id> = file.nodes().map(|(id, _)| id).collect();
        for (at, node) in order.iter().enumerate() {
            self.source.position[node.0 as usize] = u32::try_from(at).unwrap_or(NONE);
        }
        for (at, node) in order.iter().enumerate().rev() {
            let own = u32::try_from(at + 1).unwrap_or(NONE);
            let last = self.source.last(*node).max(own);
            self.source.last[node.0 as usize] = last;
            if let Some(parent) = file.parent(*node) {
                let above = &mut self.source.last[parent.0 as usize];
                *above = last.max(*above);
            }
            self.source.names[node.0 as usize] = match file.data(*node) {
                Data::Identifier { name } => !matches!(*name, "this" | "super"),
                Data::MemberSelect { expr, name } => {
                    !matches!(*name, "class" | "this" | "super") && self.source.is_name(*expr)
                }
                _ => false,
            };
            self.bind(*node);
        }
        self.source.frame[file.root.0 as usize] = 0;
        for node in order {
            if self.source.frame_of(node) == NONE {
                let above = file.parent(node).map_or(0, |id| self.source.frame_of(id));
                self.source.frame[node.0 as usize] = above;
            }
            if let Some(parent) = file.parent(node) {
                let is_boundary = matches!(file.data(parent), Data::Class(_) | Data::Lambda { .. });
                self.source.boundary[node.0 as usize] = if is_boundary {
                    parent.0
                } else {
                    self.source.boundary[parent.0 as usize]
                };
            }
            self.source.role[node.0 as usize] = role_of(file, &self.source, node);
            self.here = self.source.frame_of(node);
            self.visit(node);
        }
    }

    fn bind(&mut self, node: Id) {
        let mut bound = Bindings::default();
        match self.file.data(node) {
            Data::InstanceOf { target, .. } => self.pattern(*target, &mut bound.yes),
            Data::Parenthesized { expr } => {
                bound = self.bindings.get(expr).cloned().unwrap_or_default();
            }
            Data::Unary {
                op: UnaryOp::Not,
                expr,
            } => {
                if let Some(inner) = self.bindings.get(expr) {
                    bound.yes.clone_from(&inner.no);
                    bound.no.clone_from(&inner.yes);
                }
            }
            Data::Binary {
                op: BinaryOp::And,
                left,
                right,
            } => {
                for inner in [left, right] {
                    let inner = self.bindings.get(inner);
                    bound.yes.extend(inner.iter().flat_map(|inner| &inner.yes));
                }
            }
            Data::Binary {
                op: BinaryOp::Or,
                left,
                right,
            } => {
                for inner in [left, right] {
                    let inner = self.bindings.get(inner);
                    bound.no.extend(inner.iter().flat_map(|inner| &inner.no));
                }
            }
            _ => return,
        }
        if !bound.yes.is_empty() || !bound.no.is_empty() {
            drop(self.bindings.insert(node, bound));
        }
    }

    fn pattern(&self, pattern: Id, found: &mut Vec<Id>) {
        match self.file.data(pattern) {
            Data::BindingPattern { variable } => found.push(*variable),
            Data::DeconstructionPattern { patterns, .. } => {
                for pattern in patterns {
                    self.pattern(*pattern, found);
                }
            }
            _ => {}
        }
    }

    fn when(&self, condition: Id, value: bool) -> Vec<Id> {
        self.bindings.get(&condition).map_or_else(Vec::new, |b| {
            if value { b.yes.clone() } else { b.no.clone() }
        })
    }

    fn declare(&mut self, variables: &[Id], from: u32, to: u32) {
        for node in variables {
            let Some(variable) = variable_node(self.file, *node) else {
                continue;
            };
            if variable.name != "_" && from < to {
                let frame = self.here;
                let spans = self.source.variables.entry(variable.name).or_default();
                spans.push(Span {
                    from,
                    to,
                    node: *node,
                    frame,
                    outer: NONE,
                });
            }
        }
    }

    fn declare_types(&mut self, nodes: &[Id], from: u32, to: u32) {
        for node in nodes {
            let name = match self.file.data(*node) {
                Data::Class(class) => class.name,
                Data::TypeParameter { name, .. } => name,
                _ => continue,
            };
            let frame = self.here;
            self.source.types.entry(name).or_default().push(Span {
                from,
                to,
                node: *node,
                frame,
                outer: NONE,
            });
        }
    }

    fn within(&mut self, variables: &[Id], node: Id) {
        self.declare(
            variables,
            self.source.position(node),
            self.source.last(node),
        );
    }

    fn local(&mut self, variable: Id, to: u32) {
        let init = variable_node(self.file, variable).and_then(|variable| variable.init);
        let from = match init {
            Some(init) => self.source.position(init),
            None => self.source.last(variable),
        };
        self.declare(&[variable], from, to);
    }

    fn set_frame(&mut self, nodes: &[Id], frame: u32) {
        for node in nodes {
            self.source.frame[node.0 as usize] = frame;
        }
    }

    fn add_frame(&mut self, kind: FrameKind, class: u32, parent: u32) -> u32 {
        let id = u32::try_from(self.source.frames.len()).unwrap_or(NONE);
        self.source.frames.push(Frame {
            kind,
            class,
            parent,
        });
        id
    }

    fn visit(&mut self, node: Id) {
        let file = self.file;
        match file.data(node) {
            Data::CompilationUnit {
                package, imports, ..
            } => {
                if let Some(Data::Package { name, .. }) = package.map(|id| file.data(id)) {
                    self.source.package = dotted(file, *name);
                }
                self.source.imports = imports.iter().filter_map(|id| import(file, *id)).collect();
            }
            Data::Class(class) => self.class(node, class),
            Data::Method(method) => {
                let from = self.source.last(method.modifiers);
                let to = self.source.last(node);
                self.declare_types(&method.type_params, from, to);
                self.declare(&method.params, from, to);
                let owner = file.parent(node).and_then(|owner| class_node(file, owner));
                if let Some(owner) = owner.filter(|_| method.compact) {
                    self.declare(&owner.record_components, from, to);
                }
            }
            Data::Lambda { params, .. } => self.within(params, node),
            Data::Catch { param, .. } => self.within(&[*param], node),
            Data::Block { statements, .. } => {
                let end = self.source.last(node);
                self.statements(statements, end);
            }
            Data::Binary {
                op: op @ (BinaryOp::And | BinaryOp::Or),
                left,
                right,
            } => {
                let bound = self.when(*left, *op == BinaryOp::And);
                self.within(&bound, *right);
            }
            Data::Conditional {
                condition,
                then,
                otherwise,
            } => self.branches(*condition, *then, Some(*otherwise)),
            Data::Switch { cases, .. } | Data::SwitchExpression { cases, .. } => {
                self.cases(node, cases);
            }
            Data::Try {
                resources, block, ..
            } => {
                let end = self.source.last(*block);
                self.statements(resources, end);
            }
            Data::ParameterizedType { ty, args } if !args.is_empty() => {
                let (outer, name) = match file.data(*ty) {
                    Data::MemberSelect { expr, name } => (simple_name(file, *expr), *name),
                    Data::Identifier { name } => ("", *name),
                    _ => return,
                };
                let known = self.source.arities.entry(name).or_default();
                if known.len() < MOST_SPELLINGS && known.iter().all(|used| used.outer != outer) {
                    known.push(Arity {
                        outer,
                        node: *ty,
                        count: args.len(),
                    });
                }
            }
            Data::MemberSelect { expr, name } if self.source.role_of(node) == Role::Type => {
                let outer = simple_name(file, *expr);
                if !outer.is_empty() {
                    let is_generic = matches!(file.data(*expr), Data::ParameterizedType { .. });
                    let rank = rank(file, &self.source, node);
                    let key = (outer, *name, is_generic);
                    let count = match file.parent(node).map(|parent| file.data(parent)) {
                        Some(Data::ParameterizedType { args, .. }) => args.len(),
                        _ => 0,
                    };
                    let first = self.source.inner.entry(key).or_insert((rank, count));
                    if rank < first.0 {
                        *first = (rank, count);
                    }
                }
            }
            _ => self.visit_statement(node),
        }
    }

    fn visit_statement(&mut self, node: Id) {
        let parent = self.file.parent(node);
        if parent.is_some_and(|id| matches!(self.file.data(id), Data::DoWhile { .. })) {
            return;
        }
        match self.file.data(node) {
            Data::If {
                condition,
                then,
                otherwise,
            } => self.branches(*condition, *then, *otherwise),
            Data::While { condition, body } => self.branches(*condition, *body, None),
            Data::For {
                init, condition, ..
            } => {
                let end = self.source.last(node);
                for variable in init {
                    self.local(*variable, end);
                }
                if let Some(condition) = condition {
                    let bound = self.when(*condition, true);
                    self.declare(&bound, self.source.last(*condition), end);
                }
            }
            Data::ForEach { variable, body, .. } => self.within(&[*variable], *body),
            _ => {}
        }
    }

    fn branches(&mut self, condition: Id, then: Id, otherwise: Option<Id>) {
        let bound = self.when(condition, true);
        self.within(&bound, then);
        if let Some(otherwise) = otherwise {
            let bound = self.when(condition, false);
            self.within(&bound, otherwise);
        }
    }

    fn class(&mut self, node: Id, class: &Class<'s>) {
        let file = self.file;
        let index = u32::try_from(self.source.classes.len()).unwrap_or(NONE);
        let above = self.source.frame_of(node);
        let itself = self.add_frame(FrameKind::Itself, index, above);
        let header = self.add_frame(FrameKind::Header, index, above);
        let body = self.add_frame(FrameKind::Body, index, above);
        let is_generic_record = class.kind == ClassKind::Record && !class.type_params.is_empty();
        self.set_frame(
            &class.type_params,
            if is_generic_record { itself } else { header },
        );
        self.set_frame(class.extends.as_slice(), header);
        self.set_frame(&class.implements, header);
        self.set_frame(&class.permits, header);
        let components = if is_generic_record { header } else { body };
        self.set_frame(&class.record_components, components);
        self.set_frame(&class.members, body);

        let outer = self
            .source
            .enclosing(file, node)
            .and_then(|outer| self.source.class_of(outer));
        let anonymous = is_anonymous(file, node);
        let local = is_local(file, node);
        let simple = if anonymous {
            let count = self.anonymous.entry(outer.unwrap_or(NONE)).or_default();
            *count += 1;
            count.to_string()
        } else if local {
            let key = (outer.unwrap_or(NONE), class.name);
            let count = self.local.entry(key).or_default();
            *count += 1;
            format!("{count}{}", class.name)
        } else if class.kind == ClassKind::Implicit {
            String::new()
        } else {
            class.name.to_owned()
        };
        let owner = outer.and_then(|outer| self.source.classes.find(outer as usize));
        let binary = match owner {
            Some(owner) => format!("{}${simple}", owner.binary),
            None if self.source.package.is_empty() => simple,
            None => format!("{}.{simple}", self.source.package),
        };
        let canonical = if anonymous || local || class.kind == ClassKind::Implicit {
            None
        } else {
            owner.map_or_else(
                || Some(binary.clone()),
                |owner| {
                    owner
                        .canonical
                        .as_ref()
                        .map(|owner| format!("{owner}.{}", class.name))
                },
            )
        };
        self.source.classes.push(Declared {
            node,
            outer,
            binary,
            canonical,
            flags: class_flags(file, &self.source, node, class),
        });
        _ = self.source.class_index.insert(node, index);
    }

    fn cases(&mut self, switch: Id, cases: &[Id]) {
        let end = self.source.last(switch);
        for case in cases {
            let Data::Case {
                labels,
                guard,
                rule,
                statements,
                ..
            } = self.file.data(*case)
            else {
                continue;
            };
            let mut bound = Vec::new();
            for label in labels {
                if let Data::PatternCaseLabel { pattern } = self.file.data(*label) {
                    self.pattern(*pattern, &mut bound);
                }
            }
            let to = if *rule { self.source.last(*case) } else { end };
            if let Some(last) = labels.last() {
                self.declare(&bound, self.source.last(*last), to);
            }
            if let Some(guard) = guard {
                let bound = self.when(*guard, true);
                self.declare(&bound, self.source.last(*guard), to);
            }
            self.statements(statements, end);
        }
    }

    fn statements(&mut self, statements: &[Id], end: u32) {
        for statement in statements {
            match self.file.data(*statement) {
                Data::Variable(_) => self.local(*statement, end),
                Data::Class(_) => {
                    let from = self.source.position(*statement);
                    self.declare_types(&[*statement], from, end);
                }
                _ => {
                    let bound = self.introduced(*statement);
                    self.declare(&bound, self.source.last(*statement), end);
                }
            }
        }
    }

    fn introduced(&self, statement: Id) -> Vec<Id> {
        let mut statement = statement;
        while let Data::Labeled { body, .. } = self.file.data(statement) {
            statement = *body;
        }
        match self.file.data(statement) {
            Data::If {
                condition,
                then,
                otherwise,
            } if self.bindings.contains_key(condition) => {
                let then = completes(self.file, *then);
                let otherwise = otherwise.is_none_or(|otherwise| completes(self.file, otherwise));
                if then == otherwise {
                    Vec::new()
                } else {
                    self.when(*condition, then)
                }
            }
            Data::While { condition, body }
            | Data::For {
                condition: Some(condition),
                body,
                ..
            } => {
                let bound = self.when(*condition, false);
                if bound.is_empty() || self.breaks_out(statement, *body) {
                    Vec::new()
                } else {
                    bound
                }
            }
            _ => Vec::new(),
        }
    }

    fn breaks_out(&self, statement: Id, body: Id) -> bool {
        let mut found = false;
        let outside = self.source.position(statement);
        self.file.ast.walk(body, &mut |id, _| {
            if let Data::Break { label } = self.file.data(id) {
                let target = jump_target(self.file, id, *label, false);
                found |= target.is_some_and(|target| self.source.position(target) <= outside);
            }
            !matches!(self.file.data(id), Data::Class(_) | Data::Lambda { .. })
        });
        found
    }
}

pub(super) fn jump_target(
    file: &File<'_>,
    node: Id,
    label: Option<&str>,
    only_loops: bool,
) -> Option<Id> {
    file.ancestors(node)
        .take_while(|id| !matches!(file.data(*id), Data::Class(_) | Data::Lambda { .. }))
        .find(|id| match (file.data(*id), label) {
            (Data::Labeled { label: own, .. }, Some(label)) => *own == label,
            (
                Data::While { .. } | Data::DoWhile { .. } | Data::For { .. } | Data::ForEach { .. },
                None,
            ) => true,
            (Data::Switch { .. }, None) => !only_loops,
            _ => false,
        })
}

pub(super) fn is_true(file: &File<'_>, expr: Id) -> bool {
    let mut expr = expr;
    while let Data::Parenthesized { expr: inner } = file.data(expr) {
        expr = *inner;
    }
    let node = &file.ast[expr];
    matches!(
        node.data,
        Data::Literal {
            kind: LiteralKind::Boolean
        }
    ) && file.text(node.start, node.end) == "true"
}

pub(super) fn completes(file: &File<'_>, statement: Id) -> bool {
    let mut flow = Flow {
        file,
        breaks: Vec::new(),
        continues: Vec::new(),
        ignored: 0,
    };
    flow.completes(statement)
}

struct Flow<'a, 's> {
    file: &'a File<'s>,
    breaks: Vec<Id>,
    continues: Vec<Id>,
    ignored: u32,
}

impl Flow<'_, '_> {
    fn all(&mut self, statements: &[Id]) -> bool {
        statements
            .iter()
            .all(|statement| self.completes(*statement))
    }

    #[expect(
        clippy::match_same_arms,
        reason = "arms are listed by meaning and keep their order"
    )]
    fn completes(&mut self, node: Id) -> bool {
        match self.file.data(node) {
            Data::Block { statements, .. } => self.all(statements),
            Data::Throw { .. } | Data::Return { .. } => false,
            Data::Break { label } => {
                let target = jump_target(self.file, node, *label, false);
                self.breaks.extend(target.filter(|_| self.ignored == 0));
                false
            }
            Data::Yield { .. } => false,
            Data::Continue { label } => {
                let mut target = jump_target(self.file, node, *label, true);
                while let Some(id) = target
                    && let Data::Labeled { body, .. } = self.file.data(id)
                {
                    target = Some(*body);
                }
                self.continues.extend(target.filter(|_| self.ignored == 0));
                false
            }
            Data::If {
                then, otherwise, ..
            } => {
                let then = self.completes(*then);
                otherwise.is_none_or(|otherwise| self.completes(otherwise)) || then
            }
            Data::Synchronized { block, .. } => self.completes(*block),
            Data::Labeled { body, .. } => self.completes(*body) || self.breaks.contains(&node),
            Data::ForEach { body, .. } => {
                _ = self.completes(*body);
                true
            }
            Data::DoWhile { body, condition } => {
                let normal = self.completes(*body) || self.continues.contains(&node);
                !is_true(self.file, *condition) && normal || self.breaks.contains(&node)
            }
            Data::While { condition, body } => {
                _ = self.completes(*body);
                !is_true(self.file, *condition) || self.breaks.contains(&node)
            }
            Data::For {
                condition, body, ..
            } => {
                _ = self.completes(*body);
                condition.is_some_and(|condition| !is_true(self.file, condition))
                    || self.breaks.contains(&node)
            }
            Data::Switch { cases, .. } => self.switch(node, cases),
            Data::Try {
                block,
                catches,
                finally,
                ..
            } => {
                let last = finally.is_none_or(|finally| self.completes(finally));
                self.ignored += u32::from(!last);
                let mut normal = self.completes(*block);
                for catch in catches {
                    if let Data::Catch { block, .. } = self.file.data(*catch) {
                        normal |= self.completes(*block);
                    }
                }
                self.ignored -= u32::from(!last);
                last && normal
            }
            _ => true,
        }
    }

    fn switch(&mut self, node: Id, cases: &[Id]) -> bool {
        let file = self.file;
        let is_total = |label: &Id| match file.data(*label) {
            Data::DefaultCaseLabel | Data::PatternCaseLabel { .. } => true,
            Data::ConstantCaseLabel { expr } => {
                is_true(file, *expr)
                    || matches!(
                        file.data(*expr),
                        Data::Literal {
                            kind: LiteralKind::Null
                        }
                    )
            }
            _ => false,
        };
        let exhaustive = cases.iter().any(
            |case| matches!(file.data(*case), Data::Case { labels, .. } if labels.iter().any(is_total)),
        );
        let mut normal = true;
        for (index, case) in cases.iter().enumerate() {
            let Data::Case {
                rule,
                statements,
                body,
                ..
            } = file.data(*case)
            else {
                continue;
            };
            let own = match body {
                Some(body) if *rule => match file.data(*body) {
                    Data::Throw { .. } => false,
                    Data::Block { .. } => self.completes(*body) || self.breaks.contains(&node),
                    _ => true,
                },
                _ => self.all(statements) || self.breaks.contains(&node),
            };
            normal = if exhaustive && (index == 0 || !*rule) {
                own
            } else {
                normal || own
            };
        }
        normal || self.breaks.contains(&node)
    }
}

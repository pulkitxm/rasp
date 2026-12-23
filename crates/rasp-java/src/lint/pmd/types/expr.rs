use std::rc::Rc;

use super::call::Call;
use super::infer::Inference;
use super::model::{Engine, FieldId, Origin, Prim, Sig, Ty, access};
use super::role::Role;
use super::scope::{Meaning, Variable};
use super::source::{flags_of, variable_node};
use crate::ast::{BinaryOp, Data, Flags, Id, LiteralKind, UnaryOp};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextKind {
    Invocation,
    Assignment,
    Cast,
    Numeric,
    Text,
    Conditional,
    Missing,
    Boolean,
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Context {
    Missing,
    Regular(ContextKind, Ty),
    Argument { call: Id, arg: Id },
}

const DEEPEST: u32 = 120;
const LONG_SPINE: usize = 40;
const MOST_LINKS: usize = 400;

#[derive(Debug, Clone, Copy)]
pub(super) struct Marks {
    typing: usize,
    mirrors: usize,
    sites: usize,
    contexts: usize,
}

impl<'s> Engine<'_, 's> {
    pub(super) fn strip(&self, node: Id) -> Id {
        let mut node = node;
        while let Data::Parenthesized { expr } = self.file.data(node) {
            node = *expr;
        }
        node
    }

    pub(super) fn outer(&self, node: Id) -> Option<(Id, Id)> {
        let mut child = node;
        let mut parent = self.file.parent(node)?;
        while matches!(self.file.data(parent), Data::Parenthesized { .. }) {
            child = parent;
            parent = self.file.parent(parent)?;
        }
        Some((parent, child))
    }

    pub(super) fn expression_type(&mut self, node: Id) -> Ty {
        self.typed(node, 0)
    }

    pub(super) fn is_qualifier(&self, node: Id) -> bool {
        let parent = self.file.parent(node).map(|parent| self.file.data(parent));
        matches!(
            parent,
            Some(Data::MemberSelect { .. } | Data::MemberReference { .. })
        )
    }

    fn step_left(&self, node: Id) -> Option<Id> {
        match self.file.data(node) {
            Data::Binary { left: next, .. }
            | Data::MemberSelect { expr: next, .. }
            | Data::ArrayAccess { expr: next, .. }
            | Data::Parenthesized { expr: next } => Some(*next),
            Data::MethodInvocation { select, .. } => match self.file.data(*select) {
                Data::MemberSelect { expr, .. } => Some(*expr),
                _ => None,
            },
            _ => None,
        }
    }

    fn unwind(&mut self, node: Id) {
        let mut spine = Vec::new();
        let mut current = node;
        while let Some(next) = self.step_left(current) {
            if self.inference.settled.contains(&next) {
                break;
            }
            spine.push(next);
            current = next;
        }
        if spine.len() < LONG_SPINE {
            return;
        }
        while let Some(next) = spine.pop() {
            if self.source.is_expression(next)
                && !matches!(self.file.data(next), Data::Parenthesized { .. })
            {
                _ = self.inference.settled.insert(next);
                let known = self.node_types.contains_key(&next);
                if !known {
                    let ty = self.compute(next, 0);
                    _ = self.node_types.entry(next).or_insert(ty);
                }
            }
        }
    }

    pub(super) fn typed(&mut self, node: Id, typing: u32) -> Ty {
        let node = self.strip(node);
        if let Some(ty) = self.node_types.get(&node).copied()
            && (typing == 0 || self.inference.settled.contains(&node))
        {
            return ty;
        }
        if self.inference.depth >= DEEPEST {
            return Ty::UNKNOWN;
        }
        self.inference.depth += 1;
        self.unwind(node);
        let ty = self.compute(node, typing);
        self.inference.depth -= 1;
        if typing == 0 || self.inference.settled.contains(&node) {
            _ = self.node_types.entry(node).or_insert(ty);
        }
        ty
    }

    fn compute(&mut self, node: Id, typing: u32) -> Ty {
        match self.file.data(node) {
            Data::Literal { kind } => match kind {
                LiteralKind::Int => Ty::INT,
                LiteralKind::Long => Ty::LONG,
                LiteralKind::Float => Ty::FLOAT,
                LiteralKind::Double => Ty::DOUBLE,
                LiteralKind::Char => Ty::CHAR,
                LiteralKind::String | LiteralKind::TextBlock => Ty::STRING,
                LiteralKind::Boolean => Ty::BOOLEAN,
                LiteralKind::Null => Ty::NULL,
            },
            Data::Identifier { .. } => self.identifier_type(node, typing),
            Data::MemberSelect { expr, name } => self.select_type(node, *expr, name, typing),
            Data::Unary { op, expr } => match op {
                UnaryOp::Not => Ty::BOOLEAN,
                UnaryOp::Plus | UnaryOp::Minus | UnaryOp::Complement => {
                    Self::unary_promotion(self.typed(*expr, typing))
                }
                _ => self.typed(*expr, typing),
            },
            Data::Binary { op, left, right } => self.binary_type(*op, *left, *right, typing),
            Data::InstanceOf { .. } => Ty::BOOLEAN,
            Data::Assignment { target, .. } | Data::CompoundAssignment { target, .. } => {
                let ty = self.typed(*target, typing);
                self.capture(ty)
            }
            Data::TypeCast { ty, .. } => self.type_of_node(*ty),
            Data::ArrayAccess { expr, .. } => {
                let array = self.typed(*expr, typing);
                let ty = match self.component(array) {
                    Some(component) => component,
                    None if array == Ty::UNKNOWN => self.fallback_type(node),
                    None => Ty::ERROR,
                };
                self.capture(ty)
            }
            Data::NewArray {
                ty: Some(ty),
                dimensions,
                ..
            } => {
                let mut ty = self.type_of_node(*ty);
                for _ in 0..dimensions.len().clamp(1, 255) {
                    ty = self.array(ty);
                }
                ty
            }
            Data::NewArray { ty: None, .. } => self.initializer_type(node),
            Data::MethodInvocation { .. }
            | Data::NewClass { .. }
            | Data::Conditional { .. }
            | Data::SwitchExpression { .. }
            | Data::Lambda { .. }
            | Data::MemberReference { .. } => self.poly_type(node),
            Data::PrimitiveType { .. }
            | Data::ArrayType { .. }
            | Data::ParameterizedType { .. }
            | Data::AnnotatedType { .. } => self.type_of_node(node),
            _ => Ty::ERROR,
        }
    }

    pub(super) fn initializer_type(&mut self, node: Id) -> Ty {
        let Some((parent, _)) = self.outer(node) else {
            return Ty::ERROR;
        };
        match self.file.data(parent) {
            Data::NewArray { .. } => {
                let array = self.typed(parent, 0);
                self.component(array).unwrap_or(Ty::ERROR)
            }
            Data::Variable(_) if !self.is_inferred(parent) => self.variable_type(parent),
            _ => Ty::ERROR,
        }
    }

    #[expect(
        clippy::manual_let_else,
        reason = "the match shows both outcomes side by side"
    )]
    fn binary_type(&mut self, op: BinaryOp, left: Id, right: Id, typing: u32) -> Ty {
        match op {
            BinaryOp::Or
            | BinaryOp::And
            | BinaryOp::Equal
            | BinaryOp::NotEqual
            | BinaryOp::Less
            | BinaryOp::LessEqual
            | BinaryOp::Greater
            | BinaryOp::GreaterEqual => Ty::BOOLEAN,
            BinaryOp::BitOr | BinaryOp::BitXor | BinaryOp::BitAnd => {
                let left = self.typed(left, typing).unboxed();
                let right = self.typed(right, typing).unboxed();
                if left.is_numeric() && right.is_numeric() {
                    return Self::binary_promotion(left, right);
                }
                if self.same(left, right) {
                    return left;
                }
                let known = match (left, right) {
                    (Ty::UNKNOWN, known) | (known, Ty::UNKNOWN) => known,
                    _ => return Ty::ERROR,
                };
                if known.is_numeric() {
                    Self::unary_promotion(known)
                } else if known == Ty::BOOLEAN {
                    known
                } else {
                    Ty::ERROR
                }
            }
            BinaryOp::ShiftLeft | BinaryOp::ShiftRight | BinaryOp::UnsignedShiftRight => {
                Self::unary_promotion(self.typed(left, typing))
            }
            _ => {
                let left = self.typed(left, typing);
                let right = self.typed(right, typing);
                if op == BinaryOp::Plus && (left == Ty::STRING || right == Ty::STRING) {
                    Ty::STRING
                } else if left == Ty::UNKNOWN {
                    right
                } else if right == Ty::UNKNOWN {
                    left
                } else {
                    Self::binary_promotion(left, right)
                }
            }
        }
    }

    pub(super) fn is_written(&self, node: Id) -> bool {
        let Some((parent, child)) = self.outer(node) else {
            return false;
        };
        match self.file.data(parent) {
            Data::Unary { op, .. } => matches!(
                op,
                UnaryOp::PreIncrement
                    | UnaryOp::PreDecrement
                    | UnaryOp::PostIncrement
                    | UnaryOp::PostDecrement
            ),
            Data::Assignment { target, .. } | Data::CompoundAssignment { target, .. } => {
                *target == child
            }
            _ => false,
        }
    }

    fn read(&mut self, node: Id, ty: Ty) -> Ty {
        if self.is_written(node) {
            ty
        } else {
            self.capture(ty)
        }
    }

    fn identifier_type(&mut self, node: Id, typing: u32) -> Ty {
        let Data::Identifier { name } = self.file.data(node) else {
            return Ty::ERROR;
        };
        if matches!(*name, "this" | "super") {
            let Some(class) = self.enclosing(node) else {
                return Ty::ERROR;
            };
            let own = self.declaration(class);
            if *name == "this" {
                return own;
            }
            return self.superclass(own).unwrap_or(Ty::OBJECT);
        }
        if self.is_qualifier(node) || self.source.role_of(node) != Role::Expression {
            match self.expression_name(node) {
                Some(Meaning::Variable(variable)) => {
                    return self.variable_access(node, variable, typing);
                }
                Some(Meaning::Class { .. } | Meaning::TypeVar(_)) => {
                    return self.type_of_node(node);
                }
                _ => return Ty::UNKNOWN,
            }
        }
        if let Some(tested) = self.tested_type(node, typing)
            && let Some(class) = self.class_of(tested)
            && self.has(class, access::ENUM)
        {
            if let Some(field) = self.declared_field(class, name) {
                let variable = Variable::Field {
                    owner: tested,
                    field,
                };
                _ = self.inference.symbols.insert(node, Some(variable));
            }
            return tested;
        }
        match self.find_variable(node, name) {
            Some(variable) => self.variable_access(node, variable, typing),
            None => self.fallback_type(node),
        }
    }

    fn tested(&self, node: Id) -> Option<Id> {
        let (label, _) = self.outer(node)?;
        if !matches!(self.file.data(label), Data::ConstantCaseLabel { .. }) {
            return None;
        }
        self.selector(label)
    }

    pub(super) fn selector(&self, label: Id) -> Option<Id> {
        let case = self.file.parent(label)?;
        match self.file.data(self.file.parent(case)?) {
            Data::Switch { selector, .. } | Data::SwitchExpression { selector, .. } => {
                Some(*selector)
            }
            _ => None,
        }
    }

    fn tested_type(&mut self, node: Id, typing: u32) -> Option<Ty> {
        let selector = self.tested(node)?;
        Some(self.typed(selector, typing))
    }

    fn is_lambda_param(&self, node: Id) -> bool {
        let parent = self.file.parent(node).map(|parent| self.file.data(parent));
        matches!(parent, Some(Data::Lambda { .. }))
    }

    fn variable_access(&mut self, node: Id, variable: Variable, typing: u32) -> Ty {
        _ = self.inference.symbols.insert(node, Some(variable));
        let ty = match variable {
            Variable::Local(declaration) => {
                let is_param = typing != 0 && self.is_lambda_param(declaration);
                let known = if is_param && self.is_inferred(declaration) {
                    self.typed_param(typing, declaration)
                } else {
                    None
                };
                known.unwrap_or_else(|| self.variable_type(declaration))
            }
            Variable::Field { owner, field } => self.field_sig_type(owner, field),
        };
        self.read(node, ty)
    }

    fn select_type(&mut self, node: Id, expr: Id, name: &'s str, typing: u32) -> Ty {
        match name {
            "class" => {
                let Some(class) = self.find_class("java.lang.Class") else {
                    return Ty::UNKNOWN;
                };
                let ty = self.type_of_node(expr);
                let ty = if ty == Ty::VOID {
                    Ty::BOXED_VOID
                } else {
                    ty.boxed()
                };
                return self.parameterise(class, &[ty]);
            }
            "this" | "super" => return self.type_of_node(expr),
            _ => {}
        }
        if self.is_qualifier(node) && self.is_name(node) {
            match self.expression_name(node) {
                Some(Meaning::Class { .. } | Meaning::TypeVar(_)) => {
                    return self.type_of_node(node);
                }
                Some(Meaning::Package) => return Ty::UNKNOWN,
                _ => {}
            }
        }
        let owner = self.typed(expr, typing);
        let owner = self.member_source(owner);
        if owner == Ty::UNKNOWN {
            return self.fallback_type(node);
        }
        let site = self.enclosing(node);
        let found = self.member_field(owner, name, site);
        let found = found.map(|(owner, field)| Variable::Field { owner, field });
        _ = self.inference.symbols.insert(node, found);
        match found {
            Some(Variable::Field { owner, field }) => {
                let ty = self.field_sig_type(owner, field);
                self.read(node, ty)
            }
            _ => self.fallback_type(node),
        }
    }

    fn qualifier_meaning(&mut self, node: Id) -> Option<Meaning> {
        let is_first = matches!(self.file.data(node), Data::Identifier { .. });
        let parent = self.file.parent(node).filter(|_| is_first)?;
        let is_select = matches!(self.file.data(parent), Data::MemberSelect { .. });
        is_select.then(|| self.expression_name(node)).flatten()
    }

    pub(super) fn reference(&mut self, node: Id) -> Option<Variable> {
        if !self.inference.symbols.contains_key(&node) {
            if let Some(Meaning::Variable(variable)) = self.qualifier_meaning(node) {
                return Some(variable);
            }
            _ = self.typed(node, 0);
        }
        self.inference.symbols.get(&node).copied().flatten()
    }

    fn fallback_type(&mut self, node: Id) -> Ty {
        if let Some(selector) = self.tested(node) {
            return self.typed(selector, 0);
        }
        match self.context_of(node, false, true) {
            Context::Regular(ContextKind::Assignment, ty) => ty,
            _ => Ty::UNKNOWN,
        }
    }

    pub(super) fn is_final_local(&self, node: Id) -> bool {
        let Some(variable) = variable_node(self.file, node) else {
            return false;
        };
        let parent = self.file.parent(node).map(|parent| self.file.data(parent));
        let is_resource = matches!(parent, Some(Data::Try { .. }));
        is_resource || flags_of(self.file, variable.modifiers).contains(Flags::FINAL)
    }

    fn poly_type(&mut self, node: Id) -> Ty {
        let marks = self.marks();
        let simulated = self.inference.simulated.take();
        let ty = self.compute_poly(node);
        self.inference.simulated = simulated;
        self.release(marks);
        ty
    }

    pub(super) fn marks(&self) -> Marks {
        Marks {
            typing: self.inference.typing.len(),
            mirrors: self.inference.mirrors.len(),
            sites: self.inference.sites.len(),
            contexts: self.inference.contexts.len(),
        }
    }

    pub(super) fn release(&mut self, marks: Marks) {
        let Inference {
            typing,
            mirrors,
            sites,
            contexts,
            ..
        } = &mut self.inference;
        typing.truncate(marks.typing);
        mirrors.truncate(marks.mirrors);
        sites.truncate(marks.sites);
        for context in contexts.iter_mut().skip(marks.contexts) {
            context.release();
        }
        if marks.sites == 0
            && let Some(empty) = contexts.find_mut(0_usize)
        {
            *empty = super::infer::Context::default();
        }
    }

    fn compute_poly(&mut self, node: Id) -> Ty {
        let context = self.context_of(node, false, true);
        let Context::Argument { call, .. } = context else {
            return self.poly_in(node, context);
        };
        if self.explicit_target(call).is_some() || self.is_constant_creation(call) {
            return self.infer_call(call, node, None);
        }
        _ = self.typed(call, 0);
        self.fetch(node)
    }

    pub(super) const fn poly_target(context: Context, is_functional: bool) -> Option<Ty> {
        match context {
            Context::Regular(ContextKind::Assignment, ty) => Some(ty),
            Context::Regular(ContextKind::Cast, ty) if is_functional => Some(ty),
            _ => None,
        }
    }

    fn poly_in(&mut self, node: Id, context: Context) -> Ty {
        match self.file.data(node) {
            Data::Lambda { .. } | Data::MemberReference { .. } => {
                self.infer_function(node, Self::poly_target(context, true))
            }
            Data::Conditional { .. } | Data::SwitchExpression { .. } => {
                let target = Self::poly_target(context, false);
                let mirror = self.mirror_of(node, None, target.is_none());
                if let Some(target) = target {
                    let own = self.standalone_type(mirror);
                    if own.is_some() {
                        _ = self.inference.standalone.insert(node);
                    }
                    return own.unwrap_or(target);
                }
                _ = self.inference.standalone.insert(node);
                if let Some(own) = self.standalone_type(mirror) {
                    return own;
                }
                let branches: Vec<Ty> = self
                    .yields(node)
                    .into_iter()
                    .map(|branch| self.typed(branch, 0))
                    .collect();
                self.common_type(&branches)
            }
            _ => self.infer_call(node, node, Self::poly_target(context, false)),
        }
    }

    fn infer_function(&mut self, node: Id, target: Option<Ty>) -> Ty {
        let mirror = self.mirror_of(node, None, false);
        self.infer_functional(mirror, target);
        self.node_types.get(&node).copied().unwrap_or(Ty::UNKNOWN)
    }

    fn infer_call(&mut self, call: Id, node: Id, target: Option<Ty>) -> Ty {
        let mirror = self.mirror_of(call, None, false);
        let site = self.new_site(mirror, target, None, None, false);
        self.infer_invocation(site);
        self.fetch(node)
    }

    fn fetch(&mut self, node: Id) -> Ty {
        if let Some(ty) = self.node_types.get(&node) {
            return *ty;
        }
        if let Some((parent, child)) = self.outer(node)
            && !self.args_of(parent).is_empty()
            && let Some(at) = self.argument_index(parent, child)
        {
            let call = self.call_of(parent);
            if !call.is_failed
                && let Some(target) = self.formal(&call.sig, at, call.is_varargs())
            {
                if matches!(
                    self.file.data(node),
                    Data::Lambda { .. } | Data::MemberReference { .. }
                ) {
                    return self.infer_function(node, Some(target));
                }
                return target;
            }
        }
        if self.inference.nested > 50 {
            return Ty::UNKNOWN;
        }
        self.inference.nested += 1;
        let ty = self.poly_in(node, Context::Missing);
        self.inference.nested -= 1;
        ty
    }

    pub(super) fn argument_index(&self, call: Id, arg: Id) -> Option<usize> {
        let args = self.args_of(call);
        let position = self.source.position(arg);
        let at = args.partition_point(|other| self.source.position(*other) < position);
        (args.get(at) == Some(&arg)).then_some(at)
    }

    pub(super) fn call_of(&mut self, node: Id) -> Call {
        _ = self.typed(node, 0);
        let call = self.inference.calls.get(&node).cloned();
        call.unwrap_or_else(|| self.missing_call())
    }

    pub(super) fn function_of_node(&mut self, node: Id) -> Rc<Sig> {
        _ = self.typed(node, 0);
        let function = self.inference.functions.get(&node).cloned();
        function.unwrap_or_else(|| Rc::clone(&self.unresolved))
    }

    fn common_type(&mut self, types: &[Ty]) -> Ty {
        let Some((head, tail)) = types.split_first() else {
            return Ty::OBJECT;
        };
        if tail.iter().all(|ty| self.same(*ty, *head)) {
            return *head;
        }
        let unboxed: Vec<Ty> = types.iter().map(|ty| ty.unboxed()).collect();
        if unboxed.iter().all(|ty| ty.is_primitive()) {
            for prim in [
                Prim::Boolean,
                Prim::Char,
                Prim::Byte,
                Prim::Short,
                Prim::Int,
                Prim::Long,
                Prim::Float,
                Prim::Double,
            ] {
                let fits = |ty: &Ty| *ty == prim.ty() || Self::widens(*ty, prim.ty());
                if unboxed.iter().all(fits) {
                    return prim.ty();
                }
            }
        }
        for ty in types {
            let boxed = ty.boxed();
            if unboxed.iter().all(|ty| self.converts_boxing(*ty, boxed)) {
                return boxed;
            }
        }
        self.lub(types)
    }

    pub(super) fn return_target(&self, node: Id) -> Option<Id> {
        self.file.ancestors(node).find(|id| {
            matches!(
                self.file.data(*id),
                Data::Lambda { .. } | Data::Method(_) | Data::Class(_)
            )
        })
    }

    fn return_type(&mut self, node: Id, internal: bool) -> Option<Ty> {
        let target = self.return_target(node)?;
        match self.file.data(target) {
            Data::Lambda { .. } => self.lambda_result(target, internal),
            Data::Method(method) => {
                let ty = self.type_of_node(method.return_type?);
                (ty != Ty::VOID).then_some(ty)
            }
            _ => None,
        }
    }

    fn lambda_result(&mut self, lambda: Id, internal: bool) -> Option<Ty> {
        let function = self.function_of_node(lambda);
        if !internal && self.depends_on_lambda(lambda, &function) {
            return None;
        }
        Some(function.ret)
    }

    #[expect(
        clippy::match_same_arms,
        reason = "arms are listed by meaning and keep their order"
    )]
    fn depends_on_lambda(&mut self, lambda: Id, function: &Rc<Sig>) -> bool {
        let owner = self.method(function.sym).owner;
        if function.sym == super::model::MethodId::UNRESOLVED
            || matches!(self.class(owner).origin, Origin::Missing)
        {
            return true;
        }
        let raw = self.raw_sig(function.sym);
        let formals = self.formals(owner);
        let mut vars: Vec<Ty> = formals.to_vec();
        vars.extend(function.vars.iter().map(|param| param.var));
        if !self.mentions(raw.ret, &vars) {
            return false;
        }
        match self.context_of(lambda, false, false) {
            Context::Missing => true,
            Context::Regular(ContextKind::Cast, _) => false,
            Context::Regular(..) => true,
            Context::Argument { call, arg } => {
                let explicit = match self.file.data(call) {
                    Data::MethodInvocation { type_args, .. } | Data::NewClass { type_args, .. } => {
                        !type_args.is_empty()
                    }
                    _ => false,
                };
                if explicit {
                    return false;
                }
                let at = self.argument_index(call, arg).unwrap_or(0);
                let call = self.call_of(call);
                if call.is_failed || call.had_choice {
                    return true;
                }
                let vars = self.method_vars(call.sig.sym);
                if vars.is_empty() {
                    return false;
                }
                let owner = self.method(call.sig.sym).owner;
                let owner = self.declaration(owner);
                let declared = self.sig_of(owner, call.sig.sym);
                let formal = self.formal(&declared, at, call.is_varargs());
                let Some(formal) = formal.filter(|formal| self.is_class_type(*formal)) else {
                    return false;
                };
                let subst = self.param_subst(formal);
                let result = self.subst(raw.ret, &subst);
                let vars: Vec<Ty> = call.sig.vars.iter().map(|param| param.var).collect();
                self.mentions(result, &vars)
            }
        }
    }

    pub(super) fn context_of(&mut self, node: Id, only_calls: bool, internal: bool) -> Context {
        let mut node = node;
        let mut only_calls = only_calls;
        let mut found: Option<Context> = None;
        for _ in 0..MOST_LINKS {
            let Some((parent, child)) = self.outer(node) else {
                break;
            };
            let data = self.file.data(parent);
            if let Some(call) = self.called_with(parent, child) {
                let context = Context::Argument { call, arg: child };
                if self.explicit_target(call).is_some()
                    || self.is_constant_creation(call)
                    || !internal
                {
                    return context;
                }
                found = Some(context);
                only_calls = true;
                node = call;
                continue;
            }
            match self.cascade(parent, child, internal) {
                Some(next) => {
                    node = next;
                    continue;
                }
                None if only_calls => break,
                None => {}
            }
            let context = match data {
                Data::Assignment { .. } if !self.source.is_expression(parent) => None,
                Data::NewArray { .. } if self.is_initializer(parent, child) => {
                    let array = self.typed(parent, 0);
                    self.component(array)
                        .map(|ty| Context::Regular(ContextKind::Assignment, ty))
                }
                Data::TypeCast { ty, .. } => {
                    let ty = self.type_of_node(*ty);
                    Some(Context::Regular(ContextKind::Cast, ty))
                }
                Data::Assignment { target, value }
                | Data::CompoundAssignment { target, value, .. }
                    if *value == child =>
                {
                    let ty = self.typed(*target, 0);
                    Some(Context::Regular(ContextKind::Assignment, ty))
                }
                Data::Return { .. } => self
                    .return_type(parent, internal)
                    .map(|ty| Context::Regular(ContextKind::Assignment, ty)),
                Data::Variable(variable)
                    if variable.init == Some(child) && !self.is_inferred(parent) =>
                {
                    let ty = self.variable_type(parent);
                    Some(Context::Regular(ContextKind::Assignment, ty))
                }
                Data::Yield { .. } => {
                    let owner = self
                        .file
                        .ancestors(parent)
                        .find(|id| matches!(self.file.data(*id), Data::SwitchExpression { .. }));
                    let Some(owner) = owner else {
                        return Context::Missing;
                    };
                    node = owner;
                    continue;
                }
                _ if self.explicit_target(node) == Some("super") => {
                    let class = self.enclosing(node);
                    let own = class.map(|class| self.declaration(class));
                    own.and_then(|own| self.superclass(own))
                        .map(|ty| Context::Regular(ContextKind::Assignment, ty))
                }
                _ if internal => None,
                _ => Some(self.conversion_context(node, parent, child)),
            };
            return context.unwrap_or(Context::Missing);
        }
        found.unwrap_or(Context::Missing)
    }

    fn called_with(&self, parent: Id, child: Id) -> Option<Id> {
        let is_argument = match self.file.data(parent) {
            Data::MethodInvocation { select, .. } => *select != child,
            Data::NewClass {
                enclosing,
                ty,
                body,
                ..
            } => *enclosing != Some(child) && *ty != child && *body != Some(child),
            _ => false,
        };
        is_argument.then_some(parent)
    }

    fn is_initializer(&self, array: Id, child: Id) -> bool {
        let Data::NewArray {
            initializers: Some(items),
            ..
        } = self.file.data(array)
        else {
            return false;
        };
        items
            .first()
            .is_some_and(|first| self.source.position(*first) <= self.source.position(child))
    }

    pub(super) fn cascade(&mut self, parent: Id, child: Id, internal: bool) -> Option<Id> {
        match self.file.data(parent) {
            Data::Case {
                rule: true, body, ..
            } if *body == Some(child) => {
                let switch = self.file.parent(parent)?;
                matches!(self.file.data(switch), Data::SwitchExpression { .. }).then_some(switch)
            }
            Data::Conditional { condition, .. } if *condition != child => {
                if !internal {
                    _ = self.typed(parent, 0);
                    if self.inference.standalone.contains(&parent) {
                        return None;
                    }
                }
                Some(parent)
            }
            Data::Lambda { body, .. } if internal && *body == child => Some(parent),
            _ => None,
        }
    }

    const fn numeric_context(ty: Ty) -> Context {
        if ty.is_numeric() {
            Context::Regular(ContextKind::Numeric, ty)
        } else {
            Context::Missing
        }
    }

    #[expect(
        clippy::match_same_arms,
        reason = "arms are listed by meaning and keep their order"
    )]
    fn conversion_context(&mut self, node: Id, parent: Id, child: Id) -> Context {
        let boolean = Context::Regular(ContextKind::Boolean, Ty::BOOLEAN);
        let text = Context::Regular(ContextKind::Text, Ty::STRING);
        match self.file.data(parent) {
            Data::ArrayAccess { index, .. } if *index == child => Self::numeric_context(Ty::INT),
            Data::Assert { condition, .. } => {
                if *condition == child {
                    boolean
                } else {
                    text
                }
            }
            Data::Lambda { body, .. } if *body == child => self
                .lambda_result(parent, false)
                .map_or(Context::Missing, |ty| {
                    Context::Regular(ContextKind::Assignment, ty)
                }),
            Data::If { .. } | Data::While { .. } | Data::DoWhile { .. } => boolean,
            Data::For { condition, .. } if *condition == Some(child) => boolean,
            Data::Conditional { condition, .. } => {
                if *condition == child {
                    return boolean;
                }
                let ty = self.typed(parent, 0);
                Context::Regular(ContextKind::Conditional, ty)
            }
            Data::InstanceOf { .. } => Context::Missing,
            Data::Binary { op, left, right } => {
                let is_right = *right == child;
                let other = if is_right { *left } else { *right };
                let own = self.typed(node, 0);
                let other = self.typed(other, 0);
                let whole = self.typed(parent, 0);
                match op {
                    BinaryOp::Or | BinaryOp::And => boolean,
                    BinaryOp::BitOr | BinaryOp::BitXor | BinaryOp::BitAnd => {
                        if whole == Ty::BOOLEAN {
                            boolean
                        } else {
                            Self::numeric_context(whole)
                        }
                    }
                    BinaryOp::ShiftLeft | BinaryOp::ShiftRight | BinaryOp::UnsignedShiftRight => {
                        Self::numeric_context(if is_right { Ty::INT } else { own.unboxed() })
                    }
                    BinaryOp::Equal | BinaryOp::NotEqual => {
                        if own.is_numeric() || other.is_numeric() {
                            let both = Self::binary_promotion(other.unboxed(), own.unboxed());
                            Self::numeric_context(both)
                        } else if own == Ty::BOOLEAN || other == Ty::BOOLEAN {
                            boolean
                        } else {
                            Context::Missing
                        }
                    }
                    BinaryOp::Plus if whole == Ty::STRING => text,
                    BinaryOp::Less
                    | BinaryOp::LessEqual
                    | BinaryOp::Greater
                    | BinaryOp::GreaterEqual => {
                        Self::numeric_context(Self::binary_promotion(own, other))
                    }
                    _ => Self::numeric_context(whole),
                }
            }
            Data::Unary { op, .. } => match op {
                UnaryOp::Plus | UnaryOp::Minus | UnaryOp::Complement => {
                    Self::numeric_context(self.typed(parent, 0))
                }
                UnaryOp::Not => boolean,
                _ => Context::Missing,
            },
            Data::Switch { selector, .. } | Data::SwitchExpression { selector, .. }
                if *selector == child =>
            {
                Self::numeric_context(self.typed(node, 0).unboxed())
            }
            _ => Context::Missing,
        }
    }

    pub(super) fn inferred_type(&mut self, node: Id) -> Ty {
        let Some(variable) = variable_node(self.file, node) else {
            return Ty::ERROR;
        };
        if let Some(init) = variable.init {
            let ty = self.typed(init, 0);
            return self.project_up(ty);
        }
        let Some(parent) = self.file.parent(node) else {
            return Ty::ERROR;
        };
        match self.file.data(parent) {
            Data::ForEach { expr, .. } => {
                let iterable = self.typed(*expr, 0);
                self.elements_of(iterable)
            }
            Data::Lambda { .. } => {
                drop(self.function_of_node(parent));
                self.inferred_param(node).unwrap_or(Ty::ERROR)
            }
            Data::BindingPattern { .. } => self.pattern_type(parent),
            _ => Ty::ERROR,
        }
    }

    pub(super) fn inferred_param(&mut self, node: Id) -> Option<Ty> {
        let parent = self.file.parent(node)?;
        let at = self
            .lambda_params(parent)
            .iter()
            .position(|param| *param == node)?;
        let function = self.inference.functions.get(&parent).cloned()?;
        if function.sym == super::model::MethodId::UNRESOLVED {
            return Some(Ty::UNKNOWN);
        }
        let ty = *function.params.get(at)?;
        Some(self.project_up(ty))
    }

    fn pattern_type(&mut self, pattern: Id) -> Ty {
        let Some(parent) = self.file.parent(pattern) else {
            return Ty::ERROR;
        };
        match self.file.data(parent) {
            Data::DeconstructionPattern { patterns, .. } => {
                let at = patterns.iter().position(|other| *other == pattern);
                at.map_or(Ty::ERROR, |at| self.component_type(parent, at))
            }
            Data::InstanceOf { expr, .. } => self.typed(*expr, 0),
            _ => Ty::ERROR,
        }
    }

    pub(super) fn record_pattern_type(&mut self, pattern: Id) -> Ty {
        let Data::DeconstructionPattern { deconstructor, .. } = self.file.data(pattern) else {
            return Ty::ERROR;
        };
        let ty = self.type_of_node(*deconstructor);
        let Some(label) = self.file.parent(pattern) else {
            return ty;
        };
        if !matches!(self.file.data(label), Data::PatternCaseLabel { .. }) {
            return ty;
        }
        let (Some(class), Some(selector)) = (self.class_of(ty), self.selector(label)) else {
            return ty;
        };
        let tested = self.typed(selector, 0);
        let inferred = self.subtype_parameterization(class, tested);
        self.capture(inferred)
    }

    fn component_type(&mut self, pattern: Id, at: usize) -> Ty {
        let ty = self.record_pattern_type(pattern);
        let Some(class) = self.class_of(ty) else {
            return Ty::ERROR;
        };
        if self.is_unresolved(class) {
            return Ty::UNKNOWN;
        }
        let components = self.members(class).components.clone();
        let field: Option<&FieldId> = components.get(at);
        field.map_or(Ty::ERROR, |field| self.field_sig_type(ty, *field))
    }
}

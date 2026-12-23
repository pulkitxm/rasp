use std::rc::Rc;

use super::call::Call;
use super::infer::{Attempt, Mismatch, Simulation};
use super::model::{ClassId, Engine, MethodId, Sig, Ty, access, next};
use super::ops::Conversion;
use super::scope::Meaning;
use super::source::completes;
use crate::ast::{Data, Id, UnaryOp};

#[derive(Debug, Clone)]
pub(super) enum Shape {
    Plain,
    Formal(Ty),
    Method,
    New,
    Explicit,
    Constant,
    Conditional,
    Switch,
    Lambda,
    Reference,
    Adapter {
        reference: u32,
        as_instance: bool,
        target: Rc<Sig>,
    },
}

#[expect(
    clippy::option_option,
    reason = "a missing answer and an answer of nothing differ"
)]
#[expect(
    clippy::partial_pub_fields,
    reason = "the private fields keep their invariants"
)]
#[derive(Debug, Clone)]
pub(super) struct Mirror {
    pub shape: Shape,
    pub node: Id,
    parent: Option<u32>,
    standalone: bool,
    typing: Option<u32>,
    pub inferred: Option<Ty>,
    pub call: Option<Call>,
    pub function: Option<Rc<Sig>>,
    parts: Option<Rc<[u32]>>,
    exact: Option<Option<Rc<Sig>>>,
}

#[derive(Debug, Clone)]
pub(super) struct Typing {
    vars: Vec<(Id, Option<Ty>)>,
    parent: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Species {
    Primitive,
    Reference,
    Void,
    Unknown,
}

pub(super) const fn species(ty: Option<Ty>) -> Species {
    match ty {
        Some(ty) if ty.is_primitive() => Species::Primitive,
        Some(Ty::VOID) => Species::Void,
        Some(ty) if !ty.is_special() => Species::Reference,
        _ => Species::Unknown,
    }
}

const NESTED: u32 = 300;

impl<'f, 's> Engine<'f, 's> {
    pub(super) fn mirror(&self, mirror: u32) -> &Mirror {
        &self.inference.mirrors[mirror as usize]
    }

    pub(super) fn mirror_mut(&mut self, mirror: u32) -> &mut Mirror {
        &mut self.inference.mirrors[mirror as usize]
    }

    fn add_mirror(&mut self, shape: Shape, node: Id, parent: Option<u32>, standalone: bool) -> u32 {
        let id = next(self.inference.mirrors.len());
        self.inference.mirrors.push(Mirror {
            shape,
            node,
            parent,
            standalone,
            typing: None,
            inferred: None,
            call: None,
            function: None,
            parts: None,
            exact: None,
        });
        id
    }

    pub(super) fn invocation_shape(&self, node: Id) -> Option<Shape> {
        match self.file.data(node) {
            Data::MethodInvocation { .. } if self.explicit_target(node).is_some() => {
                Some(Shape::Explicit)
            }
            Data::MethodInvocation { .. } => Some(Shape::Method),
            Data::NewClass { .. } if self.is_constant_creation(node) => Some(Shape::Constant),
            Data::NewClass { .. } => Some(Shape::New),
            _ => None,
        }
    }

    pub(super) fn is_constant_creation(&self, node: Id) -> bool {
        let parent = self.file.parent(node).map(|parent| self.file.data(parent));
        matches!(parent, Some(Data::Variable(variable)) if variable.enum_constant)
    }

    pub(super) fn explicit_target(&self, node: Id) -> Option<&'s str> {
        let Data::MethodInvocation { select, .. } = self.file.data(node) else {
            return None;
        };
        match self.file.data(*select) {
            Data::Identifier { name } | Data::MemberSelect { name, .. }
                if matches!(*name, "this" | "super") =>
            {
                Some(name)
            }
            _ => None,
        }
    }

    pub(super) fn mirror_of(&mut self, node: Id, parent: Option<u32>, standalone: bool) -> u32 {
        let node = self.strip(node);
        let shape = match self.file.data(node) {
            Data::Lambda { .. } if self.simulation_of(node).is_some() => {
                let mirror = self.add_mirror(Shape::Reference, node, parent, standalone);
                self.mirror_mut(mirror).exact = Some(None);
                return mirror;
            }
            Data::Lambda { .. } => return self.lambda_mirror(node, parent),
            Data::MemberReference { .. } => Shape::Reference,
            Data::Conditional { .. } => return self.conditional_mirror(node, parent, standalone),
            Data::SwitchExpression { .. } => return self.switch_mirror(node, parent, standalone),
            _ => self.invocation_shape(node).unwrap_or(Shape::Plain),
        };
        self.add_mirror(shape, node, parent, standalone)
    }

    fn conditional_mirror(&mut self, node: Id, parent: Option<u32>, standalone: bool) -> u32 {
        let mirror = self.add_mirror(Shape::Conditional, node, parent, standalone);
        if let Data::Conditional {
            then, otherwise, ..
        } = *self.file.data(node)
        {
            self.inference.nested += 1;
            let parts = if self.inference.nested > NESTED {
                Rc::from([])
            } else {
                let then = self.mirror_of(then, Some(mirror), standalone);
                let otherwise = self.mirror_of(otherwise, Some(mirror), standalone);
                Rc::from([then, otherwise])
            };
            self.inference.nested -= 1;
            self.mirror_mut(mirror).parts = Some(parts);
        }
        mirror
    }

    fn switch_mirror(&mut self, node: Id, parent: Option<u32>, standalone: bool) -> u32 {
        let mirror = self.add_mirror(Shape::Switch, node, parent, standalone);
        let yields = self.yields(node);
        let parts = yields
            .into_iter()
            .map(|node| self.mirror_of(node, Some(mirror), standalone))
            .collect();
        self.mirror_mut(mirror).parts = Some(parts);
        mirror
    }

    fn lambda_mirror(&mut self, node: Id, parent: Option<u32>) -> u32 {
        let mirror = self.add_mirror(Shape::Lambda, node, parent, false);
        if !self.is_explicit_lambda(mirror) {
            let unknown = vec![None; self.lambda_params(node).len()];
            self.bind_params(mirror, unknown);
        }
        mirror
    }

    pub(super) fn yields(&self, switch: Id) -> Vec<Id> {
        let Data::SwitchExpression { cases, .. } = self.file.data(switch) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for case in cases {
            let Data::Case {
                statements, body, ..
            } = self.file.data(*case)
            else {
                continue;
            };
            if let Some(body) = body.filter(|body| self.source.is_expression(*body)) {
                found.push(body);
                continue;
            }
            for statement in statements.iter().chain(body) {
                self.file.ast.walk(*statement, &mut |id, _| {
                    if let Data::Yield { expr } = self.file.data(id) {
                        found.push(*expr);
                    }
                    !matches!(
                        self.file.data(id),
                        Data::Class(_) | Data::Lambda { .. } | Data::SwitchExpression { .. }
                    )
                });
            }
        }
        found
    }

    fn typing(&self, mirror: u32) -> u32 {
        let mut mirror = self.mirror(mirror);
        loop {
            if let Some(typing) = mirror.typing {
                return typing;
            }
            match mirror.parent {
                Some(parent) => mirror = self.mirror(parent),
                None => return 0,
            }
        }
    }

    pub(super) fn typed_param(&self, typing: u32, node: Id) -> Option<Ty> {
        let mut typing = typing;
        while typing != 0 {
            let current = self.inference.typing.get(typing as usize)?;
            if let Some((_, ty)) = current.vars.iter().find(|(var, _)| *var == node) {
                return *ty;
            }
            typing = current.parent;
        }
        None
    }

    fn bind_params(&mut self, mirror: u32, types: Vec<Option<Ty>>) {
        let params = self.lambda_params(self.mirror(mirror).node);
        if params.is_empty() {
            return;
        }
        let parent = self
            .mirror(mirror)
            .parent
            .map_or(0, |parent| self.typing(parent));
        if self.inference.typing.is_empty() {
            self.inference.typing.push(Typing {
                vars: Vec::new(),
                parent: 0,
            });
        }
        let id = next(self.inference.typing.len());
        self.inference.typing.push(Typing {
            vars: params.iter().copied().zip(types).collect(),
            parent,
        });
        self.mirror_mut(mirror).typing = Some(id);
    }

    pub(super) fn update_params(&mut self, mirror: u32, types: &[Ty]) {
        if !self.is_explicit_lambda(mirror) {
            self.bind_params(mirror, types.iter().copied().map(Some).collect());
        }
    }

    pub(super) fn is_functional(&self, mirror: u32) -> bool {
        matches!(self.mirror(mirror).shape, Shape::Lambda | Shape::Reference)
    }

    pub(super) fn is_branching(&self, mirror: u32) -> bool {
        matches!(
            self.mirror(mirror).shape,
            Shape::Conditional | Shape::Switch
        )
    }

    pub(super) fn is_invocation(&self, mirror: u32) -> bool {
        !matches!(self.mirror(mirror).shape, Shape::Plain | Shape::Formal(_))
            && !self.is_functional(mirror)
            && !self.is_branching(mirror)
    }

    pub(super) fn is_constructor(&self, mirror: u32) -> bool {
        matches!(
            self.mirror(mirror).shape,
            Shape::New | Shape::Explicit | Shape::Constant
        )
    }

    pub(super) fn lambda_params(&self, node: Id) -> &'f [Id] {
        match self.file.data(node) {
            Data::Lambda { params, .. } => params,
            _ => &[],
        }
    }

    pub(super) fn has_written_type(&self, param: Id) -> bool {
        matches!(self.file.data(param), Data::Variable(variable) if variable.ty.is_some())
    }

    pub(super) fn is_explicit_lambda(&self, mirror: u32) -> bool {
        let params = self.lambda_params(self.mirror(mirror).node);
        params.is_empty() || params.iter().any(|param| self.has_written_type(*param))
    }

    pub(super) fn explicit_params(&mut self, mirror: u32) -> Option<Vec<Ty>> {
        if !self.is_explicit_lambda(mirror) {
            return None;
        }
        let params = self.lambda_params(self.mirror(mirror).node).to_vec();
        let types = params.iter().map(|param| {
            if self.has_written_type(*param) {
                self.variable_type(*param)
            } else {
                Ty::UNKNOWN
            }
        });
        Some(types.collect())
    }

    pub(super) fn param_count(&self, mirror: u32) -> usize {
        self.lambda_params(self.mirror(mirror).node).len()
    }

    fn lambda_body(&self, mirror: u32) -> Option<Id> {
        match self.file.data(self.mirror(mirror).node) {
            Data::Lambda { body, .. } => Some(*body),
            _ => None,
        }
    }

    pub(super) fn returns_of(&self, block: Id) -> Vec<Option<Id>> {
        let mut found = Vec::new();
        self.file.ast.walk(block, &mut |id, _| {
            if let Data::Return { expr } = self.file.data(id) {
                found.push(*expr);
            }
            !matches!(self.file.data(id), Data::Class(_) | Data::Lambda { .. })
        });
        found
    }

    pub(super) fn results(&mut self, mirror: u32) -> Vec<u32> {
        let Some(body) = self.lambda_body(mirror) else {
            return Vec::new();
        };
        let nodes = if matches!(self.file.data(body), Data::Block { .. }) {
            self.returns_of(body).into_iter().flatten().collect()
        } else {
            vec![body]
        };
        nodes
            .into_iter()
            .map(|node| self.mirror_of(node, Some(mirror), false))
            .collect()
    }

    pub(super) fn accepts_void(&self, mirror: u32, void: bool) -> bool {
        let Some(body) = self.lambda_body(mirror) else {
            return false;
        };
        if matches!(self.file.data(body), Data::Block { .. }) {
            let returns = self.returns_of(body);
            return returns.iter().all(|expr| void == expr.is_none())
                && (void || !completes(self.file, body));
        }
        !void
            || matches!(
                self.file.data(body),
                Data::MethodInvocation { .. }
                    | Data::NewClass { .. }
                    | Data::Assignment { .. }
                    | Data::CompoundAssignment { .. }
                    | Data::Unary {
                        op: UnaryOp::PreIncrement
                            | UnaryOp::PreDecrement
                            | UnaryOp::PostIncrement
                            | UnaryOp::PostDecrement,
                        ..
                    }
            )
    }

    pub(super) fn arguments(&mut self, mirror: u32) -> Rc<[u32]> {
        if let Some(parts) = &self.mirror(mirror).parts {
            return Rc::clone(parts);
        }
        let current = self.mirror(mirror).clone();
        let parts: Rc<[u32]> = if let Shape::Adapter {
            as_instance,
            target,
            reference,
        } = &current.shape
        {
            let skipped = usize::from(*as_instance && !target.params.is_empty());
            let formals = target.params.iter().skip(skipped);
            formals
                .map(|ty| {
                    self.add_mirror(Shape::Formal(*ty), current.node, Some(*reference), false)
                })
                .collect()
        } else {
            let args = self.args_of(current.node).to_vec();
            args.into_iter()
                .map(|arg| self.mirror_of(arg, Some(mirror), false))
                .collect()
        };
        self.mirror_mut(mirror).parts = Some(Rc::clone(&parts));
        parts
    }

    pub(super) fn args_of(&self, node: Id) -> &'f [Id] {
        match self.file.data(node) {
            Data::MethodInvocation { args, .. } | Data::NewClass { args, .. } => args,
            _ => &[],
        }
    }

    pub(super) fn parts(&self, mirror: u32) -> Rc<[u32]> {
        self.mirror(mirror)
            .parts
            .as_ref()
            .map_or_else(|| Rc::from([]), Rc::clone)
    }

    #[expect(
        clippy::manual_let_else,
        reason = "the match shows both outcomes side by side"
    )]
    pub(super) fn type_arguments(&mut self, mirror: u32) -> Vec<Ty> {
        let node = self.mirror(mirror).node;
        let nodes = match self.file.data(node) {
            Data::MethodInvocation { type_args, .. }
            | Data::NewClass { type_args, .. }
            | Data::MemberReference { type_args, .. } => type_args,
            _ => return Vec::new(),
        };
        nodes.iter().map(|node| self.type_of_node(*node)).collect()
    }

    fn simulation_of(&self, node: Id) -> Option<&Simulation> {
        let simulated = self.inference.simulated.as_ref();
        simulated.filter(|simulated| simulated.node == node)
    }

    pub(super) fn set_inferred(&mut self, mirror: u32, ty: Option<Ty>) {
        let is_observing = self.inference.simulated.is_some();
        let current = self.mirror_mut(mirror);
        if matches!(current.shape, Shape::Plain | Shape::Formal(_)) {
            return;
        }
        current.inferred = ty;
        if is_observing || matches!(current.shape, Shape::Adapter { .. }) {
            return;
        }
        let node = current.node;
        _ = match ty {
            Some(ty) => self.node_types.insert(node, ty),
            None => self.node_types.remove(&node),
        };
    }

    pub(super) fn set_call(&mut self, mirror: u32, call: Call) {
        let is_observing = self.inference.simulated.is_some();
        let current = self.mirror_mut(mirror);
        current.call = Some(call.clone());
        if !is_observing && !matches!(current.shape, Shape::Adapter { .. }) {
            let node = current.node;
            drop(self.inference.calls.insert(node, call));
        }
    }

    pub(super) fn set_function(&mut self, mirror: u32, function: Option<Rc<Sig>>) {
        let is_observing = self.inference.simulated.is_some();
        let current = self.mirror_mut(mirror);
        current.function.clone_from(&function);
        if is_observing {
            return;
        }
        let node = current.node;
        drop(match function {
            Some(function) => self.inference.functions.insert(node, function),
            None => self.inference.functions.remove(&node),
        });
    }

    #[expect(
        clippy::unnecessary_wraps,
        reason = "the signature is shared with other callbacks"
    )]
    pub(super) fn fail_functional(&mut self, mirror: u32, target: Option<Ty>) -> Attempt<()> {
        self.set_inferred(mirror, Some(target.unwrap_or(Ty::UNKNOWN)));
        let unresolved = Rc::clone(&self.unresolved);
        self.set_function(mirror, Some(unresolved));
        if matches!(self.mirror(mirror).shape, Shape::Reference) {
            let mut call = self.missing_call();
            let searched = self.searched_type(mirror);
            if !self.is_unresolved_type(searched)
                && let Some(exact) = self.exact_method(mirror)
            {
                call = call.with(exact);
            }
            self.set_call(mirror, call);
        }
        Ok(())
    }

    pub(super) fn ground_tree(&mut self, mirror: u32) {
        if self.is_functional(mirror) {
            if let Some(function) = self.mirror(mirror).function.clone() {
                let function = self.final_sig(&function);
                self.set_function(mirror, Some(function));
            }
            return;
        }
        if let Some(ty) = self.mirror(mirror).inferred {
            let ty = self.ground_or(ty, Ty::ERROR);
            self.set_inferred(mirror, Some(ty));
        }
        if self.is_invocation(mirror) {
            for part in self.arguments(mirror).iter() {
                self.ground_tree(*part);
            }
        }
    }

    pub(super) fn standalone_type(&mut self, mirror: u32) -> Option<Ty> {
        let current = self.mirror(mirror);
        let (node, standalone) = (current.node, current.standalone);
        match current.shape {
            Shape::Plain => {
                let typing = self.typing(mirror);
                Some(self.typed(node, typing))
            }
            Shape::Formal(ty) => Some(ty),
            Shape::Method => {
                let sig = self.standalone_call(mirror).sig;
                (standalone || !self.is_context_dependent(&sig)).then_some(sig.ret)
            }
            Shape::New if self.simulation_of(node).is_some() => None,
            Shape::New if self.is_diamond(node) => {
                standalone.then(|| self.standalone_call(mirror).sig.ret)
            }
            Shape::New => Some(self.new_type(mirror)),
            Shape::Conditional => self.conditional_type(mirror),
            _ => None,
        }
    }

    pub(super) fn standalone_species(&mut self, mirror: u32) -> Species {
        let node = self.mirror(mirror).node;
        match self.mirror(mirror).shape {
            Shape::New if self.simulation_of(node).is_none() => Species::Reference,
            Shape::Method => species(Some(self.standalone_call(mirror).sig.ret)),
            _ => species(self.standalone_type(mirror)),
        }
    }

    pub(super) fn standalone_call(&mut self, mirror: u32) -> Call {
        let site = self.new_site(mirror, None, None, None, false);
        if self.mirror(mirror).standalone {
            self.infer_invocation(site);
            let call = self.mirror(mirror).call.clone();
            return call.unwrap_or_else(|| self.missing_call());
        }
        self.compile_time_call(site)
    }

    pub(super) fn is_context_dependent(&mut self, sig: &Rc<Sig>) -> bool {
        let sig = Self::adapted(sig);
        let vars: Vec<Ty> = sig.vars.iter().map(|param| param.var).collect();
        self.mentions(sig.ret, &vars)
    }

    fn conditional_type(&mut self, mirror: u32) -> Option<Ty> {
        let current = self.mirror(mirror);
        let (node, may_be_poly) = (current.node, !current.standalone);
        if let Some(known) = self.node_types.get(&node).copied()
            && (known.unboxed().is_primitive() || !may_be_poly)
        {
            return Some(known);
        }
        let found = self.conditional_standalone(mirror, may_be_poly);
        if let Some(ty) = found
            && self.inference.simulated.is_none()
        {
            _ = self.node_types.insert(node, ty);
        }
        found
    }

    fn conditional_standalone(&mut self, mirror: u32, may_be_poly: bool) -> Option<Ty> {
        let parts = self.parts(mirror);
        let [then, otherwise] = *parts else {
            return (!may_be_poly).then_some(Ty::UNKNOWN);
        };
        let is_simple =
            |ty: Option<Ty>| ty.is_some_and(|ty| ty == Ty::NULL || ty.unboxed().is_primitive());
        let first = self.branch_type(then);
        if may_be_poly && !is_simple(first) {
            return None;
        }
        let second = self.branch_type(otherwise);
        if may_be_poly && !is_simple(second) {
            return None;
        }
        let (first, second) = match (first, second) {
            (Some(first), Some(second)) => (first, second),
            (None, None) => return Some(Ty::NULL),
            (first, second) => return first.or(second),
        };
        if may_be_poly && (first == Ty::NULL || second == Ty::NULL) {
            if first == second {
                return None;
            }
            let other = if first == Ty::NULL { second } else { first };
            return Some(other.boxed());
        }
        let (a, b) = (first.unboxed(), second.unboxed());
        if self.same(a, b) {
            return Some(if self.same(first, second) { first } else { a });
        }
        if (a, b) == (Ty::BYTE, Ty::SHORT) || (a, b) == (Ty::SHORT, Ty::BYTE) {
            return Some(Ty::SHORT);
        }
        let (then, otherwise) = (self.mirror(then).node, self.mirror(otherwise).node);
        if self.fits_constant(otherwise, second, a) {
            return Some(a);
        }
        if self.fits_constant(then, first, b) {
            return Some(b);
        }
        if first.is_numeric() && second.is_numeric() {
            return Some(Self::binary_promotion(a, b));
        }
        let common = self.lub(&[first.boxed(), second.boxed()]);
        Some(self.capture(common))
    }

    fn fits_constant(&mut self, node: Id, ty: Ty, target: Ty) -> bool {
        if ty != Ty::INT || !matches!(target, Ty::BYTE | Ty::SHORT | Ty::CHAR) {
            return false;
        }
        let Some(value) = self.constant(node).and_then(|constant| constant.int()) else {
            return false;
        };
        match target {
            Ty::BYTE => i8::try_from(value).is_ok(),
            Ty::SHORT => i16::try_from(value).is_ok(),
            _ => u16::try_from(value).is_ok(),
        }
    }

    fn branch_type(&mut self, mirror: u32) -> Option<Ty> {
        match self.mirror(mirror).shape {
            Shape::New | Shape::Constant => self.standalone_type(mirror).map(Ty::unboxed),
            Shape::Plain | Shape::Conditional | Shape::Method => self.standalone_type(mirror),
            _ => None,
        }
    }

    pub(super) fn is_diamond(&self, node: Id) -> bool {
        let Data::NewClass { ty, .. } = self.file.data(node) else {
            return false;
        };
        self.simulation_of(node).is_some()
            || matches!(self.file.data(*ty), Data::ParameterizedType { args, .. } if args.is_empty())
    }

    pub(super) fn anonymous_body(&self, node: Id) -> Option<Id> {
        match self.file.data(node) {
            Data::NewClass { body, .. } => *body,
            _ => None,
        }
    }

    fn superclass_type(&mut self, class: ClassId) -> Ty {
        let ty = self.declaration(class);
        self.superclass(ty).unwrap_or(Ty::OBJECT)
    }

    pub(super) fn new_type(&mut self, mirror: u32) -> Ty {
        let node = self.mirror(mirror).node;
        if let Data::NewClass { ty, .. } = self.file.data(node)
            && !self.is_constant_creation(node)
        {
            let written = self.type_of_node(*ty);
            if self.is_diamond(node) && self.is_class_type(written) {
                return self.generic_declaration(written);
            }
            return written;
        }
        let Some(class) = self.enclosing(node) else {
            return Ty::UNKNOWN;
        };
        if self.explicit_target(node) == Some("super") {
            self.superclass_type(class)
        } else {
            self.declaration(class)
        }
    }

    pub(super) fn unresolved_type(&mut self, mirror: u32) -> Option<Ty> {
        let node = self.mirror(mirror).node;
        if !self.is_constructor(mirror) || self.simulation_of(node).is_some() {
            return None;
        }
        let created = self.new_type(mirror);
        if !self.is_diamond(node) {
            return Some(created);
        }
        if let Some((parent, _)) = self.outer(node)
            && let Data::Variable(variable) = self.file.data(parent)
            && variable.ty.is_some()
        {
            return Some(self.variable_type(parent));
        }
        let Some(class) = self.class_of(created) else {
            return Some(created);
        };
        let errors = vec![Ty::ERROR; self.class_vars(class).len()];
        Some(self.with_args(created, &errors))
    }

    pub(super) fn constructors(&mut self, ty: Ty) -> Vec<Rc<Sig>> {
        if self.component(ty).is_some() {
            return vec![self.sig_of(ty, MethodId::ARRAY_NEW)];
        }
        let Some(class) = self.class_of(ty) else {
            return Vec::new();
        };
        let members = self.members(class);
        let constructors = members.constructors.iter();
        constructors
            .map(|method| self.sig_of(ty, *method))
            .collect()
    }

    pub(super) fn accessible_constructors(&mut self, ty: Ty, site: ClassId) -> Vec<Rc<Sig>> {
        let mut found = self.constructors(ty);
        found.retain(|sig| self.is_accessible(sig.sym, site));
        found
    }

    #[expect(
        clippy::needless_pass_by_ref_mut,
        reason = "the caller lends exclusive access on purpose"
    )]
    pub(super) fn site_class(&mut self, mirror: u32) -> Option<ClassId> {
        let node = self.mirror(mirror).node;
        match self.anonymous_body(node) {
            Some(body) if !self.is_constant_creation(node) => self.class_of_node(body),
            _ => self.enclosing(node),
        }
    }

    pub(super) fn qualifier(&self, node: Id) -> Option<Id> {
        let Data::MethodInvocation { select, .. } = self.file.data(node) else {
            return None;
        };
        match self.file.data(*select) {
            Data::MemberSelect { expr, .. } => Some(self.strip(*expr)),
            _ => None,
        }
    }

    pub(super) fn candidates(&mut self, mirror: u32) -> Vec<Rc<Sig>> {
        let node = self.mirror(mirror).node;
        match self.mirror(mirror).shape.clone() {
            Shape::Method => self.method_candidates(mirror, node),
            Shape::New => {
                let mut created = self.new_type(mirror);
                let Some(site) = self.site_class(mirror) else {
                    return Vec::new();
                };
                if self.anonymous_body(node).is_some() && self.is_interface_type(created) {
                    created = Ty::OBJECT;
                }
                self.accessible_constructors(created, site)
            }
            Shape::Constant => {
                let created = self.new_type(mirror);
                self.constructors(created)
            }
            Shape::Explicit => {
                let created = self.new_type(mirror);
                let mut found = self.constructors(created);
                if self.explicit_target(node) == Some("super") {
                    let site = self.enclosing(node).map(|class| self.nest_root(class));
                    found.retain(|sig| {
                        let method = self.method(sig.sym);
                        let (flags, owner) = (method.flags, method.owner);
                        self.reaches(flags, owner, site, true)
                    });
                }
                found
            }
            Shape::Adapter {
                reference,
                as_instance,
                target,
            } => self.reference_candidates(reference, as_instance, &target),
            _ => Vec::new(),
        }
    }

    #[expect(
        clippy::useless_let_if_seq,
        reason = "the statements read in the order they apply"
    )]
    fn method_candidates(&mut self, mirror: u32, node: Id) -> Vec<Rc<Sig>> {
        let Data::MethodInvocation { select, .. } = self.file.data(node) else {
            return Vec::new();
        };
        let (expr, name) = match self.file.data(*select) {
            Data::Identifier { name } => return self.methods_in_scope(node, name),
            Data::MemberSelect { expr, name } => (self.strip(*expr), *name),
            _ => return Vec::new(),
        };
        let Some(site) = self.enclosing(node) else {
            return Vec::new();
        };
        let typing = self.typing(mirror);
        let mut receiver = self.typed(expr, typing);
        if let Some(body) = self.anonymous_body(expr)
            && let Some(class) = self.class_of_node(body)
        {
            receiver = self.declaration(class);
        }
        let receiver = self.member_source(receiver);
        let only_static = self.named_type(expr).is_some();
        self.methods_of(receiver, name, only_static, site)
    }

    pub(super) fn receiver_type(&mut self, mirror: u32) -> Option<Ty> {
        let node = self.mirror(mirror).node;
        match self.mirror(mirror).shape {
            Shape::Method => match self.qualifier(node) {
                Some(expr) => {
                    let typing = self.typing(mirror);
                    Some(self.typed(expr, typing))
                }
                None => self.enclosing(node).map(|class| self.declaration(class)),
            },
            Shape::Adapter { reference, .. } => Some(self.searched_type(reference)),
            _ => None,
        }
    }

    pub(super) fn named_type(&mut self, node: Id) -> Option<Ty> {
        match self.file.data(node) {
            Data::PrimitiveType { .. }
            | Data::ArrayType { .. }
            | Data::ParameterizedType { .. }
            | Data::AnnotatedType { .. } => return Some(self.type_of_node(node)),
            Data::Identifier { .. } | Data::MemberSelect { .. } => {}
            _ => return None,
        }
        if self.source.role_of(node) == super::role::Role::Type {
            return Some(self.type_of_node(node));
        }
        if !self.is_qualifier(node) {
            return None;
        }
        match self.expression_name(node) {
            Some(Meaning::Class { .. } | Meaning::TypeVar(_)) => Some(self.type_of_node(node)),
            _ => None,
        }
    }

    fn reference_name(&self, mirror: u32) -> Option<(String, bool)> {
        let node = self.mirror(mirror).node;
        match self.file.data(node) {
            Data::MemberReference { name, is_new, .. } => Some(((*name).to_owned(), *is_new)),
            _ => self
                .simulation_of(node)
                .map(|simulated| (simulated.name.clone(), false)),
        }
    }

    fn reference_left(&self, mirror: u32) -> Option<Id> {
        match self.file.data(self.mirror(mirror).node) {
            Data::MemberReference { expr, .. } => Some(self.strip(*expr)),
            _ => None,
        }
    }

    pub(super) fn is_constructor_reference(&self, mirror: u32) -> bool {
        self.reference_name(mirror)
            .is_some_and(|(_, is_new)| is_new)
    }

    pub(super) fn searched_type(&mut self, mirror: u32) -> Ty {
        let Some(expr) = self.reference_left(mirror) else {
            let simulated = self.simulation_of(self.mirror(mirror).node);
            return simulated.map_or(Ty::UNKNOWN, |simulated| simulated.searched);
        };
        self.named_type(expr).unwrap_or_else(|| self.typed(expr, 0))
    }

    pub(super) fn left_type(&mut self, mirror: u32) -> Option<Ty> {
        match self.reference_left(mirror) {
            Some(expr) => self.named_type(expr),
            None => self.simulation_of(self.mirror(mirror).node)?.left,
        }
    }

    pub(super) fn exact_method(&mut self, mirror: u32) -> Option<Rc<Sig>> {
        if let Some(exact) = &self.mirror(mirror).exact {
            return exact.clone();
        }
        let exact = self.find_exact(mirror);
        self.mirror_mut(mirror).exact = Some(exact.clone());
        exact
    }

    fn is_reifiable(&mut self, ty: Ty) -> bool {
        let element = self.element(ty);
        if element.is_primitive() {
            return true;
        }
        let mut current = Some(element);
        while let Some(ty) = current {
            let Some(class) = self.class_shape(ty) else {
                return false;
            };
            current = class.outer;
            if self.is_parameterized(ty) || self.is_generic_type(ty) && !self.is_raw(ty) {
                let args = self.args(ty);
                if args.iter().any(|arg| *arg != Ty::ANY) {
                    return false;
                }
            }
        }
        true
    }

    fn find_exact(&mut self, mirror: u32) -> Option<Rc<Sig>> {
        let (name, is_new) = self.reference_name(mirror)?;
        let site = self.enclosing(self.mirror(mirror).node)?;
        let left = self.left_type(mirror);
        let found = if is_new {
            let left = left?;
            if self.component(left).is_some() {
                return if self.is_reifiable(left) {
                    self.constructors(left).into_iter().next()
                } else {
                    None
                };
            }
            if self.is_raw(left) || !self.is_class_type(left) {
                return None;
            }
            self.accessible_constructors(left, site)
        } else {
            let searched = self.searched_type(mirror);
            let searched = self.member_source(searched);
            let found = self.accessible_methods(searched, &name, site);
            let site = self.declaration(site);
            self.most_specific_sigs(found, site)
        };
        let [candidate] = found.as_slice() else {
            return None;
        };
        let explicit = self.type_arguments(mirror);
        if self.has_varargs(candidate) || !candidate.vars.is_empty() && explicit.is_empty() {
            return None;
        }
        let mapping: Vec<(Ty, Ty)> = candidate
            .vars
            .iter()
            .map(|param| param.var)
            .zip(explicit)
            .collect();
        let candidate = self.subst_sig(candidate, &mapping);
        if left.is_some_and(|left| self.is_raw(left)) {
            let class = self.class_of(candidate.owner)?;
            let declared = self.declaration(class);
            let original = self.sig_of(declared, candidate.sym);
            let formals = self.formals(class);
            let types = original.params.iter().chain(original.thrown.iter());
            let mut types = types.chain([&original.ret]);
            if types.any(|ty| self.mentions(*ty, &formals)) {
                return None;
            }
        }
        let searched = self.searched_type(mirror);
        Some(self.adapt_get_class(&candidate, &mut |_| searched))
    }

    pub(super) fn has_varargs(&self, sig: &Sig) -> bool {
        self.method(sig.sym).flags & access::VARARGS != 0
    }

    fn accessible_methods(&mut self, ty: Ty, name: &str, site: ClassId) -> Vec<Rc<Sig>> {
        self.methods_where(ty, &mut |engine, method| {
            engine.method(method).name == name && engine.is_accessible(method, site)
        })
    }

    pub(super) fn adapt_get_class(
        &mut self,
        sig: &Rc<Sig>,
        receiver: &mut dyn FnMut(&mut Self) -> Ty,
    ) -> Rc<Sig> {
        if sig.owner != Ty::OBJECT || self.method(sig.sym).name != "getClass" {
            return Rc::clone(sig);
        }
        let Some(class) = self.find_class("java.lang.Class") else {
            return Rc::clone(sig);
        };
        let receiver = receiver(self);
        let bound = self.wildcard(true, receiver);
        Rc::new(Sig {
            ret: self.parameterise(class, &[bound]),
            adapted: None,
            ..(**sig).clone()
        })
    }

    fn reference_candidates(
        &mut self,
        reference: u32,
        as_instance: bool,
        target: &Rc<Sig>,
    ) -> Vec<Rc<Sig>> {
        if let Some(exact) = self.exact_method(reference) {
            return vec![exact];
        }
        let mut searched = self.searched_type(reference);
        let Some((name, is_new)) = self.reference_name(reference) else {
            return Vec::new();
        };
        let Some(site) = self.enclosing(self.mirror(reference).node) else {
            return Vec::new();
        };
        if is_new && self.component(searched).is_some() {
            return self.constructors(searched);
        }
        if is_new && self.is_class_type(searched) {
            return self.accessible_constructors(searched, site);
        }
        if as_instance
            && self.is_raw(searched)
            && let Some(class) = self.class_of(searched)
            && let Some(first) = target.params.first()
            && let Some(found) = self.as_super(*first, class)
            && self.is_parameterized(found)
        {
            searched = self.capture(found);
        }
        let searched = self.member_source(searched);
        self.accessible_methods(searched, &name, site)
    }

    pub(super) fn adapter(&mut self, reference: u32, target: &Rc<Sig>, as_instance: bool) -> u32 {
        let node = self.mirror(reference).node;
        let shape = Shape::Adapter {
            reference,
            as_instance,
            target: Rc::clone(target),
        };
        self.add_mirror(shape, node, Some(reference), false)
    }

    pub(super) fn converts_invoking(&mut self, from: Ty, to: Ty, boxes: bool) -> Conversion {
        if from == to {
            return Conversion::Subtyping;
        }
        if !boxes || from.is_primitive() == to.is_primitive() {
            return self.convert(from, to);
        }
        if from.is_primitive() {
            return self.convert(from.boxed(), to);
        }
        if from == Ty::NULL {
            return Conversion::Never;
        }
        let found = self.convert(from, to.boxed());
        if found.somehow() {
            return found;
        }
        self.convert(from.unboxed(), to)
    }

    pub(super) const fn require(condition: bool) -> Attempt<()> {
        if condition { Ok(()) } else { Err(Mismatch) }
    }
}

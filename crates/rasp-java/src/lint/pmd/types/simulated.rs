use super::expr::{Context, ContextKind};
use super::infer::Simulation;
use super::mirror::Shape;
use super::model::{ClassId, Engine, Ty};
use crate::ast::{Data, Id};

impl Engine<'_, '_> {
    pub(super) fn receiver_class(
        &mut self,
        enclosing: ClassId,
        declaring: ClassId,
    ) -> Option<ClassId> {
        let mut current = Some(self.declaration(enclosing));
        while let Some(ty) = current {
            if self.as_super(ty, declaring).is_some() {
                return self.class_of(ty);
            }
            current = self.class_shape(ty)?.outer;
        }
        None
    }

    pub(super) fn accepts_reference(&mut self, lambda: Id, call: Id) -> bool {
        let context = self.context_of(lambda, false, false);
        if matches!(context, Context::Missing) {
            return false;
        }
        let top = self.topmost_context(lambda);
        let Some(simulated) = self.simulation(lambda, call) else {
            return false;
        };
        let marks = self.marks();
        let found = match top {
            Context::Argument { call: outer, .. } => {
                let (expected, target) = self.outer_target(outer);
                self.inference.simulated = Some(simulated);
                self.succeeds_in_call(outer, call, expected, target)
            }
            _ => {
                let expected = self.target_of(context);
                self.inference.simulated = Some(simulated);
                let mirror = self.mirror_of(lambda, None, false);
                self.infer_functional(mirror, expected);
                self.has_succeeded(mirror)
            }
        };
        self.inference.simulated = None;
        self.release(marks);
        found
    }

    pub(super) fn accepts_diamond(&mut self, creation: Id) -> bool {
        if matches!(self.context_of(creation, false, false), Context::Missing) {
            return false;
        }
        let outer = match self.topmost_context(creation) {
            Context::Argument { call, .. } => call,
            _ => creation,
        };
        let (expected, target) = self.outer_target(outer);
        let branching = self.branching(creation).filter(|_| outer != creation);
        let marks = self.marks();
        self.inference.simulated = Some(Simulation {
            node: branching.unwrap_or(creation),
            name: String::new(),
            searched: Ty::UNKNOWN,
            left: None,
        });
        let found = self.succeeds_in_call(outer, creation, expected, target);
        self.inference.simulated = None;
        self.release(marks);
        found
    }

    fn branching(&mut self, node: Id) -> Option<Id> {
        let (parent, child) = self.outer(node)?;
        let is_yielded = matches!(self.file.data(parent), Data::Yield { .. });
        (is_yielded || self.cascade(parent, child, false).is_some()).then_some(parent)
    }

    fn simulation(&mut self, lambda: Id, call: Id) -> Option<Simulation> {
        let method = self.call_of(call).sig;
        let (Data::MethodInvocation { select, args, .. }, Data::Lambda { params, .. }) =
            (self.file.data(call), self.file.data(lambda))
        else {
            return None;
        };
        let (Data::Identifier { name } | Data::MemberSelect { name, .. }) = self.file.data(*select)
        else {
            return None;
        };
        let has_receiver = args.len() != params.len();
        let (searched, is_type) = match self.qualifier(call) {
            None => (method.owner, self.is_static(method.sym)),
            Some(expr) => match self.named_type(expr) {
                Some(ty) => (ty, true),
                None => (self.typed(expr, 0), false),
            },
        };
        Some(Simulation {
            node: lambda,
            name: (*name).to_owned(),
            searched,
            left: (has_receiver || is_type).then_some(searched),
        })
    }

    fn topmost_context(&mut self, node: Id) -> Context {
        let mut top = self.context_of(node, false, true);
        while let Context::Argument { call, .. } = top
            && !self.is_constant_creation(call)
        {
            match self.context_of(call, false, true) {
                Context::Missing => break,
                wider => top = wider,
            }
        }
        top
    }

    fn target_of(&mut self, context: Context) -> Option<Ty> {
        match context {
            Context::Missing => None,
            Context::Regular(_, ty) => Some(ty),
            Context::Argument { call, arg } => self.formal_of(call, arg),
        }
    }

    fn outer_target(&mut self, outer: Id) -> (Option<Ty>, Option<(Ty, bool)>) {
        if self.explicit_target(outer).is_some() || self.is_constant_creation(outer) {
            return (None, None);
        }
        let context = self.context_of(outer, false, false);
        let expected = match context {
            Context::Argument { .. } => self.target_of(context),
            _ => Self::poly_target(context, false),
        };
        let is_cast = matches!(context, Context::Regular(ContextKind::Cast, _));
        let target = self.target_of(context);
        (expected, target.map(|target| (target, is_cast)))
    }

    fn succeeds_in_call(
        &mut self,
        outer: Id,
        call: Id,
        expected: Option<Ty>,
        target: Option<(Ty, bool)>,
    ) -> bool {
        let mirror = self.mirror_of(outer, None, false);
        let site = self.new_site(mirror, expected, None, None, false);
        self.infer_invocation(site);
        if !self.means_the_same(mirror, call) {
            return false;
        }
        let Some(found) = self.mirror(mirror).inferred else {
            return false;
        };
        match target {
            None => true,
            Some((target, true)) => self.converts_in_cast(found, target),
            Some((target, false)) => self.converts_boxing(found, target),
        }
    }

    fn has_succeeded(&self, mirror: u32) -> bool {
        let call = &self.mirror(mirror).call;
        call.as_ref().is_some_and(|call| !call.is_failed)
    }

    fn means_the_same(&mut self, mirror: u32, call: Id) -> bool {
        let mut pending = vec![mirror];
        while let Some(next) = pending.pop() {
            let current = self.mirror(next);
            let node = current.node;
            let is_same = match current.shape {
                Shape::Plain => {
                    let before = self.typed(node, 0);
                    self.standalone_type(next)
                        .is_some_and(|ty| self.same(before, ty))
                }
                Shape::Conditional | Shape::Switch => {
                    pending.extend(self.parts(next).iter());
                    true
                }
                Shape::Lambda => self.has_same_params(next),
                Shape::Reference => {
                    let is_simulated = matches!(self.file.data(node), Data::Lambda { .. });
                    self.has_same_call(next, if is_simulated { call } else { node })
                }
                Shape::Formal(_) | Shape::Adapter { .. } => false,
                Shape::Method | Shape::New | Shape::Explicit | Shape::Constant => {
                    pending.extend(self.arguments(next).iter());
                    self.is_same_invocation(next)
                }
            };
            if !is_same {
                return false;
            }
        }
        true
    }

    fn has_same_params(&mut self, mirror: u32) -> bool {
        let Some(function) = self.mirror(mirror).function.clone() else {
            return false;
        };
        let params = self.lambda_params(self.mirror(mirror).node);
        function.params.len() <= params.len()
            && function.params.iter().zip(params).all(|(ty, param)| {
                let before = self.variable_type(*param);
                self.same(*ty, before)
            })
    }

    fn has_same_call(&mut self, mirror: u32, node: Id) -> bool {
        let Some(found) = self.mirror(mirror).call.clone() else {
            return false;
        };
        let before = self.call_of(node);
        let is_simulated = self.mirror(mirror).node != node;
        !(is_simulated && found.is_failed) && self.is_same_sig(&before.sig, &found.sig)
    }

    fn is_same_invocation(&mut self, mirror: u32) -> bool {
        let node = self.mirror(mirror).node;
        let (Some(found), Some(ty)) = (
            self.mirror(mirror).call.clone(),
            self.mirror(mirror).inferred,
        ) else {
            return false;
        };
        if found.is_failed || self.call_of(node).sig.sym != found.sig.sym {
            return false;
        }
        if let Data::NewClass {
            ty: written, body, ..
        } = self.file.data(node)
        {
            if self.is_constant_creation(node) {
                return true;
            }
            if body.is_some() {
                let written = self.type_of_node(*written);
                return self.same(written, ty);
            }
        }
        if let Some((parent, _)) = self.outer(node)
            && matches!(self.file.data(parent), Data::Variable(_))
            && self.is_inferred(parent)
        {
            let before = self.variable_type(parent);
            return self.same(ty, before);
        }
        true
    }
}

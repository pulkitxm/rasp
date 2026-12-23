use std::rc::Rc;

use super::infer::{Attempt, Mismatch};
use super::mirror::{Shape, Species, species};
use super::model::{ClassId, Engine, MethodId, Param, Sig, Ty, next};
use super::ops::Conversion;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Phase {
    level: u8,
    invocation: bool,
}

impl Phase {
    const STRICT: Self = Self::test(0);
    const LOOSE: Self = Self::test(1);
    const VARARGS: Self = Self::test(2);
    const INVOKE_LOOSE: Self = Self {
        level: 1,
        invocation: true,
    };

    const fn test(level: u8) -> Self {
        Self {
            level,
            invocation: false,
        }
    }

    const fn invoking(self) -> Self {
        Self {
            level: self.level,
            invocation: true,
        }
    }

    const fn spreads(self) -> bool {
        self.level == 2
    }

    const fn boxes(self) -> bool {
        self.invocation || self.level > 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Found,
    Missing,
    Failed,
}

#[expect(
    clippy::partial_pub_fields,
    reason = "the private fields keep their invariants"
)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is an independent setting or fact"
)]
#[derive(Debug, Clone)]
pub(super) struct Call {
    pub sig: Rc<Sig>,
    pub is_failed: bool,
    pub is_unchecked: bool,
    pub had_choice: bool,
    phase: Phase,
    can_skip: bool,
    outcome: Outcome,
}

impl Call {
    pub(super) const fn is_varargs(&self) -> bool {
        self.phase.spreads()
    }

    pub(super) fn is_missing(&self) -> bool {
        self.outcome == Outcome::Missing
    }

    pub(super) fn with(self, sig: Rc<Sig>) -> Self {
        Self {
            sig,
            outcome: Outcome::Found,
            ..self
        }
    }
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is an independent setting or fact"
)]
#[derive(Debug, Clone)]
pub(super) struct Site {
    mirror: u32,
    expected: Option<Ty>,
    outer: Option<u32>,
    context: u32,
    is_invoking: bool,
    can_skip: bool,
    is_unchecked: bool,
    is_comparison: bool,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Checker {
    context: u32,
    phase: Phase,
    first: Phase,
    result: Phase,
    site: Option<u32>,
}

#[derive(Debug, Clone)]
pub(super) enum Listener {
    Check {
        from: Ty,
        to: Ty,
        phase: Phase,
        site: Option<u32>,
    },
    Invoked {
        mirror: u32,
        call: Call,
    },
    Untargeted {
        mirror: u32,
        target: Ty,
    },
    Inexact {
        checker: Checker,
        mirror: u32,
        target: Ty,
        function: Rc<Sig>,
    },
    Referenced {
        mirror: u32,
        target: Ty,
        function: Rc<Sig>,
        call: Call,
    },
    Typed {
        mirror: u32,
        target: Ty,
        function: Rc<Sig>,
    },
    Body {
        checker: Checker,
        mirror: u32,
        target: Ty,
        function: Rc<Sig>,
    },
}

type Pairs = Vec<(Ty, Ty)>;

fn mapping(from: &[Param], to: &[Param]) -> Pairs {
    let pairs = from.iter().zip(to);
    pairs.map(|(from, to)| (from.var, to.var)).collect()
}

impl Engine<'_, '_> {
    fn site(&self, site: u32) -> &Site {
        &self.inference.sites[site as usize]
    }

    fn site_mut(&mut self, site: u32) -> &mut Site {
        &mut self.inference.sites[site as usize]
    }

    pub(super) fn new_site(
        &mut self,
        mirror: u32,
        expected: Option<Ty>,
        outer: Option<u32>,
        context: Option<u32>,
        is_comparison: bool,
    ) -> u32 {
        let context = context.unwrap_or_else(|| self.empty_context());
        let id = next(self.inference.sites.len());
        self.inference.sites.push(Site {
            mirror,
            expected,
            outer,
            context,
            is_invoking: false,
            can_skip: true,
            is_unchecked: false,
            is_comparison,
        });
        id
    }

    fn may_skip(&mut self, site: Option<u32>, can_skip: bool) {
        if let Some(site) = site {
            self.site_mut(site).can_skip &= can_skip;
        }
    }

    fn is_final(&self, site: u32) -> bool {
        let mut site = Some(site);
        while let Some(current) = site {
            let current = self.site(current);
            if !current.is_invoking {
                return false;
            }
            site = current.outer;
        }
        true
    }

    fn mutates(&self, site: Option<u32>) -> bool {
        !site.is_some_and(|site| self.site(site).is_comparison)
    }

    pub(super) fn missing_call(&self) -> Call {
        Call {
            sig: Rc::clone(&self.unresolved),
            is_failed: true,
            is_unchecked: false,
            had_choice: false,
            phase: Phase::STRICT,
            can_skip: true,
            outcome: Outcome::Missing,
        }
    }

    fn failed_call(&self) -> Call {
        Call {
            outcome: Outcome::Failed,
            ..self.missing_call()
        }
    }

    const fn reference_call(sig: Rc<Sig>) -> Call {
        Call {
            sig,
            is_failed: false,
            is_unchecked: false,
            had_choice: false,
            phase: Phase::INVOKE_LOOSE,
            can_skip: false,
            outcome: Outcome::Found,
        }
    }

    #[expect(
        clippy::let_underscore_must_use,
        reason = "only the effect of the call matters here"
    )]
    pub(super) fn infer_functional(&mut self, mirror: u32, expected: Option<Ty>) {
        let found = expected.map_or(Err(Mismatch), |expected| {
            let context = self.empty_context();
            self.bound_or_defer(None, context, Phase::INVOKE_LOOSE, mirror, expected)
        });
        if found.is_err() {
            let _ = self.fail_functional(mirror, expected);
        }
    }

    pub(super) fn infer_invocation(&mut self, site: u32) {
        let mirror = self.site(site).mirror;
        let call = self.invocation_or_fallback(site);
        let ty = if call.is_missing() {
            self.unresolved_type(mirror).unwrap_or(Ty::UNKNOWN)
        } else {
            call.sig.ret
        };
        self.set_call(mirror, call);
        self.set_inferred(mirror, Some(ty));
    }

    fn invocation_or_fallback(&mut self, site: u32) -> Call {
        let call = self.compile_time_call(site);
        if call.is_missing() {
            return call;
        }
        let invoked = self.instantiate(site, &call);
        if invoked.outcome != Outcome::Failed {
            return invoked;
        }
        let sig = Self::adapted(&call.sig);
        let errors: Pairs = sig
            .vars
            .iter()
            .map(|param| (param.var, Ty::ERROR))
            .collect();
        let fallback = self.subst_sig(&sig, &errors);
        let mirror = self.site(site).mirror;
        self.ground_tree(mirror);
        Call {
            is_failed: true,
            ..call.with(fallback)
        }
    }

    fn invocation_or_failure(&mut self, site: u32) -> Call {
        let call = self.compile_time_call(site);
        if call.is_missing() {
            return call;
        }
        self.instantiate(site, &call)
    }

    pub(super) fn compile_time_call(&mut self, site: u32) -> Call {
        let mirror = self.site(site).mirror;
        if let Some(call) = &self.mirror(mirror).call {
            return call.clone();
        }
        let call = self.select(site);
        self.set_call(mirror, call.clone());
        call
    }

    fn select(&mut self, site: u32) -> Call {
        let mirror = self.site(site).mirror;
        let mut candidates = self.candidates(mirror);
        candidates.retain(|sig| self.is_applicable_by_shape(sig, mirror));
        for phase in [Phase::STRICT, Phase::LOOSE, Phase::VARARGS] {
            let mut kept: Vec<Call> = Vec::new();
            let mut had_choice = false;
            for sig in &candidates {
                let current = self.site_mut(site);
                current.can_skip = true;
                current.is_unchecked = false;
                current.is_invoking = false;
                let call = self.try_candidate(site, phase, sig);
                if !call.is_failed {
                    had_choice |= self.add_specific(site, phase, &mut kept, call);
                }
            }
            let is_ambiguous = kept.len() > 1;
            let Some(best) = kept.into_iter().next() else {
                continue;
            };
            let sig = self.adapt_get_class(&best.sig, &mut |engine| {
                let receiver = engine.receiver_type(mirror).unwrap_or(Ty::OBJECT);
                engine.erasure(receiver)
            });
            return Call {
                had_choice,
                is_failed: is_ambiguous,
                ..best.with(sig)
            };
        }
        self.missing_call()
    }

    fn instantiate(&mut self, site: u32, call: &Call) -> Call {
        let current = self.site_mut(site);
        current.can_skip = call.can_skip;
        current.is_unchecked = call.is_unchecked;
        current.is_invoking = true;
        if call.can_skip {
            let mirror = current.mirror;
            self.set_inferred(mirror, Some(call.sig.ret));
            return call.clone();
        }
        let sig = Self::adapted(&call.sig);
        self.try_candidate(site, call.phase.invoking(), &sig)
    }

    fn try_candidate(&mut self, site: u32, phase: Phase, sig: &Rc<Sig>) -> Call {
        let mirror = self.site(site).mirror;
        let found = if self.count_step().is_err() {
            Err(Mismatch)
        } else if self.is_constructor(mirror) {
            self.instantiate_constructor(sig, site, phase)
        } else {
            self.instantiate_method(sig, site, phase)
        };
        let Ok(sig) = found else {
            return self.failed_call();
        };
        let site = self.site(site);
        Call {
            sig,
            is_failed: false,
            is_unchecked: site.is_unchecked,
            had_choice: false,
            phase,
            can_skip: site.can_skip,
            outcome: Outcome::Found,
        }
    }

    fn instantiate_constructor(
        &mut self,
        sig: &Rc<Sig>,
        site: u32,
        phase: Phase,
    ) -> Attempt<Rc<Sig>> {
        let mirror = self.site(site).mirror;
        let node = self.mirror(mirror).node;
        let created = self.new_type(mirror);
        Self::require(self.is_class_type(created))?;
        let is_diamond = self.is_diamond(node);
        let is_anonymous = self.anonymous_body(node).is_some();
        if !(is_diamond || is_anonymous || self.is_parameterized(created)) {
            return self.instantiate_method(sig, site, phase);
        }
        let mut adapted = Sig {
            ret: created,
            adapted: None,
            ..(**sig).clone()
        };
        let own = self.method_vars(sig.sym).len();
        if is_diamond
            && sig.vars.len() <= own
            && let Some(class) = self.class_of(created)
        {
            let mut vars = sig.vars.to_vec();
            vars.extend(self.class_params(class));
            adapted.vars = vars.into();
        }
        self.may_skip(Some(site), false);
        let result = self.instantiate_method(&Rc::new(adapted), site, phase)?;
        let owner = if self.is_interface_type(result.ret) || !self.is_class_type(result.ret) {
            result.owner
        } else {
            result.ret
        };
        let vars = Rc::clone(&self.sig_of(owner, sig.sym).vars);
        Ok(Rc::new(Sig {
            owner,
            vars,
            adapted: Some(Self::adapted(&result)),
            ..(*result).clone()
        }))
    }

    fn instantiate_method(&mut self, sig: &Rc<Sig>, site: u32, phase: Phase) -> Attempt<Rc<Sig>> {
        Self::require(!phase.spreads() || self.has_varargs(sig))?;
        if sig.vars.is_empty() {
            let context = self.empty_context();
            self.check_arguments(context, sig, site, phase)?;
            return Ok(Rc::clone(sig));
        }
        let explicit = self.type_arguments(self.site(site).mirror);
        if !explicit.is_empty() {
            Self::require(sig.vars.len() == explicit.len())?;
            let types = explicit.iter().copied();
            let subst: Pairs = sig.vars.iter().map(|param| param.var).zip(types).collect();
            for (param, explicit) in sig.vars.iter().zip(&explicit) {
                let bound = self.subst(param.bound, &subst);
                Self::require(self.convert(*explicit, bound).somehow())?;
            }
            let sig = self.subst_sig(sig, &subst);
            let context = self.empty_context();
            self.check_arguments(context, &sig, site, phase)?;
            return Ok(sig);
        }
        let outer = self.site(site).context;
        let can_skip = !self.is_context_dependent(sig) && self.is_ground(outer, sig.ret);
        self.may_skip(Some(site), can_skip);
        self.instantiate_generic(sig, site, phase)
    }

    fn instantiate_generic(&mut self, sig: &Rc<Sig>, site: u32, phase: Phase) -> Attempt<Rc<Sig>> {
        let context = self.new_context(&sig.vars, true);
        let found = self.resolve_generic(sig, site, phase, context);
        if phase.invocation || self.site(site).can_skip {
            self.call_listeners(context);
        }
        found
    }

    fn resolve_generic(
        &mut self,
        sig: &Rc<Sig>,
        site: u32,
        phase: Phase,
        context: u32,
    ) -> Attempt<Rc<Sig>> {
        let mut sig = Rc::clone(sig);
        if phase.invocation {
            let ret = self.check_return(context, &sig, site)?;
            sig = Rc::new(Sig {
                ret,
                adapted: Some(Self::adapted(&sig)),
                ..(*sig).clone()
            });
        }
        self.check_arguments(context, &sig, site, phase)?;
        self.incorporate(context)?;
        if !phase.invocation && !self.site(site).can_skip {
            let copy = self.copy_context(context);
            _ = self.solve(copy, false)?;
            if self.context(copy).unchecked {
                self.site_mut(site).is_unchecked = true;
            }
            return Ok(self.opened_sig(context, &sig));
        }
        if phase.invocation && self.propagates(sig.ret, site, context) {
            let outer = self.site(site).context;
            self.move_context(context, outer);
            return Ok(self.opened_sig(context, &sig));
        }
        _ = self.solve(context, false)?;
        let solved = self.opened_sig(context, &sig);
        Ok(self.final_sig(&solved))
    }

    #[expect(
        clippy::nonminimal_bool,
        reason = "the written form follows the rule it checks"
    )]
    fn propagates(&mut self, result: Ty, site: u32, context: u32) -> bool {
        let Site {
            context: outer,
            expected,
            ..
        } = *self.site(site);
        !self.is_empty_context(outer)
            && !self.is_ground(context, result)
            && !(self.is_infer(result) && self.is_eager(result, expected, context))
    }

    fn check_return(&mut self, context: u32, sig: &Rc<Sig>, site: u32) -> Attempt<Ty> {
        let Site {
            context: outer,
            expected,
            is_unchecked,
            ..
        } = *self.site(site);
        let mut result = sig.ret;
        if is_unchecked {
            result = self.erasure(result);
        }
        result = self.opened(context, result);
        if !self.is_ground(context, result)
            && !self.is_empty_context(outer)
            && self.is_class_type(result)
        {
            result = self.capture(result);
            for arg in self.args(result).iter() {
                if self.captured(*arg).is_some() {
                    self.add_captured(context, *arg);
                }
            }
            result = self.opened(context, result);
        }
        let mut wanted = expected.unwrap_or(Ty::OBJECT);
        if self.is_infer(result) {
            if self.is_eager(result, Some(wanted), context) {
                self.solve_one(context, result)?;
                self.call_listeners(context);
                let solution = self.solution(result).ok_or(Mismatch)?;
                if self.converts_invoking(solution, wanted, true).never() {
                    wanted = Ty::OBJECT;
                }
            } else {
                wanted = wanted.boxed();
            }
        }
        let wanted = self.opened(outer, wanted);
        Self::require(self.converts_invoking(result, wanted, true).somehow())?;
        Ok(result)
    }

    fn is_eager(&mut self, var: Ty, target: Option<Ty>, context: u32) -> bool {
        use super::infer::BoundKind::{Eq, Lower, Upper};
        let Some(target) = target else {
            return false;
        };
        let mut bounds = self.bounds(var, Eq);
        let lower = self.bounds(var, Lower);
        bounds.extend(&lower);
        if target.is_primitive() {
            bounds.extend(self.bounds(var, Upper));
            return bounds.iter().any(|bound| bound.unboxed() != *bound);
        }
        if !self.is_wild_parameterized(target) {
            if bounds
                .iter()
                .any(|bound| self.is_wild_parameterized(*bound))
            {
                return true;
            }
            for (at, first) in lower.iter().enumerate() {
                for second in lower.iter().skip(at + 1) {
                    if self.is_ground(context, *first)
                        && self.is_ground(context, *second)
                        && self.differ_in_common(*first, *second)
                    {
                        return true;
                    }
                }
            }
        }
        let Some(class) = self
            .class_of(target)
            .filter(|_| self.is_parameterized(target))
        else {
            return false;
        };
        bounds.iter().any(|bound| {
            let found = self.as_super(*bound, class);
            found.is_some_and(|found| self.is_raw(found))
        })
    }

    fn differ_in_common(&mut self, t: Ty, s: Ty) -> bool {
        let common = self.lub(&[t, s]);
        if common == Ty::NULL || common == Ty::OBJECT || t == Ty::NULL || s == Ty::NULL {
            return false;
        }
        let parts = match self.shape(common) {
            super::model::Shape::Inter { parts, .. } => parts.to_vec(),
            _ => vec![common],
        };
        parts.iter().any(|part| {
            let Some(class) = self
                .class_of(*part)
                .filter(|_| self.is_parameterized(*part))
            else {
                return false;
            };
            match (self.as_super(t, class), self.as_super(s, class)) {
                (Some(t), Some(s)) => !self.same(t, s),
                _ => false,
            }
        })
    }

    #[expect(
        clippy::nonminimal_bool,
        reason = "the written form follows the rule it checks"
    )]
    fn check_arguments(
        &mut self,
        context: u32,
        sig: &Rc<Sig>,
        site: u32,
        phase: Phase,
    ) -> Attempt<()> {
        let mirror = self.site(site).mirror;
        let args = self.arguments(mirror);
        let spreads = phase.spreads() && self.has_varargs(sig);
        Self::require(phase.spreads() || sig.params.len() == args.len())?;
        for (at, arg) in args.iter().enumerate() {
            let formal = self.formal(sig, at, spreads).ok_or(Mismatch)?;
            if !phase.invocation && !self.is_pertinent(*arg, sig, formal, mirror) {
                self.may_skip(Some(site), false);
                continue;
            }
            let last = at + 1 >= sig.params.len();
            let ty = self.standalone_type(*arg);
            let formal = self.opened(context, formal);
            if !phase.boxes()
                && !(spreads && last)
                && let Some(ty) = ty
                && ty != Ty::UNKNOWN
            {
                Self::require(ty.is_primitive() == formal.is_primitive())?;
            }
            self.bound_or_defer(Some(site), context, phase, *arg, formal)?;
        }
        Self::require(!spreads || args.len() + 1 >= sig.params.len())
    }

    pub(super) fn formal(&self, sig: &Sig, at: usize, spreads: bool) -> Option<Ty> {
        if spreads && at + 1 >= sig.params.len() {
            let last = *sig.params.last()?;
            return Some(self.component(last).unwrap_or(last));
        }
        sig.params.get(at).copied()
    }

    fn bound_or_defer(
        &mut self,
        site: Option<u32>,
        context: u32,
        phase: Phase,
        arg: u32,
        formal: Ty,
    ) -> Attempt<()> {
        let checker = Checker {
            context,
            phase,
            first: phase,
            result: if phase.boxes() { phase } else { Phase::LOOSE },
            site,
        };
        let fits = self.is_compatible(checker, formal, arg)?;
        Self::require(fits)
    }

    fn check(
        &mut self,
        context: u32,
        from: Ty,
        to: Ty,
        phase: Phase,
        site: Option<u32>,
    ) -> Attempt<()> {
        let types = [to, from];
        let free = self.free_in(context, &types);
        if !free.is_empty() {
            let listener = Listener::Check {
                from,
                to,
                phase,
                site,
            };
            self.listen_free(context, free, listener)?;
        }
        let (from, to) = (self.ground(from), self.ground(to));
        match self.converts_invoking(from, to, phase.boxes()) {
            Conversion::Never => Err(Mismatch),
            Conversion::Unchecked => {
                match site {
                    Some(site) => self.site_mut(site).is_unchecked = true,
                    None => self.context_mut(context).unchecked = true,
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    pub(super) fn notify(&mut self, context: u32, listener: Listener) -> Attempt<()> {
        match listener {
            Listener::Check {
                from,
                to,
                phase,
                site,
            } => self.check(context, from, to, phase, site),
            Listener::Invoked { mirror, call } => {
                let sig = self.ground_sig(&call.sig);
                self.set_inferred(mirror, Some(sig.ret));
                self.set_call(mirror, call.with(sig));
                Ok(())
            }
            Listener::Untargeted { mirror, target } => {
                let target = self.ground(target);
                self.fail_functional(mirror, Some(target))
            }
            Listener::Inexact {
                checker,
                mirror,
                target,
                function,
            } => {
                let target = self.ground(target);
                let function = self.ground_sig(&function);
                self.solve_inexact(checker, mirror, target, &function)
            }
            Listener::Referenced {
                mirror,
                target,
                function,
                call,
            } => {
                self.settle_function(mirror, target, &function);
                let sig = self.ground_sig(&call.sig);
                self.set_call(mirror, call.with(sig));
                Ok(())
            }
            Listener::Typed {
                mirror,
                target,
                function,
            } => {
                self.settle_function(mirror, target, &function);
                Ok(())
            }
            Listener::Body {
                checker,
                mirror,
                target,
                function,
            } => {
                let ground = self.ground_sig(&function);
                if self.mutates(checker.site) {
                    self.settle_function(mirror, target, &function);
                    self.update_params(mirror, &ground.params);
                }
                let checker = Checker {
                    context,
                    first: checker.result,
                    ..checker
                };
                for result in self.results(mirror) {
                    if !self.is_compatible(checker, ground.ret, result)? {
                        break;
                    }
                }
                Ok(())
            }
        }
    }

    fn settle_function(&mut self, mirror: u32, target: Ty, function: &Rc<Sig>) {
        let target = self.ground(target);
        let ground = self.ground_sig(function);
        let owner = self.ground(function.owner);
        self.set_inferred(mirror, Some(target));
        let function = Sig {
            owner,
            ..(*ground).clone()
        };
        self.set_function(mirror, Some(Rc::new(function)));
    }

    fn is_compatible(&mut self, checker: Checker, target: Ty, arg: u32) -> Attempt<bool> {
        let Checker { context, site, .. } = checker;
        let standalone = self.standalone_type(arg);
        if let Some(ty) = standalone {
            if self.mutates(site) {
                self.set_inferred(arg, Some(ty));
                if matches!(self.mirror(arg).shape, Shape::New) {
                    let call = self.standalone_call(arg);
                    self.set_call(arg, call);
                }
            }
            self.check(context, ty, target, checker.first, site)?;
            if matches!(self.mirror(arg).shape, Shape::Plain | Shape::Formal(_)) {
                return Ok(true);
            }
        }
        if self.is_functional(arg) {
            let Some(function) = self.functional_target(checker, target, arg)? else {
                return Ok(true);
            };
            if matches!(self.mirror(arg).shape, Shape::Reference) {
                return self.is_reference_compatible(checker, function, arg);
            }
            let fits = self.is_lambda_compatible(checker, function, arg);
            if fits.is_err() {
                if self.mutates(site) {
                    self.set_inferred(arg, None);
                    self.set_function(arg, None);
                }
                self.may_skip(site, false);
            }
            return fits;
        }
        if self.is_branching(arg) {
            for part in self.parts(arg).iter() {
                let own = if standalone.is_some() {
                    self.standalone_type(*part)
                } else {
                    None
                };
                if !self.is_compatible(checker, own.unwrap_or(target), *part)? {
                    return Ok(false);
                }
            }
            return Ok(true);
        }
        self.is_invocation_compatible(checker, target, arg, standalone.is_some())
    }

    fn is_invocation_compatible(
        &mut self,
        checker: Checker,
        target: Ty,
        arg: u32,
        is_standalone: bool,
    ) -> Attempt<bool> {
        let Checker { context, site, .. } = checker;
        let mutates = self.mutates(site);
        let nested = self.new_site(arg, Some(target), site, Some(context), !mutates);
        let call = self.invocation_or_failure(nested);
        let mut actual = call.sig.ret;
        match call.outcome {
            Outcome::Failed => return Err(Mismatch),
            Outcome::Missing => {
                let fallback = self.unresolved_type(arg);
                actual = fallback.unwrap_or(actual);
                if mutates {
                    self.set_inferred(arg, fallback);
                    let missing = self.missing_call();
                    self.set_call(arg, missing);
                }
            }
            Outcome::Found => {}
        }
        let can_skip = self.site(nested).can_skip;
        self.may_skip(site, can_skip);
        if !is_standalone {
            self.check(context, actual, target, checker.first, site)?;
        }
        if !call.is_failed && mutates {
            let free = self.free_in_sig(context, &call.sig);
            self.listen_free(context, free, Listener::Invoked { mirror: arg, call })?;
        }
        Ok(true)
    }

    #[expect(
        clippy::useless_let_if_seq,
        reason = "the statements read in the order they apply"
    )]
    fn functional_target(&mut self, checker: Checker, target: Ty, arg: u32) -> Attempt<Option<Ty>> {
        let mut found = Some(target);
        if self.is_infer(target)
            && let Some(site) = checker.site
        {
            if !self.is_final(site) {
                return Ok(None);
            }
            found = self.soft_solution(target, 0);
        }
        let class = found.and_then(|ty| self.as_class_type(ty));
        let unresolved = class.unwrap_or(target);
        if self.is_unresolved_type(unresolved) {
            self.handle_untargeted(checker, arg, unresolved)?;
            return Ok(None);
        }
        class.ok_or(Mismatch).map(Some)
    }

    fn handle_untargeted(&mut self, checker: Checker, arg: u32, target: Ty) -> Attempt<()> {
        let Checker { context, site, .. } = checker;
        if matches!(self.mirror(arg).shape, Shape::Lambda) {
            let types = self.explicit_params(arg);
            let types = types.unwrap_or_else(|| vec![Ty::UNKNOWN; self.param_count(arg)]);
            self.update_params(arg, &types);
            self.check(context, Ty::UNKNOWN, target, checker.first, site)?;
        }
        if self.mutates(site) {
            let listener = Listener::Untargeted {
                mirror: arg,
                target,
            };
            self.listen(context, &[target], listener)?;
        }
        Ok(())
    }

    fn soft_solution(&mut self, ty: Ty, depth: u32) -> Option<Ty> {
        use super::infer::BoundKind::{Eq, Lower, Upper};
        if !self.is_infer(ty) {
            return Some(ty);
        }
        if let [only] = *self.bounds(ty, Eq) {
            return Some(only);
        }
        let lower = self.bounds(ty, Lower);
        let found = if lower.is_empty() {
            let upper = self.bounds(ty, Upper);
            if upper.is_empty() {
                return None;
            }
            self.glb(&upper)?
        } else {
            self.lub(&lower)
        };
        if found == ty || depth > 20 {
            return None;
        }
        self.soft_solution(found, depth + 1)
    }

    fn is_reference_compatible(&mut self, checker: Checker, target: Ty, arg: u32) -> Attempt<bool> {
        let Checker { context, site, .. } = checker;
        let target = self.non_wildcard(target).ok_or(Mismatch)?;
        let function = self.functional_method(target).ok_or(Mismatch)?;
        if let Some(exact) = self.exact_method(arg) {
            return self.is_exact_compatible(checker, target, &function, arg, &exact);
        }
        let searched = self.searched_type(arg);
        if self.is_unresolved_type(searched) {
            self.check(context, Ty::UNKNOWN, function.ret, checker.first, site)?;
            let missing = self.missing_call();
            self.complete_reference(checker, arg, target, &function, missing)?;
            return Ok(true);
        }
        let inputs = self.free_in(context, &function.params);
        let outputs = self.free_in(context, &[function.ret]);
        self.depend(context, &outputs, &inputs);
        let listener = Listener::Inexact {
            checker,
            mirror: arg,
            target,
            function,
        };
        self.listen_free(context, inputs, listener)?;
        Ok(true)
    }

    fn is_exact_compatible(
        &mut self,
        checker: Checker,
        target: Ty,
        function: &Rc<Sig>,
        arg: u32,
        exact: &Rc<Sig>,
    ) -> Attempt<bool> {
        let Checker { context, site, .. } = checker;
        let given: &[Ty] = &function.params;
        let mut given = given;
        if given.len() == exact.params.len() + 1 {
            let Some(left) = self.left_type(arg) else {
                return Ok(false);
            };
            let Some((receiver, rest)) = given.split_first() else {
                return Ok(false);
            };
            Self::require(!receiver.is_primitive())?;
            self.check(context, *receiver, left, checker.first, site)?;
            given = rest;
        }
        Self::require(given.len() == exact.params.len())?;
        for (from, to) in given.iter().zip(exact.params.iter()) {
            self.check(context, *from, *to, checker.first, site)?;
        }
        if function.ret != Ty::VOID {
            if exact.ret == Ty::VOID {
                return Ok(false);
            }
            let result = self.capture(exact.ret);
            self.check(context, result, function.ret, checker.result, site)?;
        }
        let call = Self::reference_call(Rc::clone(exact));
        let checker = Checker {
            phase: Phase::INVOKE_LOOSE,
            ..checker
        };
        self.complete_reference(checker, arg, target, function, call)?;
        Ok(true)
    }

    fn complete_reference(
        &mut self,
        checker: Checker,
        arg: u32,
        target: Ty,
        function: &Rc<Sig>,
        call: Call,
    ) -> Attempt<()> {
        if !checker.phase.invocation || !self.mutates(checker.site) {
            return Ok(());
        }
        let listener = Listener::Referenced {
            mirror: arg,
            target,
            function: Rc::clone(function),
            call,
        };
        self.listen(checker.context, &[target], listener)
    }

    fn solve_inexact(
        &mut self,
        checker: Checker,
        arg: u32,
        target: Ty,
        function: &Rc<Sig>,
    ) -> Attempt<()> {
        let call = self.inexact_call(arg, function).ok_or(Mismatch)?;
        let result = function.ret;
        let found = Self::reference_call(Rc::clone(&call.sig));
        if result == Ty::VOID {
            return self.complete_reference(checker, arg, target, function, found);
        }
        if self.type_arguments(arg).is_empty() && self.is_context_dependent(&call.sig) {
            let vars: Vec<Ty> = function.vars.iter().map(|param| param.var).collect();
            let is_mentioned = self.mentions(result, &vars);
            Self::require(!is_mentioned || self.same_vars(&call.sig, function))?;
            if !checker.phase.invocation {
                return Ok(());
            }
            let mut inferred = self.infer_reference(checker, arg, function, call);
            if is_mentioned {
                let subst = mapping(&function.vars, &inferred.sig.vars);
                let sig = self.subst_sig(&inferred.sig, &subst);
                inferred = inferred.with(sig);
            }
            return self.complete_reference(checker, arg, target, function, inferred);
        }
        Self::require(call.sig.ret != Ty::VOID)?;
        let own = self.capture(call.sig.ret);
        self.check(checker.context, own, result, checker.result, checker.site)?;
        self.complete_reference(checker, arg, target, function, found)
    }

    fn infer_reference(
        &mut self,
        checker: Checker,
        arg: u32,
        function: &Rc<Sig>,
        call: Call,
    ) -> Call {
        let adapter = self.adapter(arg, function, false);
        self.set_call(adapter, call);
        let is_comparison = !self.mutates(checker.site);
        let site = self.new_site(
            adapter,
            Some(function.ret),
            checker.site,
            Some(checker.context),
            is_comparison,
        );
        self.invocation_or_failure(site)
    }

    #[expect(
        clippy::nonminimal_bool,
        reason = "the written form follows the rule it checks"
    )]
    #[expect(
        clippy::useless_let_if_seq,
        reason = "the statements read in the order they apply"
    )]
    fn inexact_call(&mut self, arg: u32, function: &Rc<Sig>) -> Option<Call> {
        let adapter = self.adapter(arg, function, false);
        let site = self.new_site(adapter, None, None, None, false);
        let first = self.invocation_or_failure(site);
        let is_known = |call: &Call| call.sig.sym != MethodId::UNRESOLVED;
        let first_static = self.is_static(first.sig.sym);
        let is_new = self.is_constructor_reference(arg);
        let Some(left) = self.left_type(arg).filter(|_| !is_new) else {
            return (is_known(&first) && !first_static).then_some(first);
        };
        let mut second = None;
        if let Some(receiver) = function.params.first()
            && self.is_subtype(*receiver, left)
        {
            let adapter = self.adapter(arg, function, true);
            let site = self.new_site(adapter, None, None, None, false);
            second = Some(self.invocation_or_failure(site)).filter(is_known);
        }
        let second_static = second
            .as_ref()
            .is_none_or(|call| self.is_static(call.sig.sym));
        if is_known(&first) && first_static && second_static {
            return Some(first);
        }
        if !second_static && !(is_known(&first) && first_static) {
            return second;
        }
        None
    }

    fn is_lambda_compatible(&mut self, checker: Checker, target: Ty, lambda: u32) -> Attempt<bool> {
        let Checker { context, site, .. } = checker;
        let target = self.lambda_target(target, lambda)?.ok_or(Mismatch)?;
        let function = self.functional_method(target).ok_or(Mismatch)?;
        let mutates = self.mutates(site);
        if mutates {
            self.set_inferred(lambda, Some(target));
            self.set_function(lambda, Some(Rc::clone(&function)));
            if checker.phase.invocation {
                let listener = Listener::Typed {
                    mirror: lambda,
                    target,
                    function: Rc::clone(&function),
                };
                self.listen(context, &[target], listener)?;
            }
        }
        Self::require(function.vars.is_empty())?;
        Self::require(function.params.len() == self.param_count(lambda))?;
        let is_void = function.ret == Ty::VOID;
        Self::require(self.accepts_void(lambda, is_void))?;
        if let Some(explicit) = self.explicit_params(lambda) {
            Self::require(self.are_same(&function.params, &explicit, false))?;
        }
        if !is_void {
            let inputs = self.free_in(context, &function.params);
            let outputs = self.free_in(context, &[function.ret]);
            self.depend(context, &outputs, &inputs);
            let listener = Listener::Body {
                checker,
                mirror: lambda,
                target,
                function: Rc::clone(&function),
            };
            self.listen_free(context, inputs, listener)?;
        }
        if mutates {
            self.update_params(lambda, &function.params);
        }
        Ok(true)
    }

    fn lambda_target(&mut self, target: Ty, lambda: u32) -> Attempt<Option<Ty>> {
        let args = self.args(target);
        if !args.iter().any(|arg| self.is_wild(*arg)) {
            return Ok(Some(target));
        }
        if self.param_count(lambda) == 0 || !self.is_explicit_lambda(lambda) {
            return Ok(self.non_wildcard(target));
        }
        let explicit = self.explicit_params(lambda).unwrap_or_default();
        let Some(class) = self.class_of(target) else {
            return Ok(None);
        };
        let params = self.class_params(class);
        let context = self.new_context(&params, false);
        let declared = self.declaration(class);
        let unknown = self.opened(context, declared);
        let Some(function) = self.functional_method(unknown) else {
            return Ok(None);
        };
        if !self.are_same(&function.params, &explicit, false) {
            return Ok(None);
        }
        _ = self.solve(context, true)?;
        let mut found = Vec::new();
        for (param, given) in params.iter().zip(args.iter()) {
            let var = self.opened(context, param.var);
            found.push(self.solution(var).unwrap_or(*given));
        }
        self.add_primary_bounds(context);
        _ = self.solve(context, false)?;
        let inferred = self.with_args(declared, &found);
        Ok(self.non_wildcard(inferred))
    }

    fn is_applicable_by_shape(&mut self, sig: &Rc<Sig>, mirror: u32) -> bool {
        let args = self.arguments(mirror);
        let explicit = self.type_arguments(mirror).len();
        if !sig.vars.is_empty() && explicit != 0 && explicit != sig.vars.len() {
            return false;
        }
        let params = Rc::clone(&sig.params);
        let is_varargs = self.has_varargs(sig);
        let mut fits = |arg: u32, formal: Ty| self.is_potentially_compatible(sig, arg, formal);
        if !is_varargs {
            return params.len() == args.len()
                && args
                    .iter()
                    .zip(params.iter())
                    .all(|(arg, formal)| fits(*arg, *formal));
        }
        let Some((last, fixed)) = params.split_last() else {
            return false;
        };
        if args.len() < fixed.len() {
            return false;
        }
        if !args
            .iter()
            .zip(fixed)
            .all(|(arg, formal)| fits(*arg, *formal))
        {
            return false;
        }
        let rest = args.get(fixed.len()..).unwrap_or_default();
        if let [only] = rest
            && fits(*only, *last)
        {
            return true;
        }
        let component = self.component(*last).unwrap_or(*last);
        rest.iter()
            .all(|arg| self.is_potentially_compatible(sig, *arg, component))
    }

    fn is_potentially_compatible(&mut self, sig: &Rc<Sig>, arg: u32, formal: Ty) -> bool {
        if self.is_branching(arg) {
            let parts = self.parts(arg);
            return parts
                .iter()
                .all(|part| self.is_potentially_compatible(sig, *part, formal));
        }
        if !self.is_functional(arg) {
            return true;
        }
        if self.is_type_var(formal) {
            return sig.vars.iter().any(|param| param.var == formal);
        }
        if self.is_unresolved_type(formal) {
            return true;
        }
        let Some(function) = self.functional_method(formal) else {
            return false;
        };
        if matches!(self.mirror(arg).shape, Shape::Lambda) {
            return function.params.len() == self.param_count(arg)
                && self.accepts_void(arg, function.ret == Ty::VOID);
        }
        let searched = self.searched_type(arg);
        if self.is_unresolved_type(searched) {
            return true;
        }
        if self.left_type(arg).is_some() && !self.is_constructor_reference(arg) {
            self.has_candidate(arg, &function, false, true)
                || self.has_candidate(arg, &function, true, false)
        } else {
            self.has_candidate(arg, &function, false, false)
        }
    }

    fn has_candidate(
        &mut self,
        reference: u32,
        function: &Rc<Sig>,
        as_instance: bool,
        is_static: bool,
    ) -> bool {
        let adapter = self.adapter(reference, function, as_instance);
        self.candidates(adapter).iter().any(|sig| {
            self.is_static(sig.sym) == is_static && self.is_applicable_by_shape(sig, adapter)
        })
    }

    fn is_pertinent(&mut self, arg: u32, sig: &Rc<Sig>, formal: Ty, invocation: u32) -> bool {
        match self.mirror(arg).shape {
            Shape::Lambda => {
                if !self.is_explicit_lambda(arg) {
                    return false;
                }
                let results = self.results(arg);
                if !results
                    .iter()
                    .all(|result| self.is_pertinent(*result, sig, formal, invocation))
                {
                    return false;
                }
            }
            Shape::Reference => {
                if self.exact_method(arg).is_none() {
                    return false;
                }
            }
            Shape::Conditional | Shape::Switch => {
                let parts = self.parts(arg);
                return parts
                    .iter()
                    .all(|part| self.is_pertinent(*part, sig, formal, invocation));
            }
            _ => return true,
        }
        !sig.vars.iter().any(|param| param.var == formal)
            || self.type_arguments(invocation).is_empty()
    }

    fn add_specific(&mut self, site: u32, phase: Phase, kept: &mut Vec<Call>, call: Call) -> bool {
        let mut had_choice = false;
        let mut at = 0;
        while let Some(existing) = kept.get(at) {
            let existing = Self::adapted(&existing.sig);
            match self.is_more_specific(site, phase, &existing, &Self::adapted(&call.sig)) {
                Some(true) => return true,
                Some(false) => {
                    drop(kept.remove(at));
                    had_choice = true;
                }
                None => at += 1,
            }
        }
        kept.push(call);
        had_choice
    }

    fn is_more_specific(
        &mut self,
        site: u32,
        phase: Phase,
        m1: &Rc<Sig>,
        m2: &Rc<Sig>,
    ) -> Option<bool> {
        let first = self.is_inferred_specific(site, phase, m1, m2).is_ok();
        let second = self.is_inferred_specific(site, phase, m2, m1).is_ok();
        if first != second {
            return Some(first);
        }
        if !self.override_equivalent(m1, m2) {
            return None;
        }
        let mirror = self.site(site).mirror;
        let observer = self.receiver_type(mirror);
        let observer = observer.or_else(|| {
            let class: Option<ClassId> = self.site_class(mirror);
            class.map(|class| self.declaration(class))
        })?;
        self.always_precedes(m1, m2, observer)
    }

    fn is_inferred_specific(
        &mut self,
        site: u32,
        phase: Phase,
        m1: &Rc<Sig>,
        m2: &Rc<Sig>,
    ) -> Attempt<()> {
        let Site {
            mirror, expected, ..
        } = *self.site(site);
        let site = self.new_site(mirror, expected, None, None, true);
        let context = self.new_context(&m2.vars, true);
        let sig = self.opened_sig(context, m2);
        let args = self.arguments(mirror);
        let spreads = phase.spreads();
        for (at, arg) in args.iter().enumerate() {
            let target = self.formal(&sig, at, spreads).ok_or(Mismatch)?;
            let given = self.formal(m1, at, spreads).ok_or(Mismatch)?;
            if self.same(given, target) {
                continue;
            }
            if let Some(ty) = self.standalone_type(*arg)
                && self.has_missing_element(ty)
                && !self.same(ty, given)
                && self.same(ty, target)
            {
                return Err(Mismatch);
            }
            if self.is_subtype(given, target) {
                continue;
            }
            Self::require(!self.is_subtype(target, given))?;
            let functions = (
                self.functional_method(given),
                self.functional_method(target),
            );
            let (Some(from), Some(to)) = functions else {
                self.check(context, given, target, Phase::STRICT, Some(site))?;
                continue;
            };
            self.compare_functions(context, given, &from, &to, *arg, phase, site)?;
        }
        if spreads && sig.params.len() == args.len() + 1 {
            let given = self.formal(m1, args.len(), true).ok_or(Mismatch)?;
            let target = self.formal(&sig, args.len(), true).ok_or(Mismatch)?;
            self.check(context, given, target, Phase::STRICT, Some(site))?;
        }
        _ = self.solve(context, false)?;
        self.call_listeners(context);
        Ok(())
    }

    #[expect(clippy::too_many_arguments, reason = "one step of a comparison")]
    fn compare_functions(
        &mut self,
        context: u32,
        given: Ty,
        from: &Rc<Sig>,
        to: &Rc<Sig>,
        arg: u32,
        phase: Phase,
        site: u32,
    ) -> Attempt<()> {
        Self::require(from.params.len() == to.params.len() && from.vars.len() == to.vars.len())?;
        let captured = self.capture(given);
        let captured = self.functional_method(captured).ok_or(Mismatch)?;
        Self::require(self.same_vars(&captured, from))?;
        let subst = mapping(&to.vars, &from.vars);
        let vars: Vec<Ty> = from.vars.iter().map(|param| param.var).collect();
        for (first, second) in from.vars.iter().zip(to.vars.iter()) {
            let is_ground = self.is_ground(context, second.bound);
            Self::require(!self.mentions(first.bound, &vars) || is_ground)?;
            let bound = self.subst(second.bound, &subst);
            _ = self.is_same(first.bound, bound, false);
        }
        Self::require(!self.mentions(from.ret, &vars) || self.is_ground(context, to.ret))?;
        let target = self.subst(to.ret, &subst);
        self.compare_results(context, arg, from.ret, to.ret, target, phase, site)
    }

    #[expect(clippy::too_many_arguments, reason = "one step of a comparison")]
    fn compare_results(
        &mut self,
        context: u32,
        arg: u32,
        from: Ty,
        to: Ty,
        target: Ty,
        phase: Phase,
        site: u32,
    ) -> Attempt<()> {
        let (wanted, other) = (species(Some(from)), species(Some(to)));
        match self.mirror(arg).shape {
            Shape::Lambda => {
                Self::require(self.is_explicit_lambda(arg))?;
                if to == Ty::VOID {
                    return Ok(());
                }
                if wanted != other {
                    let results = self.results(arg);
                    let found: Vec<Species> = results
                        .iter()
                        .map(|result| self.standalone_species(*result))
                        .collect();
                    if !found.is_empty() && found.iter().all(|found| *found == wanted) {
                        return Ok(());
                    }
                }
            }
            Shape::Reference => {
                let exact = self.exact_method(arg).ok_or(Mismatch)?;
                if wanted != other && species(Some(exact.ret)) == wanted {
                    return Ok(());
                }
            }
            Shape::Conditional | Shape::Switch => {
                for part in self.parts(arg).iter() {
                    self.compare_results(context, *part, from, to, target, phase, site)?;
                }
                return Ok(());
            }
            _ => return Err(Mismatch),
        }
        self.check(context, from, target, phase, Some(site))
    }
}

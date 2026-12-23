use std::rc::Rc;

use super::Types;
use super::model::{Engine, MethodId, Shape, Sig, Ty, access};
use crate::ast::Id;

#[derive(Debug, Clone, Default)]
pub struct Flow {
    pub from_receiver: bool,
    pub from_args: Vec<bool>,
}

#[expect(
    clippy::partial_pub_fields,
    reason = "the private fields keep their invariants"
)]
#[derive(Debug, Clone)]
pub struct Executable {
    pub(crate) formals: Vec<Ty>,
    pub is_varargs: bool,
}

impl Types<'_, '_> {
    #[must_use]
    pub fn is_functional_interface(self, class: Id) -> bool {
        self.resolved(|engine| {
            let Some(class) = engine.class_of_node(class) else {
                return false;
            };
            let own = engine.declaration(class);
            engine.functional_method(own).is_some()
        })
    }

    #[must_use]
    pub(crate) fn is_declared_varargs(self, sig: &Sig) -> bool {
        self.with(|engine| engine.method(sig.sym).flags & access::VARARGS != 0)
    }

    #[must_use]
    pub(crate) fn bound_of(self, ty: Ty) -> Ty {
        self.with(|engine| engine.bounded(ty))
    }

    #[must_use]
    pub(crate) fn method_node(self, method: MethodId) -> Option<Id> {
        self.with(|engine| engine.method_declaration(method))
    }

    #[must_use]
    pub fn yields(self, switch: Id) -> Vec<Id> {
        self.with(|engine| engine.yields(switch))
    }

    #[must_use]
    pub(crate) fn flow(self, sig: &Sig, given: usize, is_varargs: bool) -> Flow {
        self.resolved(|engine| engine.flow(sig, given, is_varargs))
    }

    #[must_use]
    pub(crate) fn siblings(self, sig: &Sig) -> Vec<Executable> {
        self.resolved(|engine| {
            let name = engine.method_name(sig.sym);
            let owner = engine.method(sig.sym).owner;
            let methods: Vec<MethodId> = if name == "new" {
                engine.members(owner).constructors.clone()
            } else {
                let named = engine.methods_where(sig.owner, &mut |engine, method| {
                    engine.method(method).name == name
                });
                named.iter().map(|sig| sig.sym).collect()
            };
            let others = methods.into_iter().filter(|method| *method != sig.sym);
            others.map(|method| engine.executable(method)).collect()
        })
    }
}

impl Engine<'_, '_> {
    fn executable(&mut self, method: MethodId) -> Executable {
        let raw = Rc::clone(&self.raw_sig(method).params);
        Executable {
            formals: raw.iter().map(|ty| self.bounded(*ty)).collect(),
            is_varargs: self.method(method).flags & access::VARARGS != 0,
        }
    }

    fn flow(&mut self, sig: &Sig, given: usize, is_varargs: bool) -> Flow {
        let owner = self.method(sig.sym).owner;
        let raw = self.raw_sig(sig.sym);
        let own = self.declaration(owner);
        let mut vars: Vec<Ty> = self.formals(owner).to_vec();
        let mut around = own;
        while let Some(outer) = self.class_shape(around).and_then(|class| class.outer) {
            if let Some(class) = self.class_of(outer) {
                vars.extend(self.formals(class).iter());
            }
            around = outer;
        }
        let of_method = self.method_vars(sig.sym);
        vars.extend(of_method.iter().map(|var| self.vars[var.at()].ty));
        vars.retain(|var| self.mentions(raw.ret, &[*var]));
        if vars.is_empty() {
            return Flow::default();
        }
        let raw = Sig {
            params: Rc::clone(&raw.params),
            ..sig.clone()
        };
        let mut from_args = Vec::new();
        for at in 0..given {
            let formal = self.formal(&raw, at, is_varargs);
            from_args.push(formal.is_some_and(|formal| self.mentions(formal, &vars)));
        }
        Flow {
            from_receiver: !self.is_static(sig.sym) && self.mentions(own, &vars),
            from_args,
        }
    }

    fn bounded(&mut self, ty: Ty) -> Ty {
        let mut ty = ty;
        while let Shape::Var(var) = *self.shape(ty) {
            let upper = self.upper_bound(var);
            if upper == ty {
                break;
            }
            ty = upper;
        }
        ty
    }
}

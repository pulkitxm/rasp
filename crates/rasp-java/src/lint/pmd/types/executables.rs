use std::rc::Rc;

use super::Types;
use super::model::{Engine, MethodId, Shape, Sig, Ty, access};
use crate::ast::Id;

#[derive(Debug, Clone)]
pub struct Executable {
    pub formals: Vec<Ty>,
    pub is_varargs: bool,
}

impl Types<'_, '_> {
    pub fn is_functional_interface(self, class: Id) -> bool {
        self.resolved(|engine| {
            let Some(class) = engine.class_of_node(class) else {
                return false;
            };
            let own = engine.declaration(class);
            engine.functional_method(own).is_some()
        })
    }

    pub fn is_declared_varargs(self, sig: &Sig) -> bool {
        self.with(|engine| engine.method(sig.sym).flags & access::VARARGS != 0)
    }

    pub fn bound_of(self, ty: Ty) -> Ty {
        self.with(|engine| engine.bounded(ty))
    }

    pub fn siblings(self, sig: &Sig) -> Vec<Executable> {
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

use super::File;
use super::names::Names;
use super::testing::is_void;
use super::tree;
use crate::ast::{Data, Flags, Id, Method};

pub struct Overriding {
    annotation: Names,
    object: Names,
}

impl Overriding {
    pub fn new(file: &File<'_>) -> Self {
        Self {
            annotation: Names::new(file, &["java.lang.Override"]),
            object: Names::new(file, &["java.lang.Object"]),
        }
    }

    pub fn is_override(&self, file: &File<'_>, id: Id) -> bool {
        let is = |flag| tree::explicit(file, id, flag);
        !is(Flags::STATIC)
            && !is(Flags::PRIVATE)
            && (self.annotation.annotates(file, id)
                || tree::method(file, id).is_some_and(|method| self.is_of_object(file, method)))
    }

    fn is_of_object(&self, file: &File<'_>, method: &Method<'_>) -> bool {
        match (method.name, method.params.as_slice()) {
            ("clone" | "hashCode" | "toString", []) => true,
            ("finalize", []) => is_void(file, method),
            ("equals", [param]) => tree::variable(file, *param)
                .and_then(|param| param.ty)
                .is_some_and(|ty| {
                    !matches!(file.data(ty), Data::ArrayType { .. }) && self.object.refers(file, ty)
                }),
            _ => false,
        }
    }
}

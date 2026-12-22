use super::File;
use super::names::Names;
use super::testing::is_void;
use super::tree::{self, Visibility};
use crate::ast::{Class, ClassKind, Data, Flags, Id, Method};

pub struct Utility(Names);

impl Utility {
    pub fn new(file: &File<'_>) -> Self {
        Self(Names::new(file, &["java.lang.String"]))
    }

    pub fn is_utility(&self, file: &File<'_>, id: Id, class: &Class<'_>) -> bool {
        if !tree::is_regular_class(class)
            || tree::explicit(file, id, Flags::ABSTRACT)
            || class.extends.is_some()
            || !class.implements.is_empty()
        {
            return false;
        }
        let mut has_visible_member = false;
        for &member in &class.members {
            let counts = match file.data(member) {
                Data::Method(method) if method.constructor => false,
                Data::Method(method) if self.is_main(file, class, member, method) => return false,
                Data::Method(_) => true,
                Data::Class(class) => class.kind != ClassKind::Annotation,
                Data::Variable(_) => true,
                Data::Block { is_static, .. } => {
                    if !is_static {
                        return false;
                    }
                    false
                }
                _ => false,
            };
            if counts {
                has_visible_member |= tree::visibility(file, member) != Visibility::Private;
                if !tree::effective(file, member).contains(Flags::STATIC) {
                    return false;
                }
            }
        }
        has_visible_member
    }

    fn is_main(&self, file: &File<'_>, class: &Class<'_>, id: Id, method: &Method<'_>) -> bool {
        if !self.may_be_main(file, id, method) {
            return false;
        }
        let is_static = |id: Id| tree::explicit(file, id, Flags::STATIC);
        let has_other = |check: &dyn Fn(Id, &Method<'_>) -> bool| {
            class.members.iter().any(|&member| {
                member != id
                    && tree::method(file, member).is_some_and(|other| {
                        check(member, other) && self.may_be_main(file, member, other)
                    })
            })
        };
        let has_arguments = method.params.len() == 1;
        if is_static(id) {
            has_arguments || !has_other(&|id, other| is_static(id) && other.params.len() == 1)
        } else if has_arguments {
            !has_other(&|id, _| is_static(id))
        } else {
            !has_other(&|_, _| true)
        }
    }

    fn may_be_main(&self, file: &File<'_>, id: Id, method: &Method<'_>) -> bool {
        let takes_arguments = || match method.params.as_slice() {
            [] => true,
            [param] => tree::variable(file, *param)
                .and_then(|param| param.ty)
                .is_some_and(|ty| {
                    matches!(file.data(ty), Data::ArrayType { element }
                        if self.0.refers(file, *element))
                }),
            _ => false,
        };
        method.name == "main"
            && !method.constructor
            && !tree::explicit(file, id, Flags::PRIVATE)
            && is_void(file, method)
            && takes_arguments()
    }
}

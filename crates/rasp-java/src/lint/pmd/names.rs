use super::File;
use super::tree;
use crate::ast::{Data, Id};
use std::collections::BTreeSet;

const IMPLICIT: &str = "java.lang";

pub struct Names {
    wanted: Vec<(&'static str, bool)>,
}

impl Names {
    pub fn new(file: &File<'_>, wanted: &[&'static str]) -> Self {
        let declared: BTreeSet<&str> = tree::classes(file).map(|(_, class)| class.name).collect();
        let wanted = wanted
            .iter()
            .map(|name| (*name, is_visible(file, &declared, name)))
            .collect();
        Self { wanted }
    }

    pub fn refers(&self, file: &File<'_>, ty: Id) -> bool {
        match file.data(ty) {
            Data::Identifier { name } => self.wanted.iter().any(|(wanted, visible)| {
                *visible
                    && wanted
                        .rsplit_once('.')
                        .is_some_and(|(_, last)| last == *name)
            }),
            Data::MemberSelect { .. } => self
                .wanted
                .iter()
                .any(|(wanted, _)| is_path(file, ty, wanted)),
            Data::ParameterizedType { ty, .. } | Data::AnnotatedType { ty, .. } => {
                self.refers(file, *ty)
            }
            _ => false,
        }
    }

    pub fn annotation(&self, file: &File<'_>, owner: Id) -> Option<Id> {
        let modifiers = tree::modifiers(file, owner)?;
        let mut annotations = tree::annotations(file, modifiers).iter().copied();
        annotations.find(|annotation| {
            matches!(file.data(*annotation), Data::Annotation { ty, .. } if self.refers(file, *ty))
        })
    }

    pub fn annotates(&self, file: &File<'_>, owner: Id) -> bool {
        self.annotation(file, owner).is_some()
    }
}

pub fn is_path(file: &File<'_>, mut id: Id, wanted: &str) -> bool {
    let mut rest = wanted;
    loop {
        match file.data(id) {
            Data::Identifier { name } => return *name == rest,
            Data::MemberSelect { expr, name } => {
                let shorter = rest
                    .strip_suffix(name)
                    .and_then(|rest| rest.strip_suffix('.'));
                let Some(shorter) = shorter else {
                    return false;
                };
                rest = shorter;
                id = *expr;
            }
            _ => return false,
        }
    }
}

fn is_visible(file: &File<'_>, declared: &BTreeSet<&str>, wanted: &str) -> bool {
    let Some((package, simple)) = wanted.rsplit_once('.') else {
        return false;
    };
    let Data::CompilationUnit { imports, .. } = file.data(file.root) else {
        return false;
    };
    if declared.contains(simple) {
        return false;
    }
    let mut on_demand = package == IMPLICIT;
    for import in imports {
        let Data::Import {
            is_static: false,
            name,
            ..
        } = file.data(*import)
        else {
            continue;
        };
        let Data::MemberSelect { expr, name } = file.data(*name) else {
            continue;
        };
        if *name == simple {
            return is_path(file, *expr, package);
        }
        on_demand |= *name == "*" && package.starts_with("java.") && is_path(file, *expr, package);
    }
    on_demand
}

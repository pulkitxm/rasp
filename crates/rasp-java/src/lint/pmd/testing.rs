use super::File;
use super::names::Names;
use super::tree::{self, Visibility};
use crate::ast::{Class, Data, Flags, Id, Method};

pub struct Frameworks {
    case: Names,
    junit4: Names,
    jupiter: Names,
    nested: Names,
    testng: Names,
}

impl Frameworks {
    pub fn new(file: &File<'_>) -> Self {
        Self {
            case: Names::new(file, &["junit.framework.TestCase"]),
            junit4: Names::new(file, &["org.junit.Test"]),
            jupiter: Names::new(
                file,
                &[
                    "org.junit.jupiter.api.Test",
                    "org.junit.jupiter.api.RepeatedTest",
                    "org.junit.jupiter.api.TestFactory",
                    "org.junit.jupiter.api.TestTemplate",
                    "org.junit.jupiter.params.ParameterizedTest",
                ],
            ),
            nested: Names::new(file, &["org.junit.jupiter.api.Nested"]),
            testng: Names::new(file, &["org.testng.annotations.Test"]),
        }
    }

    pub fn is_junit4_method(&self, file: &File<'_>, id: Id) -> bool {
        self.junit4.annotates(file, id)
    }

    pub fn is_jupiter_method(&self, file: &File<'_>, id: Id) -> bool {
        self.jupiter.annotates(file, id)
    }

    pub fn is_junit3_method(&self, file: &File<'_>, id: Id, method: &Method<'_>) -> bool {
        method.name.starts_with("test")
            && is_void(file, method)
            && tree::visibility(file, id) == Visibility::Public
            && file.parent(id).is_some_and(|owner| {
                tree::class(file, owner).is_some_and(|class| self.is_junit3(file, owner, class))
            })
    }

    fn is_junit3(&self, file: &File<'_>, id: Id, class: &Class<'_>) -> bool {
        tree::is_regular_class(class)
            && !tree::is_nested(file, id)
            && !tree::explicit(file, id, Flags::ABSTRACT)
            && class.extends.is_some_and(|ty| self.case.refers(file, ty))
    }

    pub fn is_test_class(&self, file: &File<'_>, id: Id, class: &Class<'_>) -> bool {
        if !tree::is_regular_class(class) || tree::is_nested(file, id) {
            return false;
        }
        if self.is_junit3(file, id, class) {
            return true;
        }
        !tree::explicit(file, id, Flags::ABSTRACT)
            && class.members.iter().any(|member| match file.data(*member) {
                Data::Method(method) => {
                    !method.constructor
                        && [&self.junit4, &self.jupiter, &self.testng]
                            .iter()
                            .any(|names| names.annotates(file, *member))
                }
                Data::Class(_) => self.nested.annotates(file, *member),
                _ => false,
            })
    }
}

pub fn is_void(file: &File<'_>, method: &Method<'_>) -> bool {
    method
        .return_type
        .is_some_and(|ty| matches!(file.data(ty), Data::PrimitiveType { name: "void" }))
}

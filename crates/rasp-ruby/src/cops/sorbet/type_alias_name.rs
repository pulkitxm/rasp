use super::forbidden_call::ForbiddenCall;
use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Casgn],
    make: |_| {
        Box::new(ForbiddenCall {
            is_forbidden: |node| {
                node.sym(1).is_some_and(|name| name.contains('_'))
                    && node
                        .expression()
                        .is_some_and(|value| FORBIDDEN.matches(value))
            },
            message: |_| "Type alias constant name should be in CamelCase".to_owned(),
        })
    },
    ..CopDef::new("Sorbet/TypeAliasName")
};

crate::patterns! {
    FORBIDDEN = r"(block (send (const nil? :T) :type_alias) ...)";
}

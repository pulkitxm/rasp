use super::forbidden_call::ForbiddenCall;
use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Class],
    make: |_| {
        Box::new(ForbiddenCall {
            is_forbidden: |node| FORBIDDEN.matches(node),
            message: |_| "Using `T::Enum` is deprecated in this codebase.".to_owned(),
        })
    },
    ..CopDef::new("Sorbet/ForbidTEnum")
};

crate::patterns! {
    FORBIDDEN = r"(class _ (const (const {nil? cbase} :T) :Enum) ...)";
}

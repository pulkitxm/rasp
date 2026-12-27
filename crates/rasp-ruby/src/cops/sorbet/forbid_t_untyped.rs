use super::forbidden_call::ForbiddenCall;
use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["untyped"],
    make: |_| {
        Box::new(ForbiddenCall {
            is_forbidden: |node| FORBIDDEN.matches(node),
            message: |_| "Do not use `T.untyped`.".to_owned(),
        })
    },
    ..CopDef::new("Sorbet/ForbidTUntyped")
};

crate::patterns! {
    FORBIDDEN = r"(send (const nil? :T) :untyped)";
}

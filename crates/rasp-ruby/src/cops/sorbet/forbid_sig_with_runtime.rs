use super::forbidden_call::ForbiddenCall;
use super::signature;
use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    make: |_| {
        Box::new(ForbiddenCall {
            is_forbidden: |node| signature::is_with_runtime(node),
            message: |_| "Do not use `T::Sig.sig`.".to_owned(),
        })
    },
    ..CopDef::new("Sorbet/ForbidSigWithRuntime")
};

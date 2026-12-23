use super::forbidden_call::ForbiddenCall;
use super::signature;
use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    make: |_| {
        Box::new(ForbiddenCall {
            is_forbidden: |node| signature::is_bare(node),
            message: |_| "Do not use `T::Sig`.".to_owned(),
        })
    },
    ..CopDef::new("Sorbet/ForbidSig")
};

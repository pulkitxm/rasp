use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Hash],
    ..CopDef::new("Lint/DuplicateHashKey")
};

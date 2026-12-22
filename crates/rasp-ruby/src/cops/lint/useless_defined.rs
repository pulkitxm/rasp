use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Defined],
    ..CopDef::new("Lint/UselessDefined")
};

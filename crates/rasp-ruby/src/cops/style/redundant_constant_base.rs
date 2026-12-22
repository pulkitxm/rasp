use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Cbase],
    autocorrect: true,
    ..CopDef::new("Style/RedundantConstantBase")
};

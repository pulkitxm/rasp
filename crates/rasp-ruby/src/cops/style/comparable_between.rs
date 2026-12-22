use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::And],
    autocorrect: true,
    ..CopDef::new("Style/ComparableBetween")
};

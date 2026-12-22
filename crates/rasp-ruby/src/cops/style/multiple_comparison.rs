use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Or],
    autocorrect: true,
    ..CopDef::new("Style/MultipleComparison")
};

use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Case],
    autocorrect: true,
    ..CopDef::new("Style/EmptyCaseCondition")
};

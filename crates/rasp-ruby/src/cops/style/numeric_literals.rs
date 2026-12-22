use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Int, Kind::Float],
    autocorrect: true,
    ..CopDef::new("Style/NumericLiterals")
};

use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Erange, Kind::Irange],
    ..CopDef::new("Lint/RequireRangeParentheses")
};

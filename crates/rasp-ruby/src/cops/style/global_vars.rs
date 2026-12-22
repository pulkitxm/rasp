use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Gvasgn, Kind::Gvar],
    ..CopDef::new("Style/GlobalVars")
};

use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Lvasgn, Kind::Ivasgn, Kind::Cvasgn],
    autocorrect: true,
    ..CopDef::new("Style/SelfAssignment")
};

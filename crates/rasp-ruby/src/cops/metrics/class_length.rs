use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Sclass, Kind::Casgn, Kind::Class],
    ..CopDef::new("Metrics/ClassLength")
};

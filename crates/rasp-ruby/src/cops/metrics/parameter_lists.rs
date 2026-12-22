use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Defs, Kind::Args, Kind::Def],
    ..CopDef::new("Metrics/ParameterLists")
};

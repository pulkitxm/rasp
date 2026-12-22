use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::OrAsgn, Kind::Defined],
    autocorrect: true,
    ..CopDef::new("Naming/MemoizedInstanceVariableName")
};

use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::While, Kind::If, Kind::Until],
    autocorrect: true,
    ..CopDef::new("Layout/ConditionPosition")
};

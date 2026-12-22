use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Until, Kind::While, Kind::If],
    ..CopDef::new("Lint/LiteralAssignmentInCondition")
};

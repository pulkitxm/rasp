use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Lvasgn],
    autocorrect: true,
    ..CopDef::new("Style/RedundantSelfAssignmentBranch")
};

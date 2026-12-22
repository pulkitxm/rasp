use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::If],
    autocorrect: true,
    ..CopDef::new("Style/IfWithBooleanLiteralBranches")
};

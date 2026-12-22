use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Casgn],
    autocorrect: true,
    incompatible: &[
        "Style/HashAsLastArrayItem",
        "Style/TrailingCommaInArrayLiteral",
        "Style/TrailingCommaInHashLiteral",
    ],
    ..CopDef::new("Style/MutableConstant")
};

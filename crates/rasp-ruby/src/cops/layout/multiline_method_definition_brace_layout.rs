use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Def, Kind::Defs],
    autocorrect: true,
    incompatible: &[
        "Style/MethodDefParentheses",
        "Style/MultilineMethodSignature",
    ],
    ..CopDef::new("Layout/MultilineMethodDefinitionBraceLayout")
};

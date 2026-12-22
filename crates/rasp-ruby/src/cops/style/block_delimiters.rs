use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Send,
        Kind::Csend,
        Kind::Super,
        Kind::Yield,
        Kind::Block,
    ],
    autocorrect: true,
    incompatible: &[
        "Style/MethodCallWithArgsParentheses",
        "Style/RedundantBegin",
        "Style/RescueStandardError",
    ],
    ..CopDef::new("Style/BlockDelimiters")
};

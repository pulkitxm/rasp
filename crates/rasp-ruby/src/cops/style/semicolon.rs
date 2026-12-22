use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Begin],
    autocorrect: true,
    incompatible: &[
        "Style/MethodCallWithArgsParentheses",
        "Style/SingleLineMethods",
        "Style/SuperWithArgsParentheses",
    ],
    ..CopDef::new("Style/Semicolon")
};

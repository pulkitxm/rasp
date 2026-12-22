use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Array],
    autocorrect: true,
    incompatible: &[
        "Layout/MultilineHashBraceLayout",
        "Layout/MultilineMethodCallBraceLayout",
        "Style/ConcatArrayLiterals",
        "Style/MethodCallWithArgsParentheses",
    ],
    ..CopDef::new("Layout/MultilineArrayBraceLayout")
};

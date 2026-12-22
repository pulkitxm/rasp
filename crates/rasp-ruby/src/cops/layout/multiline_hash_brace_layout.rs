use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Hash],
    autocorrect: true,
    incompatible: &[
        "Layout/MultilineMethodCallBraceLayout",
        "Style/HashAsLastArrayItem",
        "Style/RedundantDoubleSplatHashBraces",
        "Style/MethodCallWithArgsParentheses",
    ],
    ..CopDef::new("Layout/MultilineHashBraceLayout")
};

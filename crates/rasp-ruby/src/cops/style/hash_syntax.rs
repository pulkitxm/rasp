use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Hash, Kind::Pair],
    autocorrect: true,
    incompatible: &[
        "Style/MethodCallWithArgsParentheses",
        "Style/RedundantReturn",
        "Style/SuperWithArgsParentheses",
    ],
    ..CopDef::new("Style/HashSyntax")
};

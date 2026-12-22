use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Defs,
        Kind::Csend,
        Kind::Send,
        Kind::Block,
        Kind::Str,
        Kind::Dstr,
        Kind::Array,
        Kind::Hash,
        Kind::Def,
    ],
    autocorrect: true,
    incompatible: &[
        "Style/MethodCallWithArgsParentheses",
        "Style/MethodDefParentheses",
    ],
    ..CopDef::new("Layout/LineLength")
};

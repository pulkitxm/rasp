use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Defs, Kind::Def],
    min_ruby: 31,
    autocorrect: true,
    incompatible: &[
        "Style/ArgumentsForwarding",
        "Style/EndlessMethod",
        "Style/ExplicitBlockArgument",
        "Style/MethodDefParentheses",
    ],
    ..CopDef::new("Naming/BlockForwarding")
};

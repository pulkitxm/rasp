use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Defs, Kind::Def],
    min_ruby: 27,
    autocorrect: true,
    incompatible: &["Style/EndlessMethod", "Style/MethodDefParentheses"],
    ..CopDef::new("Style/ArgumentsForwarding")
};

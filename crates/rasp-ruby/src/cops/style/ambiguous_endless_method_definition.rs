use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Defs, Kind::Def],
    min_ruby: 30,
    autocorrect: true,
    ..CopDef::new("Style/AmbiguousEndlessMethodDefinition")
};

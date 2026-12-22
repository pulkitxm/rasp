use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Defs, Kind::Def],
    autocorrect: true,
    ..CopDef::new("Style/ReturnNilInPredicateMethodDefinition")
};

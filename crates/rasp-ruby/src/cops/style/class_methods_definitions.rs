use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Sclass, Kind::Defs],
    autocorrect: true,
    ..CopDef::new("Style/ClassMethodsDefinitions")
};

use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Module, Kind::Sclass, Kind::Class],
    after: &[Kind::Module, Kind::Sclass, Kind::Class],
    autocorrect: true,
    ..CopDef::new("Style/BisectedAttrAccessor")
};

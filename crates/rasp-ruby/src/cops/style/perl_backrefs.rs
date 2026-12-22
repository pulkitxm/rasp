use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Gvar, Kind::NthRef, Kind::BackRef],
    autocorrect: true,
    ..CopDef::new("Style/PerlBackrefs")
};

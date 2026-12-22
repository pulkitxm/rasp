use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Erange, Kind::Irange],
    autocorrect: true,
    ..CopDef::new("Layout/SpaceInsideRangeLiteral")
};

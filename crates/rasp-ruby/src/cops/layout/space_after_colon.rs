use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Pair, Kind::Kwoptarg],
    autocorrect: true,
    ..CopDef::new("Layout/SpaceAfterColon")
};

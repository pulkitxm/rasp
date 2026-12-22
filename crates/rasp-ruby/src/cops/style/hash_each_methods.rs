use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Numblock, Kind::Itblock, Kind::BlockPass, Kind::Block],
    autocorrect: true,
    ..CopDef::new("Style/HashEachMethods")
};

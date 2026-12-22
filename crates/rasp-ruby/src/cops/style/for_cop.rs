use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Numblock, Kind::Itblock, Kind::Block, Kind::For],
    autocorrect: true,
    incompatible: &[
        "Style/BlockDelimiters",
        "Style/RedundantBegin",
        "Style/ItBlockParameter",
    ],
    ..CopDef::new("Style/For")
};

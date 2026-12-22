use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Numblock, Kind::Itblock, Kind::Block],
    autocorrect: true,
    incompatible: &[
        "Style/HashEachMethods",
        "Style/ItBlockParameter",
        "Style/Lambda",
    ],
    ..CopDef::new("Layout/MultilineBlockLayout")
};

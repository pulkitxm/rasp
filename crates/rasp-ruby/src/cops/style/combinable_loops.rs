use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Numblock, Kind::Itblock, Kind::For, Kind::Block],
    autocorrect: true,
    incompatible: &[
        "Layout/BlockEndNewline",
        "Layout/RedundantLineBreak",
        "Style/ItBlockParameter",
        "Style/SymbolProc",
    ],
    ..CopDef::new("Style/CombinableLoops")
};

use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Numblock, Kind::Itblock, Kind::Block],
    autocorrect: true,
    incompatible: &["Style/BlockDelimiters", "Style/SymbolProc"],
    ..CopDef::new("Layout/SpaceBeforeBlockBraces")
};

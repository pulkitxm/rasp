use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::HashPattern, Kind::Hash],
    autocorrect: true,
    ..CopDef::new("Layout/SpaceInsideHashLiteralBraces")
};

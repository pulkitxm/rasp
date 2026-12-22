use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::ArrayPattern, Kind::Array],
    autocorrect: true,
    ..CopDef::new("Layout/SpaceInsideArrayLiteralBrackets")
};

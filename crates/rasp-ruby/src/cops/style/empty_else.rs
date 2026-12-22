use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Case, Kind::If],
    autocorrect: true,
    ..CopDef::new("Style/EmptyElse")
};

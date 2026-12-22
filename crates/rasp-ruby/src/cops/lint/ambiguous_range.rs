use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Irange, Kind::Erange],
    autocorrect: true,
    ..CopDef::new("Lint/AmbiguousRange")
};

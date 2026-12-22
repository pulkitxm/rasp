use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Irange, Kind::Erange, Kind::Regexp],
    autocorrect: true,
    ..CopDef::new("Lint/MixedCaseRange")
};

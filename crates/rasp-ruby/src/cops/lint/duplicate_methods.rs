use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Defs, Kind::Send, Kind::Undef, Kind::Alias, Kind::Def],
    ..CopDef::new("Lint/DuplicateMethods")
};

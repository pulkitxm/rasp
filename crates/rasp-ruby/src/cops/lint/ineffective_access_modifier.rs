use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Module, Kind::Class],
    ..CopDef::new("Lint/IneffectiveAccessModifier")
};

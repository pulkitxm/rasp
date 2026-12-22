use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Gvar, Kind::Send],
    methods: &["require"],
    autocorrect: true,
    ..CopDef::new("Style/SpecialGlobalVars")
};

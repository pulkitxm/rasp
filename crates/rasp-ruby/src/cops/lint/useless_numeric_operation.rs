use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send, Kind::Csend, Kind::OpAsgn],
    methods: &["+", "-", "*", "/", "**"],
    autocorrect: true,
    ..CopDef::new("Lint/UselessNumericOperation")
};

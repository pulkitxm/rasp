use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Module, Kind::Send, Kind::Casgn, Kind::Class],
    methods: &["remove_const"],
    ..CopDef::new("Lint/ConstantReassignment")
};

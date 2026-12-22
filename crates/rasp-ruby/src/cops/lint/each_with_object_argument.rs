use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Csend, Kind::Send],
    methods: &["each_with_object"],
    ..CopDef::new("Lint/EachWithObjectArgument")
};

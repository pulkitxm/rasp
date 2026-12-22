use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Cvasgn, Kind::Send],
    methods: &["class_variable_set"],
    ..CopDef::new("Style/ClassVars")
};

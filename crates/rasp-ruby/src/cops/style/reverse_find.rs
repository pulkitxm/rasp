use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Csend, Kind::Send],
    methods: &["find", "detect"],
    min_ruby: 40,
    autocorrect: true,
    ..CopDef::new("Style/ReverseFind")
};

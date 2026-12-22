use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Csend, Kind::Send],
    methods: &["is_a?", "kind_of?"],
    autocorrect: true,
    ..CopDef::new("Style/ClassCheck")
};

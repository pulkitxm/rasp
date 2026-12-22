use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Csend, Kind::Send],
    methods: &["flatten"],
    autocorrect: true,
    ..CopDef::new("Style/RedundantArrayFlatten")
};

use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["join"],
    autocorrect: true,
    ..CopDef::new("Style/MapJoin")
};

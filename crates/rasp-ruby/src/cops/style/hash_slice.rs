use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["reject", "select", "filter"],
    min_ruby: 25,
    autocorrect: true,
    ..CopDef::new("Style/HashSlice")
};

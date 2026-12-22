use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["reject", "select", "filter"],
    min_ruby: 30,
    autocorrect: true,
    ..CopDef::new("Style/HashExcept")
};

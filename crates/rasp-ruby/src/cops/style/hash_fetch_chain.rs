use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["fetch"],
    min_ruby: 23,
    autocorrect: true,
    ..CopDef::new("Style/HashFetchChain")
};

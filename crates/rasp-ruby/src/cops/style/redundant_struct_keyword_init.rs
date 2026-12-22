use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["new"],
    min_ruby: 32,
    autocorrect: true,
    ..CopDef::new("Style/RedundantStructKeywordInit")
};

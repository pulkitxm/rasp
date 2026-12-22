use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send, Kind::Csend],
    methods: &[
        "reject", "reject!", "select", "select!", "filter", "filter!", "grep_v",
    ],
    min_ruby: 24,
    autocorrect: true,
    ..CopDef::new("Style/CollectionCompact")
};

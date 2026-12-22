use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["any?", "all?", "none?", "one?"],
    autocorrect: true,
    ..CopDef::new("Style/PredicateWithKind")
};

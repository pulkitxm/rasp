use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["compact", "filter_map"],
    autocorrect: true,
    ..CopDef::new("Style/MapCompactWithConditionalBlock")
};

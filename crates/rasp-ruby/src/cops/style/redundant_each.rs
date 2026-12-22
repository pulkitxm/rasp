use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["each", "each_with_index", "each_with_object"],
    autocorrect: true,
    ..CopDef::new("Style/RedundantEach")
};

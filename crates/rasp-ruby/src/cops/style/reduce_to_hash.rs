use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["each_with_object", "inject", "reduce"],
    min_ruby: 26,
    autocorrect: true,
    ..CopDef::new("Style/ReduceToHash")
};

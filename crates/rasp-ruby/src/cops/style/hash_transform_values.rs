use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send, Kind::Csend, Kind::Block],
    methods: &["[]", "to_h"],
    min_ruby: 24,
    autocorrect: true,
    ..CopDef::new("Style/HashTransformValues")
};

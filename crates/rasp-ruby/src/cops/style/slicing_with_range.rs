use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["[]"],
    min_ruby: 26,
    autocorrect: true,
    ..CopDef::new("Style/SlicingWithRange")
};

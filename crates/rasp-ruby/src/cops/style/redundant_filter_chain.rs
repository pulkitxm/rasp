use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["any?", "empty?", "none?", "one?", "many?", "present?"],
    autocorrect: true,
    ..CopDef::new("Style/RedundantFilterChain")
};

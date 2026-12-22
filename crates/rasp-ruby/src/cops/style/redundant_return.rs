use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Defs, Kind::Send, Kind::Def],
    methods: &["define_method", "define_singleton_method", "lambda"],
    autocorrect: true,
    ..CopDef::new("Style/RedundantReturn")
};

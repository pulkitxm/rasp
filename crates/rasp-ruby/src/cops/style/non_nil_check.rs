use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Defs, Kind::Send, Kind::Def],
    methods: &["!=", "nil?", "!"],
    autocorrect: true,
    ..CopDef::new("Style/NonNilCheck")
};

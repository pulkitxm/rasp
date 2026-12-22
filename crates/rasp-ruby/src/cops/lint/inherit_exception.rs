use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send, Kind::Class],
    methods: &["new"],
    autocorrect: true,
    ..CopDef::new("Lint/InheritException")
};

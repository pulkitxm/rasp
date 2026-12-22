use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["fetch", "new"],
    autocorrect: true,
    ..CopDef::new("Lint/UselessDefaultValueArgument")
};

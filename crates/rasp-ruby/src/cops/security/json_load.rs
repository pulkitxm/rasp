use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    methods: &["load", "restore"],
    autocorrect: true,
    ..CopDef::new("Security/JSONLoad")
};

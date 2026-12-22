use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    methods: &["ruby2_keywords"],
    ..CopDef::new("Lint/UselessRuby2Keywords")
};

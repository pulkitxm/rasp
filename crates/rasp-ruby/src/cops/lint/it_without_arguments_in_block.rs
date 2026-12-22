use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    methods: &["it"],
    max_ruby: 33,
    ..CopDef::new("Lint/ItWithoutArgumentsInBlock")
};

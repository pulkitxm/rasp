use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    methods: &["load"],
    max_ruby: 30,
    autocorrect: true,
    ..CopDef::new("Security/YAMLLoad")
};

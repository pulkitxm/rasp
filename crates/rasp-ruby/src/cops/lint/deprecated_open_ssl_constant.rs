use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    methods: &["new", "digest"],
    autocorrect: true,
    ..CopDef::new("Lint/DeprecatedOpenSSLConstant")
};

use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    methods: &["escape", "encode", "unescape", "decode"],
    ..CopDef::new("Lint/UriEscapeUnescape")
};

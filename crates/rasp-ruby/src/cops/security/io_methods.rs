use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    methods: &[
        "read",
        "binread",
        "write",
        "binwrite",
        "foreach",
        "readlines",
    ],
    autocorrect: true,
    ..CopDef::new("Security/IoMethods")
};

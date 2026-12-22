use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    methods: &["puts"],
    autocorrect: true,
    ..CopDef::new("Style/StderrPuts")
};

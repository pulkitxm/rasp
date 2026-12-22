use crate::cop::CopDef;

pub static COP: CopDef = CopDef {
    ported: false,
    max_ruby: 25,
    ..CopDef::new("Lint/UselessElseWithoutRescue")
};

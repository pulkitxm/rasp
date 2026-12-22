use crate::cop::CopDef;

pub static COP: CopDef = CopDef {
    ported: false,
    min_ruby: 23,
    autocorrect: true,
    ..CopDef::new("Style/FrozenStringLiteralComment")
};

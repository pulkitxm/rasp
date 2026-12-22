use crate::cop::CopDef;

pub static COP: CopDef = CopDef {
    ported: false,
    autocorrect: true,
    incompatible: &["Style/ExplicitBlockArgument"],
    ..CopDef::new("Lint/UnusedMethodArgument")
};

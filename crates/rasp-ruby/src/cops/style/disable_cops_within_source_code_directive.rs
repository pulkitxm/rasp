use crate::cop::CopDef;

pub static COP: CopDef = CopDef {
    ported: false,
    autocorrect: true,
    ..CopDef::new("Style/DisableCopsWithinSourceCodeDirective")
};

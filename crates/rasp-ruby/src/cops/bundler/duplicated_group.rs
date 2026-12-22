use crate::cop::CopDef;

pub static COP: CopDef = CopDef {
    ported: false,

    ..CopDef::new("Bundler/DuplicatedGroup")
};

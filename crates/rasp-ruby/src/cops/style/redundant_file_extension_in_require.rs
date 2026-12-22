use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    methods: &["require", "require_relative"],
    autocorrect: true,
    ..CopDef::new("Style/RedundantFileExtensionInRequire")
};

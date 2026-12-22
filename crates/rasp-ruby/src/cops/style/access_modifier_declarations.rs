use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    methods: &["private", "protected", "public", "module_function"],
    autocorrect: true,
    incompatible: &["Style/EndlessMethod", "Style/SingleLineMethods"],
    ..CopDef::new("Style/AccessModifierDeclarations")
};

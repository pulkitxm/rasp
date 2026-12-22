use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Block],
    autocorrect: true,
    ..CopDef::new("Gemspec/DeprecatedAttributeAssignment")
};

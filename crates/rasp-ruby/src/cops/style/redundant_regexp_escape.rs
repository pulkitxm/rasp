use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Regexp],
    autocorrect: true,
    incompatible: &["Style/RegexpLiteral"],
    ..CopDef::new("Style/RedundantRegexpEscape")
};

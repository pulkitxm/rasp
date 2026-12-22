use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::InPattern],
    min_ruby: 27,
    autocorrect: true,
    ..CopDef::new("Style/MultilineInPatternThen")
};

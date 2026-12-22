use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::When],
    autocorrect: true,
    ..CopDef::new("Style/MultilineWhenThen")
};

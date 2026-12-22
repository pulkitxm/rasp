use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Numblock],
    min_ruby: 27,
    ..CopDef::new("Style/NumberedParametersLimit")
};

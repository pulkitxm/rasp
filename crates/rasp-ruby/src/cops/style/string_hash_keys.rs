use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Pair],
    autocorrect: true,
    ..CopDef::new("Style/StringHashKeys")
};

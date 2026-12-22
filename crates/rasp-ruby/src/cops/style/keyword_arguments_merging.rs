use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Kwsplat],
    autocorrect: true,
    ..CopDef::new("Style/KeywordArgumentsMerging")
};

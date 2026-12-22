use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Defs,
        Kind::Block,
        Kind::Kwbegin,
        Kind::Def,
    ],
    autocorrect: true,
    ..CopDef::new("Layout/EmptyLinesAroundExceptionHandlingKeywords")
};

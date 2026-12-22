use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Module],
    autocorrect: true,
    ..CopDef::new("Layout/EmptyLinesAroundModuleBody")
};

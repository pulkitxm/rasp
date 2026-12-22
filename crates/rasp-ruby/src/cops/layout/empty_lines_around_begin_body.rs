use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Kwbegin],
    autocorrect: true,
    ..CopDef::new("Layout/EmptyLinesAroundBeginBody")
};

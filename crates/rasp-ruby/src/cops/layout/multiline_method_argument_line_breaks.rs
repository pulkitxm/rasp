use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Csend, Kind::Send],
    autocorrect: true,
    ..CopDef::new("Layout/MultilineMethodArgumentLineBreaks")
};

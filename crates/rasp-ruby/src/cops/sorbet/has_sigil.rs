use super::sigil::SigilRule;
use crate::cop::CopDef;

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |cx| Box::new(SigilRule::new(cx, true)),
    ..CopDef::new("Sorbet/HasSigil")
};

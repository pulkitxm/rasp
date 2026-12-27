use super::sigil::SigilRule;
use crate::cop::CopDef;

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |cx| Box::new(SigilRule::with_minimum(cx, "ignore")),
    ..CopDef::new("Sorbet/IgnoreSigil")
};

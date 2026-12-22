use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    methods: &["+", "-", "succ", "pred", "next"],
    autocorrect: true,
    ..CopDef::new("Style/RandomWithOffset")
};

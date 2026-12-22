use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    min_ruby: 23,
    autocorrect: true,
    ..CopDef::new("Lint/SafeNavigationChain")
};

use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Splat],
    autocorrect: true,
    ..CopDef::new("Lint/RedundantSplatExpansion")
};

use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Rescue],
    min_ruby: 26,
    autocorrect: true,
    ..CopDef::new("Lint/SuppressedExceptionInNumberConversion")
};

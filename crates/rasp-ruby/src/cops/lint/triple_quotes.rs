use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Dstr],
    autocorrect: true,
    incompatible: &["Lint/ImplicitStringConcatenation"],
    ..CopDef::new("Lint/TripleQuotes")
};

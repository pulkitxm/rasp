use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[
        Kind::Str,
        Kind::Sym,
        Kind::Dstr,
        Kind::Xstr,
        Kind::Regexp,
        Kind::Array,
    ],
    autocorrect: true,
    ..CopDef::new("Style/PercentLiteralDelimiters")
};

use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Regexp, Kind::Str],
    autocorrect: true,
    ..CopDef::new("Style/StringLiteralsInInterpolation")
};

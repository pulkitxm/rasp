use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Str, Kind::Dstr],
    autocorrect: true,
    ..CopDef::new("Style/BarePercentLiterals")
};

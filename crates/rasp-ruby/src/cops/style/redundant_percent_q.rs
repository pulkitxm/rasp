use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Str, Kind::Dstr],
    autocorrect: true,
    incompatible: &["Style/RedundantStringEscape"],
    ..CopDef::new("Style/RedundantPercentQ")
};

use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Dstr, Kind::Dsym, Kind::Xstr, Kind::Regexp],
    autocorrect: true,
    incompatible: &["Style/PercentLiteralDelimiters", "Style/RegexpLiteral"],
    ..CopDef::new("Lint/LiteralInInterpolation")
};

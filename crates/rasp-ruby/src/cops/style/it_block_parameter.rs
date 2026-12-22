use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Numblock, Kind::Itblock, Kind::Block],
    min_ruby: 34,
    autocorrect: true,
    incompatible: &["Style/Lambda", "Style/StabbyLambdaParentheses"],
    ..CopDef::new("Style/ItBlockParameter")
};

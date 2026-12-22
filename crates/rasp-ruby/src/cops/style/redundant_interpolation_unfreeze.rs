use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Dstr],
    min_ruby: 30,
    autocorrect: true,
    incompatible: &[
        "Layout/MultilineMethodCallBraceLayout",
        "Style/TrailingCommaInArguments",
    ],
    ..CopDef::new("Style/RedundantInterpolationUnfreeze")
};

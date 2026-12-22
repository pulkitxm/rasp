use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::And, Kind::If],
    min_ruby: 23,
    autocorrect: true,
    ..CopDef::new("Style/SafeNavigation")
};

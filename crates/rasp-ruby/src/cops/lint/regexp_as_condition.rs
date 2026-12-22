use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::MatchCurrentLine],
    autocorrect: true,
    ..CopDef::new("Lint/RegexpAsCondition")
};

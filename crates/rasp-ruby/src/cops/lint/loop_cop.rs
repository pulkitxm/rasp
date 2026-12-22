use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::WhilePost, Kind::UntilPost],
    autocorrect: true,
    ..CopDef::new("Lint/Loop")
};

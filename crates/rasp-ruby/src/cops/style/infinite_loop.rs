use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::WhilePost, Kind::UntilPost, Kind::While, Kind::Until],
    autocorrect: true,
    ..CopDef::new("Style/InfiniteLoop")
};

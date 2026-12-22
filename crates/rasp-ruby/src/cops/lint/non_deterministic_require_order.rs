use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Numblock, Kind::BlockPass, Kind::Block],
    max_ruby: 27,
    autocorrect: true,
    ..CopDef::new("Lint/NonDeterministicRequireOrder")
};

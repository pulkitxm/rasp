use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Eflipflop, Kind::Iflipflop],
    ..CopDef::new("Lint/FlipFlop")
};

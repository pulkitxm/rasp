use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Optarg, Kind::Kwoptarg],
    ..CopDef::new("Lint/CircularArgumentReference")
};

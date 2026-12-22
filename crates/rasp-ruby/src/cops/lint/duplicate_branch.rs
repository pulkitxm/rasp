use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Case, Kind::Rescue, Kind::CaseMatch, Kind::If],
    ..CopDef::new("Lint/DuplicateBranch")
};

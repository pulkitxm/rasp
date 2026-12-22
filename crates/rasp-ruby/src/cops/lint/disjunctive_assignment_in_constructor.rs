use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Def],
    autocorrect: true,
    ..CopDef::new("Lint/DisjunctiveAssignmentInConstructor")
};

use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::CaseMatch],
    min_ruby: 27,
    ..CopDef::new("Lint/UnreachablePatternBranch")
};

use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    methods: &["sort"],
    min_ruby: 30,
    autocorrect: true,
    incompatible: &["Layout/DotPosition"],
    ..CopDef::new("Lint/RedundantDirGlobSort")
};

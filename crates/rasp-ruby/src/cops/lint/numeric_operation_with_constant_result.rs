use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::OpAsgn, Kind::Send, Kind::Csend],
    methods: &["*", "/", "**"],
    autocorrect: true,
    ..CopDef::new("Lint/NumericOperationWithConstantResult")
};

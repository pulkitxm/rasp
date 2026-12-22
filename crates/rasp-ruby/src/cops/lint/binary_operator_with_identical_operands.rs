use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Or, Kind::And, Kind::Send],
    methods: &[
        "==", "!=", "===", "<=>", "=~", "&&", "||", ">", ">=", "<", "<=", "|", "^",
    ],
    ..CopDef::new("Lint/BinaryOperatorWithIdenticalOperands")
};

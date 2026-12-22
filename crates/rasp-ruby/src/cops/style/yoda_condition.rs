use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    methods: &["==", "===", "!=", "<=", ">=", ">", "<"],
    autocorrect: true,
    ..CopDef::new("Style/YodaCondition")
};

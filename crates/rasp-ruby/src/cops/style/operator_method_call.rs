use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    methods: &[
        "|", "^", "&", "<=>", "==", "===", "=~", ">", ">=", "<", "<=", "<<", ">>", "+", "-", "*",
        "/", "%", "**", "!=", "!~",
    ],
    autocorrect: true,
    incompatible: &["Style/TrailingCommaInArguments"],
    ..CopDef::new("Style/OperatorMethodCall")
};

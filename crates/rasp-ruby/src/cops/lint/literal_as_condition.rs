use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[
        Kind::Send,
        Kind::While,
        Kind::Or,
        Kind::And,
        Kind::WhilePost,
        Kind::UntilPost,
        Kind::Case,
        Kind::CaseMatch,
        Kind::If,
        Kind::Until,
    ],
    methods: &["!"],
    autocorrect: true,
    ..CopDef::new("Lint/LiteralAsCondition")
};

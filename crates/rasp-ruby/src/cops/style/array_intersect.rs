use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Send,
        Kind::Csend,
        Kind::Block,
    ],
    methods: &[
        "present?",
        "any?",
        ">",
        "positive?",
        "!=",
        "blank?",
        "empty?",
        "none?",
        "==",
        "zero?",
    ],
    min_ruby: 31,
    autocorrect: true,
    ..CopDef::new("Style/ArrayIntersect")
};

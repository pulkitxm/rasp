use super::comparison_rule::ComparisonRule;
use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["assert", "refute", "assert_operator", "refute_operator"],
    autocorrect: true,
    make: |_| {
        Box::new(ComparisonRule {
            preferred: "refute_equal",
            operators: &[
                ("assert", &["!="]),
                ("refute", &["=="]),
                ("assert_operator", &["!="]),
                ("refute_operator", &["=="]),
            ],
            last_match: None,
        })
    },
    ..CopDef::new("Minitest/RefuteEqual")
};

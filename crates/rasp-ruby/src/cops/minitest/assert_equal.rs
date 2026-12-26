use super::comparison_rule::ComparisonRule;
use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["assert", "assert_operator"],
    autocorrect: true,
    make: |_| {
        Box::new(ComparisonRule {
            preferred: "assert_equal",
            operators: &[("assert", &["=="]), ("assert_operator", &["=="])],
            last_match: None,
        })
    },
    ..CopDef::new("Minitest/AssertEqual")
};

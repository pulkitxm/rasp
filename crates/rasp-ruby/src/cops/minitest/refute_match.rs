use super::comparison_rule::ComparisonRule;
use super::last_match::LastMatch;
use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["refute", "refute_operator", "assert_operator"],
    autocorrect: true,
    may_change_code: true,
    make: |_| {
        Box::new(ComparisonRule {
            preferred: "refute_match",
            operators: &[
                ("refute", &["match", "match?", "=~"]),
                ("refute_operator", &["=~"]),
                ("assert_operator", &["!~"]),
            ],
            last_match: Some(LastMatch::default()),
        })
    },
    ..CopDef::new("Minitest/RefuteMatch")
};

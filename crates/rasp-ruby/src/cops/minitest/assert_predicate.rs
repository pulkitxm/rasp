use super::predicate_rule::PredicateRule;
use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["assert"],
    autocorrect: true,
    make: |_| {
        Box::new(PredicateRule {
            preferred: "assert_predicate",
        })
    },
    ..CopDef::new("Minitest/AssertPredicate")
};

use super::predicate_rule::PredicateRule;
use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["refute"],
    autocorrect: true,
    make: |_| {
        Box::new(PredicateRule {
            preferred: "refute_predicate",
        })
    },
    ..CopDef::new("Minitest/RefutePredicate")
};

use biome_analyze::declare_lint_group;

pub mod no_duplicate_attributes;
pub mod no_restricted_elements;

declare_lint_group! {
    pub Correctness {
        name: "correctness",
        rules: [
            self::no_duplicate_attributes::NoDuplicateAttributes,
            self::no_restricted_elements::NoRestrictedElements,
        ]
    }
}

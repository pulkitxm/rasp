use biome_analyze::declare_lint_group;

pub mod no_descending_specificity;

declare_lint_group! {
    pub Style {
        name: "style",
        rules: [
            self::no_descending_specificity::NoDescendingSpecificity,
        ]
    }
}

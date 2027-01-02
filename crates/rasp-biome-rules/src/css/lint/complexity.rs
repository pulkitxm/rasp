use biome_analyze::declare_lint_group;

pub mod no_excessive_selector_classes;
pub mod no_important_styles;

declare_lint_group! {
    pub Complexity {
        name: "complexity",
        rules: [
            self::no_excessive_selector_classes::NoExcessiveSelectorClasses,
            self::no_important_styles::NoImportantStyles,
        ]
    }
}

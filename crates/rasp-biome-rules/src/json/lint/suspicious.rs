use biome_analyze::declare_lint_group;

pub mod no_duplicate_dependencies;
pub mod no_empty_object_keys;
pub mod no_untrusted_licenses;
pub mod use_required_scripts;

declare_lint_group! {
    pub Suspicious {
        name: "suspicious",
        rules: [
            self::no_duplicate_dependencies::NoDuplicateDependencies,
            self::no_empty_object_keys::NoEmptyObjectKeys,
            self::no_untrusted_licenses::NoUntrustedLicenses,
            self::use_required_scripts::UseRequiredScripts,
        ]
    }
}

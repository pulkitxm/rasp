use biome_analyze::declare_lint_group;

pub mod no_sync_scripts;

declare_lint_group! {
    pub Performance {
        name: "performance",
        rules: [
            self::no_sync_scripts::NoSyncScripts,
        ]
    }
}

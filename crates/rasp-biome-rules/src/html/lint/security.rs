use biome_analyze::declare_lint_group;

pub mod no_script_url;
pub mod use_iframe_sandbox;

declare_lint_group! {
    pub Security {
        name: "security",
        rules: [
            self::no_script_url::NoScriptUrl,
            self::use_iframe_sandbox::UseIframeSandbox,
        ]
    }
}

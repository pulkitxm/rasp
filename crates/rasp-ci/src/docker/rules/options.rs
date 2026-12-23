pub(super) const DNF_VALUES: [&str; 37] = [
    "R",
    "advisories",
    "advisory",
    "bz",
    "bzs",
    "c",
    "color",
    "comment",
    "config",
    "cve",
    "cves",
    "d",
    "debuglevel",
    "destdir",
    "disableexcludepkgs",
    "disableexcludes",
    "disableplugin",
    "disablerepo",
    "downloaddir",
    "e",
    "enableplugin",
    "enablerepo",
    "errorlevel",
    "exclude",
    "excludepkgs",
    "forcearch",
    "installroot",
    "randomwait",
    "releasever",
    "repo",
    "repofrompath",
    "repoid",
    "rpmverbosity",
    "sec-severity",
    "secseverity",
    "setopt",
    "x",
];

pub(super) const PIP_VALUES: [&str; 55] = [
    "C",
    "abi",
    "all-releases",
    "b",
    "build",
    "build-constraint",
    "c",
    "cache-dir",
    "cert",
    "client-cert",
    "config-settings",
    "constraint",
    "d",
    "download",
    "e",
    "editable",
    "exists-action",
    "extra-index-url",
    "f",
    "find-links",
    "global-option",
    "group",
    "i",
    "implementation",
    "index-url",
    "install-option",
    "keyring-provider",
    "log",
    "no-binary",
    "only-binary",
    "only-final",
    "platform",
    "prefix",
    "progress-bar",
    "proxy",
    "python",
    "python-version",
    "r",
    "refresh-package",
    "report",
    "requirement",
    "requirements-from-script",
    "resume-retries",
    "retries",
    "root",
    "root-user-action",
    "src",
    "t",
    "target",
    "timeout",
    "trusted-host",
    "upgrade-strategy",
    "uploaded-prior-to",
    "use-deprecated",
    "use-feature",
];

#[cfg(test)]
mod tests {
    use super::{DNF_VALUES, PIP_VALUES};
    use std::collections::BTreeSet;
    use std::process::{Command, Output};

    const RECORDED: &str = include_str!("../../../tests/data/options.tsv");
    const TOOLS: [(&str, &str, &[&str]); 2] = [
        ("dnf", "RASP_PARITY_DNF", &DNF_VALUES),
        ("pip", "RASP_PARITY_PIP", &PIP_VALUES),
    ];

    struct Recorded {
        name: &'static str,
        first: Vec<u32>,
        last: Vec<u32>,
    }

    fn version(text: &str) -> Vec<u32> {
        text.split('.')
            .map_while(|part| part.parse().ok())
            .collect()
    }

    fn bare(option: &str) -> &str {
        option.trim_start_matches('-')
    }

    fn recorded(tool: &str) -> Vec<Recorded> {
        RECORDED
            .lines()
            .filter_map(|line| {
                let mut fields = line.split('\t');
                let of_tool = fields.next() == Some(tool);
                let name = bare(fields.next()?);
                let valued = fields.next() == Some("value");
                let (first, last) = (version(fields.next()?), version(fields.next()?));
                (of_tool && valued).then_some(Recorded { name, first, last })
            })
            .collect()
    }

    fn run(variable: &str, tool: &str, arguments: &[&str]) -> Option<String> {
        let chosen = std::env::var_os(variable);
        assert!(
            chosen.is_some() || std::env::var_os("CI").is_none() || !cfg!(target_os = "linux"),
            "{variable} must point at {tool} in CI"
        );
        let output = Command::new(chosen.unwrap_or_else(|| tool.into()))
            .args(arguments)
            .env("COLUMNS", "80")
            .output();
        let Output { status, stdout, .. } = output.ok()?;
        status
            .success()
            .then(|| String::from_utf8_lossy(&stdout).into_owned())
    }

    fn valued(help: &str) -> BTreeSet<&str> {
        help.lines()
            .filter_map(|line| line.strip_prefix("  "))
            .filter(|line| line.starts_with('-') && !line.starts_with("- "))
            .map(|line| line.split("  ").next().unwrap_or_default())
            .map(|head| head.split(", -").collect::<Vec<_>>())
            .filter(|parts| parts.iter().any(|part| part.contains(' ')))
            .flatten()
            .filter_map(|part| part.split(' ').next())
            .map(bare)
            .collect()
    }

    #[test]
    fn the_tables_hold_the_options_that_the_help_texts_name() {
        for (tool, _, table) in TOOLS {
            let names: BTreeSet<&str> = recorded(tool).iter().map(|option| option.name).collect();
            assert_eq!(table, names.into_iter().collect::<Vec<_>>(), "{tool}");
        }
    }

    #[test]
    fn the_installed_programs_name_the_same_options() {
        for (tool, variable, table) in TOOLS {
            let Some(help) = run(variable, tool, &["install", "--help"]) else {
                continue;
            };
            let numbers = run(variable, tool, &["--version"]).unwrap_or_default();
            let installed = numbers
                .split_whitespace()
                .map(version)
                .find(|numbers| numbers.len() > 1)
                .unwrap_or_default();
            assert!(!installed.is_empty(), "{tool}: {numbers}");
            let named = valued(&help);
            assert!(named.len() > 20, "{tool}: {named:?}");
            let unknown: Vec<_> = named.iter().filter(|name| !table.contains(name)).collect();
            assert!(unknown.is_empty(), "{tool} {installed:?}: {unknown:?}");
            let missing: Vec<_> = recorded(tool)
                .into_iter()
                .filter(|option| (&option.first..=&option.last).contains(&&installed))
                .map(|option| option.name)
                .filter(|name| !named.contains(name))
                .collect();
            assert!(missing.is_empty(), "{tool} {installed:?}: {missing:?}");
        }
    }
}

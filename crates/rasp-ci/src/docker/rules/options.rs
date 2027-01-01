pub(super) const DNF_VALUES: [&str; 39] = [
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
    "releasever-major",
    "releasever-minor",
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

pub(super) const PIP_ALIASES: [&str; 7] = [
    "default-timeout",
    "local-log",
    "log-file",
    "pypi-url",
    "source",
    "source-dir",
    "source-directory",
];

#[cfg(test)]
mod tests {
    use super::{DNF_VALUES, PIP_ALIASES, PIP_VALUES};
    use std::collections::BTreeSet;
    use std::ffi::{OsStr, OsString};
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

    fn installed(variable: &str) -> Option<OsString> {
        let chosen = std::env::var_os(variable);
        assert!(
            chosen.is_some() || std::env::var_os("CI").is_none() || !cfg!(target_os = "linux"),
            "{variable} must be set in CI"
        );
        chosen
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "it starts one program after another"
    )]
    fn run(program: &OsStr, arguments: &[&str]) -> Output {
        let folder = tempfile::tempdir().unwrap();
        Command::new(program)
            .args(arguments)
            .current_dir(folder.path())
            .env("COLUMNS", "80")
            .env("PIP_DISABLE_PIP_VERSION_CHECK", "1")
            .output()
            .unwrap_or_else(|error| panic!("{}: {error}", program.display()))
    }

    fn text(program: &OsStr, arguments: &[&str]) -> String {
        let Output { status, stdout, .. } = run(program, arguments);
        assert!(status.success(), "{} {arguments:?}", program.display());
        String::from_utf8_lossy(&stdout).into_owned()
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
        assert!(PIP_ALIASES.is_sorted());
    }

    #[test]
    fn the_options_that_only_older_programs_know_are_these() {
        let older: BTreeSet<&str> = TOOLS
            .iter()
            .flat_map(|(tool, ..)| {
                let newest = recorded(tool).into_iter().map(|option| option.last).max();
                recorded(tool)
                    .into_iter()
                    .filter(move |option| Some(&option.last) != newest.as_ref())
            })
            .map(|option| option.name)
            .collect();
        let wanted = [
            "b",
            "build",
            "d",
            "download",
            "global-option",
            "install-option",
        ];
        assert_eq!(older, BTreeSet::from(wanted));
    }

    #[test]
    fn pip_accepts_the_names_that_its_help_leaves_out() {
        let Some(program) = installed("RASP_PARITY_PIP") else {
            return;
        };
        let says = |arguments: &[&str]| {
            let Output { status, stderr, .. } = run(&program, arguments);
            (
                status.success(),
                String::from_utf8_lossy(&stderr).into_owned(),
            )
        };
        let (_, refusal) = says(&["install", "--gribble"]);
        assert!(refusal.contains("no such option: --gribble"), "{refusal}");
        for name in PIP_ALIASES {
            let option = format!("--{name}");
            let (accepted, stderr) = says(&["install", &option, "1", "--help"]);
            assert!(accepted, "{option}: {stderr}");
            let (_, stderr) = says(&["install", &option]);
            assert!(stderr.contains("requires 1 argument"), "{stderr}");
        }
    }

    #[test]
    fn the_installed_programs_name_the_same_options() {
        for (tool, variable, table) in TOOLS {
            let Some(program) = installed(variable) else {
                continue;
            };
            let help = text(&program, &["install", "--help"]);
            let numbers = text(&program, &["--version"]);
            let installed = numbers
                .split_whitespace()
                .map(version)
                .find(|numbers| numbers.len() > 1)
                .unwrap_or_default();
            let oldest = recorded(tool).into_iter().map(|option| option.first).min();
            let newest = recorded(tool).into_iter().map(|option| option.last).max();
            assert!(
                (oldest..=newest).contains(&Some(installed.clone())),
                "record the help text of {tool} {installed:?} with parity/options.py"
            );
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

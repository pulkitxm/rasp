use super::super::script::{BACKTICK_TEXT, Command};
use super::{Reports, RunStep, Sources, has_extension};
use regex::Regex;
use std::sync::LazyLock;

static YUM_VERSION: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[^$]*-[0-9][A-Za-z0-9+.:^_~\x01-]*$").ok());
static DNF_VERSION: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[^$]*-[0-9][A-Za-z0-9+.:^_~\x01*-]*$").ok());

const KNOWN: &str = "1\u{1}";
const DNF: [&str; 2] = ["dnf", "microdnf"];
const DNF_VALUES: [&str; 23] = [
    "R",
    "c",
    "comment",
    "config",
    "d",
    "debuglevel",
    "destdir",
    "disableplugin",
    "disablerepo",
    "downloaddir",
    "e",
    "enablerepo",
    "errorlevel",
    "exclude",
    "forcearch",
    "installroot",
    "randomwait",
    "releasever",
    "repo",
    "repofrompath",
    "repoid",
    "setopt",
    "x",
];

pub(super) fn check(sources: &Sources<'_>, reports: &mut Reports) {
    sources.report_commands(reports, "DL3008", |command| {
        is_apt_install(command) && !apt_pinned(command)
    });
    sources.report_commands(reports, "DL3014", |command| {
        is_apt_install(command) && !apt_answers(command)
    });
    sources.report_commands(reports, "DL3015", |command| {
        is_apt_install(command)
            && !command.has_flag(&["no-install-recommends"])
            && !command.has("APT::Install-Recommends=false")
    });
    sources.report_commands(reports, "DL3018", |command| {
        is_apk_add(command) && !apk_pinned(command)
    });
    sources.report_commands(reports, "DL3030", |command| {
        command.is(&["yum"])
            && command.has_any(&["install", "groupinstall", "localinstall"])
            && !command.has_flag(&["y", "assumeyes"])
    });
    sources.report_commands(reports, "DL3034", |command| {
        command.is(&["zypper"])
            && command.has_any(&[
                "install",
                "in",
                "remove",
                "rm",
                "patch",
                "source-install",
                "si",
            ])
            && !command.has_flag(&["y", "n", "no-confirm", "non-interactive"])
    });
    sources.report_commands(reports, "DL3035", |command| {
        command.is(&["zypper"]) && command.has_any(&["dist-upgrade", "dup"])
    });
    sources.report_commands(reports, "DL3037", |command| {
        is_zypper_install(command) && !zypper_pinned(command)
    });
    sources.report_commands(reports, "DL3038", |command| {
        command.is(&DNF)
            && command.has_any(&["install", "groupinstall", "localinstall"])
            && !command.has_flag(&["y", "assumeyes"])
    });
    versions(sources, reports);
    caches(sources, reports);
}

fn versions(sources: &Sources<'_>, reports: &mut Reports) {
    for step in sources.runs {
        let listed = |command: &Command| command.is(&["yum"]) || command.is(&DNF);
        let refers = |command: &Command| command.plain().iter().any(|word| word.contains('$'));
        let known = if step
            .commands
            .list
            .iter()
            .any(|command| listed(command) && refers(command))
        {
            sources.variables(step)
        } else {
            Vec::new()
        };
        let any = |refuses: &dyn Fn(&Command) -> bool| step.commands.list.iter().any(refuses);
        if any(&|command| command.is(&["yum"]) && !yum_pinned(command, &known)) {
            reports.push(("DL3033", step.line));
        }
        if any(&|command| command.is(&DNF) && !dnf_pinned(command, &known)) {
            reports.push(("DL3041", step.line));
        }
    }
}

fn caches(sources: &Sources<'_>, reports: &mut Reports) {
    for step in sources.runs {
        if keeps_apt_lists(step) && sources.kept(step) {
            reports.push(("DL3009", step.line));
        }
        let cached = step.mounts_cache(|target| target.trim_end_matches('/') == "/var/cache/apk");
        if !cached
            && step
                .commands
                .list
                .iter()
                .any(|command| is_apk_add(command) && !command.has_flag(&["no-cache"]))
        {
            reports.push(("DL3019", step.line));
        }
        if keeps(
            step,
            |command| command.is(&["yum"]) && command.has("install"),
            |command| cleans(command, "yum") || removes(command, "/var/cache/yum"),
        ) {
            reports.push(("DL3032", step.line));
        }
        let zypper_mounted = step.mounts_cache(|target| target.starts_with("/var/cache/zypp"));
        if !zypper_mounted
            && keeps(step, is_zypper_install, |command| {
                command.is(&["zypper"]) && command.has_any(&["clean", "cc"])
            })
        {
            reports.push(("DL3036", step.line));
        }
        let dnf_mounted = step.mounts_cache(|target| target.starts_with("/var/cache/libdnf5"));
        let kept = DNF.into_iter().any(|name| {
            keeps(
                step,
                |command| {
                    command.is(&[name])
                        && command.has_any(&["install", "reinstall", "upgrade", "upgrade-minimal"])
                },
                |command| cleans(command, name) || removes(command, "/var/cache/libdnf5"),
            )
        });
        if kept && !dnf_mounted {
            reports.push(("DL3040", step.line));
        }
    }
}

pub(super) fn keeps(
    step: &RunStep<'_>,
    installs: impl Fn(&Command) -> bool,
    cleans: impl Fn(&Command) -> bool,
) -> bool {
    let first = step.commands.list.iter().position(installs);
    let clean = step.commands.list.iter().position(cleans);
    first.is_some_and(|first| clean.is_none_or(|clean| clean < first))
}

fn cleans(command: &Command, name: &str) -> bool {
    command.is(&[name]) && command.has("clean") && command.has("all")
}

fn removes(command: &Command, folder: &str) -> bool {
    command.is(&["rm"])
        && command.has_flag(&["r", "R", "recursive"])
        && command.arguments.iter().any(|word| {
            word.strip_prefix(folder)
                .is_some_and(|rest| matches!(rest, "" | "/" | "/*"))
        })
}

fn is_apt_install(command: &Command) -> bool {
    command.is(&["apt-get"]) && command.has("install")
}

fn apt_pinned(command: &Command) -> bool {
    command
        .plain_without(&["t", "target-release"])
        .into_iter()
        .filter(|word| *word != "install")
        .all(|package| package.contains(['=', '/']) || has_extension(package, "deb"))
}

fn apt_answers(command: &Command) -> bool {
    let quiet = command.flags().filter(|flag| flag == "q").count();
    let long_quiet = command.flags().filter(|flag| flag == "quiet").count();
    command.has_flag(&["y", "yes", "assume-yes"])
        || quiet == 2
        || long_quiet == 2
        || command.arguments.iter().any(|word| word == "-q=2")
}

fn keeps_apt_lists(step: &RunStep<'_>) -> bool {
    let updates = step
        .commands
        .list
        .iter()
        .any(|command| command.is(&["apt-get", "apt"]) && command.has("update"));
    let lists = step.mounts_cache(|target| target.starts_with("/var/lib/apt/lists"));
    let both = step.mounts_cache(|target| target.trim_end_matches('/') == "/var/lib/apt")
        && step.mounts_cache(|target| target.trim_end_matches('/') == "/var/cache/apt");
    updates
        && !lists
        && !both
        && !step.commands.list.iter().any(|command| {
            removes(command, "/var/lib/apt/lists")
                || command.is(&["apt-get", "apt"]) && command.has_any(&["dist-clean", "distclean"])
        })
}

fn is_apk_add(command: &Command) -> bool {
    command.is(&["apk"]) && command.has("add")
}

fn apk_pinned(command: &Command) -> bool {
    command
        .plain_without(&["t", "virtual", "X", "repository"])
        .into_iter()
        .filter(|word| *word != "add")
        .all(|package| package.contains(['=', '~', '>', '<']) || has_extension(package, "apk"))
}

fn versioned(
    command: &Command,
    valued: &[&str],
    version: &LazyLock<Option<Regex>>,
    known: &[&str],
) -> bool {
    let words = command.plain_without(valued);
    if !words.contains(&"install") {
        return true;
    }
    words
        .into_iter()
        .filter(|word| *word != "install")
        .all(|package| {
            let package = with_known(package, known);
            !package.contains(BACKTICK_TEXT)
                && version
                    .as_ref()
                    .is_some_and(|version| version.is_match(&package))
                || package.contains('-')
                    && (package.contains(KNOWN) || has_extension(&package, "rpm"))
        })
}

fn with_known(package: &str, known: &[&str]) -> String {
    known.iter().fold(String::from(package), |package, name| {
        if package.contains('$') {
            package.replace(&format!("${{{name}}}"), KNOWN)
        } else {
            package
        }
    })
}

fn module_streams(words: &[&str]) -> Option<bool> {
    words.contains(&"module").then(|| {
        !words.contains(&"install")
            || words
                .iter()
                .filter(|word| !matches!(**word, "module" | "install"))
                .all(|word| word.contains(':'))
    })
}

fn yum_pinned(command: &Command, known: &[&str]) -> bool {
    module_streams(&command.plain()).unwrap_or_else(|| versioned(command, &[], &YUM_VERSION, known))
}

fn dnf_pinned(command: &Command, known: &[&str]) -> bool {
    let words = command.plain_without(&DNF_VALUES);
    module_streams(&words).unwrap_or_else(|| {
        words.contains(&"group") || versioned(command, &DNF_VALUES, &DNF_VERSION, known)
    })
}

fn is_zypper_install(command: &Command) -> bool {
    command.is(&["zypper"]) && command.has_any(&["install", "in"])
}

fn zypper_pinned(command: &Command) -> bool {
    command
        .plain()
        .into_iter()
        .filter(|word| !matches!(*word, "install" | "in"))
        .all(|package| package.contains(['=', '>', '<']) || has_extension(package, "rpm"))
}

use super::super::ast::{Kind, Pair};
use super::super::script::Command;
use super::packages::keeps;
use super::{Reports, Sources, has_extension, is_flag};

const PIP_VALUES: [&str; 27] = [
    "abi",
    "b",
    "build",
    "e",
    "editable",
    "extra-index-url",
    "f",
    "find-links",
    "i",
    "index-url",
    "implementation",
    "no-binary",
    "only-binary",
    "platform",
    "prefix",
    "progress-bar",
    "proxy",
    "python",
    "python-version",
    "root",
    "root-user-action",
    "src",
    "t",
    "target",
    "trusted-host",
    "upgrade-strategy",
    "c",
];

pub(super) fn check(sources: &Sources<'_>, reports: &mut Reports) {
    sources.report_commands(reports, "DL3013", |command| {
        pip_install(command, true).is_some_and(|arguments| !pip_pinned(&arguments))
    });
    sources.report_commands(reports, "DL3016", |command| {
        command.is(&["npm"]) && !npm_pinned(command)
    });
    sources.report_commands(reports, "DL3028", |command| {
        command.is(&["gem"]) && !gems_pinned(command)
    });
    sources.report_commands(reports, "DL3062", |command| {
        command.is(&["go"]) && !go_pinned(command)
    });
    sources.report_commands(reports, "DL3068", |command| {
        command.is(&["pecl"]) && !pecl_pinned(command)
    });
    sources.report_commands(reports, "DL3069", |command| {
        command.is(&["composer"]) && !composer_pinned(command)
    });
    yarn_cache(sources, reports);
    pip_cache(sources, reports);
}

fn is_versioned_name(name: &str, base: &str) -> bool {
    name.strip_prefix(base).is_some_and(|rest| {
        rest.is_empty()
            || rest.starts_with(|first: char| first.is_ascii_digit())
                && rest
                    .chars()
                    .all(|character| character.is_ascii_digit() || character == '.')
    })
}

fn pip_install(command: &Command, with_pipx: bool) -> Option<Command> {
    let mut arguments = command.arguments.as_slice();
    if is_versioned_name(&command.name, "python") {
        let start = arguments.windows(3).position(|words| {
            matches!(words, [flag, module, verb]
                if flag == "-m" && module == "pip" && verb == "install")
        })?;
        arguments = arguments.get(start + 2..)?;
    } else if !(is_versioned_name(&command.name, "pip") || with_pipx && command.name == "pipx") {
        return None;
    }
    let install = arguments.iter().position(|word| word == "install")?;
    let mut found = command.clone();
    found.arguments = arguments.get(install + 1..)?.to_vec();
    Some(found)
}

fn pip_pinned(install: &Command) -> bool {
    let listed = install.arguments.iter().any(|word| {
        let name = word.split('=').next().unwrap_or_default();
        matches!(name, "-r" | "--requirement")
    });
    if listed || install.has_flag(&["c", "constraint", "e", "editable"]) {
        return true;
    }
    let packages = install.plain_without(&PIP_VALUES);
    packages.contains(&".") || packages.into_iter().all(pip_package_pinned)
}

fn pip_package_pinned(package: &str) -> bool {
    const VERSIONS: [&str; 7] = ["==", ">=", "<=", ">", "<", "!=", "~="];
    const SOURCES: [&str; 5] = ["git+", "hg+", "svn+", "bzr+", "git://"];
    if SOURCES.iter().any(|source| package.starts_with(source)) {
        return package.contains('@');
    }
    package == "."
        || package.contains('/')
        || has_extension(package, "whl")
        || package.ends_with(".tar.gz")
        || VERSIONS.iter().any(|version| package.contains(version))
}

fn pip_cache(sources: &Sources<'_>, reports: &mut Reports) {
    let mut finals: Vec<bool> = Vec::new();
    let mut disabled = false;
    for (index, instruction) in sources.file.instructions.iter().enumerate() {
        match &instruction.kind {
            Kind::From(_) => {
                disabled = sources
                    .stage_of(index)
                    .and_then(|stage| sources.stages.get(stage))
                    .and_then(|stage| stage.namesake)
                    .and_then(|parent| finals.get(parent).copied())
                    .unwrap_or(false);
                finals.push(disabled);
            }
            Kind::Env(pairs) if pairs.iter().any(disables_pip_cache) => {
                disabled = true;
                if let Some(last) = finals.last_mut() {
                    *last = true;
                }
            }
            _ => {}
        }
        let Some(step) = sources.run_at(index) else {
            continue;
        };
        let mounted = step.mounts_cache(|target| target.contains("/.cache/pip"));
        let exported = step.commands.list.iter().any(exports_no_cache);
        let keeps_cache = step.commands.list.iter().any(|command| {
            pip_install(command, false).is_some()
                && !command.has_flag(&["no-cache-dir"])
                && !command
                    .assignments
                    .iter()
                    .any(|(name, value)| name == "PIP_NO_CACHE_DIR" && is_on(value))
        });
        if keeps_cache && !disabled && !mounted && !exported {
            reports.push(("DL3042", instruction.line));
        }
    }
}

fn is_on(value: &str) -> bool {
    matches!(
        value.to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

fn disables_pip_cache(pair: &Pair) -> bool {
    pair.key == "PIP_NO_CACHE_DIR" && is_on(&pair.value)
}

fn exports_no_cache(command: &Command) -> bool {
    command.is(&["export"])
        && command.arguments.iter().any(|word| {
            word.split_once('=')
                .is_some_and(|(name, value)| name == "PIP_NO_CACHE_DIR" && is_on(value))
        })
}

fn npm_pinned(command: &Command) -> bool {
    let words = command.plain_without(&["loglevel", "registry"]);
    if words.first() != Some(&"install") {
        return true;
    }
    words.into_iter().skip(1).all(|package| {
        const LOCAL: [&str; 4] = ["/", "./", "../", "~/"];
        const ARCHIVES: [&str; 3] = [".tgz", ".tar.gz", ".tar"];
        if package.starts_with("git") && package.contains(':') {
            return package.contains('#');
        }
        let name = package.strip_prefix('@').unwrap_or(package);
        LOCAL.iter().any(|prefix| package.starts_with(prefix))
            || ARCHIVES
                .iter()
                .any(|extension| package.ends_with(extension))
            || name.contains('@')
    })
}

fn gems_pinned(command: &Command) -> bool {
    if !command.has_any(&["install", "i"]) || command.has_flag(&["v", "version"]) {
        return true;
    }
    let mut words = command.arguments.iter().take_while(|word| *word != "--");
    while let Some(word) = words.next() {
        if is_flag(word) {
            if !word.contains('=') {
                let _ = words.next();
            }
        } else if !matches!(word.as_str(), "install" | "i") && !word.contains(':') {
            return false;
        }
    }
    true
}

fn go_pinned(command: &Command) -> bool {
    let words = command.plain();
    let Some((verb, packages)) = words.split_first() else {
        return true;
    };
    let count = match *verb {
        "install" | "get" => packages.len(),
        "run" => 1,
        _ => 0,
    };
    packages.iter().take(count).all(|package| {
        *package == "tool" && *verb != "run"
            || package.starts_with(['.', '/'])
            || package.contains('@') && !package.ends_with("@latest")
    })
}

fn pecl_pinned(command: &Command) -> bool {
    let words = command.plain_without(&["D"]);
    if words.first() != Some(&"install") {
        return true;
    }
    words.into_iter().skip(1).all(|package| {
        package.starts_with("http://")
            || package.starts_with("https://")
            || has_extension(package, "tgz")
            || package
                .split('-')
                .skip(1)
                .any(|part| part.starts_with(|first: char| first.is_ascii_digit() || first == '$'))
    })
}

fn composer_pinned(command: &Command) -> bool {
    let words = command.plain();
    if !command.has_any(&["require", "update", "upgrade", "u", "r"]) {
        return true;
    }
    words.iter().enumerate().all(|(index, package)| {
        if !package.contains('/') {
            return true;
        }
        let name = package.split("://").last().unwrap_or(package);
        let version = name.split_once([':', '=']).map(|(_, version)| version);
        version.map_or_else(
            || {
                words
                    .get(index + 1)
                    .is_some_and(|next| !next.contains('/') && *next != "*")
            },
            |version| !version.is_empty() && version != "*",
        )
    })
}

fn yarn_cache(sources: &Sources<'_>, reports: &mut Reports) {
    for step in sources.runs {
        let mounted = step.mounts_cache(|target| target.contains("/.cache/yarn"));
        let kept = keeps(
            step,
            |command| command.is(&["yarn"]) && command.has("install"),
            |command| command.is(&["yarn"]) && command.has("cache") && command.has("clean"),
        );
        if kept && !mounted && sources.kept(step) {
            reports.push(("DL3060", step.line));
        }
    }
}

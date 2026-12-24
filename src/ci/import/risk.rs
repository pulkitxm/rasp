use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use super::shell::{Command, commands, joined, program};
use super::targets;

struct Risk {
    programs: &'static [&'static str],
    any: &'static [&'static str],
    why: &'static str,
}

const KNOWN_LATE: &str = "runs a script that is only known while it runs";
const PUBLISHES: &str = "publishes or deploys";
const SYSTEM: &str = "changes the system, install what it needs yourself";
const TOOLCHAIN: &str = "changes which toolchain is installed";
const TOOL: &str = "installs a tool, install it yourself";
const CLEANS: &str = "throws away what the build has cached";
const INSTALLS: &[&str] = &[SYSTEM, TOOLCHAIN, TOOL, CLEANS];
const DATABASE: &str = "changes a database";
const WORK_TREE: &str = "changes the git repository or its settings";

const RISKS: &[Risk] = &[
    Risk {
        programs: &[
            "npm",
            "pnpm",
            "yarn",
            "bun",
            "lerna",
            "changeset",
            "changesets",
            "cargo",
            "poetry",
            "uv",
            "flit",
            "hatch",
            "pdm",
            "gem",
            "mvn",
            "mvnw",
            "gradle",
            "gradlew",
            "dotnet",
            "nuget",
            "dart",
            "flutter",
            "nx",
            "turbo",
            "rush",
            "vsce",
            "ovsx",
            "make",
            "just",
            "task",
            "mix",
            "rake",
        ],
        any: &[
            "publish",
            "unpublish",
            "deploy",
            "push",
            "release",
            "dist-tag",
            "publishToMavenCentral",
            "publishPlugins",
            "hex.publish",
            "nuget",
        ],
        why: PUBLISHES,
    },
    Risk {
        programs: &["docker", "podman", "buildah"],
        any: &["push", "--push", "login"],
        why: PUBLISHES,
    },
    Risk {
        programs: &["helm", "crane", "cosign", "skopeo"],
        any: &[
            "push",
            "login",
            "copy",
            "sign",
            "install",
            "upgrade",
            "uninstall",
        ],
        why: PUBLISHES,
    },
    Risk {
        programs: &["twine"],
        any: &["upload"],
        why: PUBLISHES,
    },
    Risk {
        programs: &[
            "terraform",
            "tofu",
            "terragrunt",
            "pulumi",
            "cdk",
            "serverless",
            "sls",
            "sst",
        ],
        any: &["apply", "destroy", "up", "deploy", "import", "remove"],
        why: PUBLISHES,
    },
    Risk {
        programs: &[
            "semantic-release",
            "standard-version",
            "release-please",
            "np",
            "release-it",
            "kubectl",
            "aws",
            "gcloud",
            "gsutil",
            "az",
            "fly",
            "flyctl",
            "vercel",
            "netlify",
            "wrangler",
            "firebase",
            "heroku",
            "gh",
            "glab",
            "hub",
            "ssh",
            "scp",
            "sftp",
            "rsync",
            "ansible-playbook",
            "eas",
            "fastlane",
            "gh-pages",
            "surge",
            "railway",
            "sentry-cli",
        ],
        any: &[],
        why: PUBLISHES,
    },
    Risk {
        programs: &["goreleaser"],
        any: &["release", "publish"],
        why: PUBLISHES,
    },
    Risk {
        programs: &[
            "codecov",
            "coveralls",
            "codacy-coverage-reporter",
            "sonar-scanner",
            "percy",
        ],
        any: &[],
        why: "uploads results to a service",
    },
    Risk {
        programs: &[
            "sudo",
            "doas",
            "apt",
            "apt-get",
            "yum",
            "dnf",
            "apk",
            "pacman",
            "zypper",
            "brew",
            "port",
            "choco",
            "winget",
            "scoop",
            "snap",
            "systemctl",
            "service",
            "launchctl",
            "chown",
            "mount",
            "useradd",
            "xcode-select",
            "corepack",
            "shutdown",
            "reboot",
            "security",
            "defaults",
        ],
        any: &[],
        why: SYSTEM,
    },
    Risk {
        programs: &["npm", "pnpm", "yarn", "bun"],
        any: &["-g", "--global", "global", "login", "adduser"],
        why: SYSTEM,
    },
    Risk {
        programs: &[
            "npm", "pnpm", "yarn", "bun", "pip", "pip3", "poetry", "bundle",
        ],
        any: &["config", "set-version"],
        why: "changes the settings of a tool",
    },
    Risk {
        programs: &[
            "rustup", "nvm", "fnm", "pyenv", "rbenv", "asdf", "mise", "sdk", "volta",
        ],
        any: &[],
        why: TOOLCHAIN,
    },
    Risk {
        programs: &["docker", "docker-compose", "podman"],
        any: &["down", "rm", "rmi", "prune", "kill", "stop"],
        why: "removes containers or their data",
    },
    Risk {
        programs: &[
            "psql",
            "mysql",
            "mongo",
            "mongosh",
            "redis-cli",
            "sqlcmd",
            "dropdb",
            "createdb",
        ],
        any: &[],
        why: DATABASE,
    },
    Risk {
        programs: &[
            "prisma",
            "manage.py",
            "artisan",
            "alembic",
            "knex",
            "sequelize",
            "typeorm",
            "flyway",
            "liquibase",
            "dbmate",
            "diesel",
        ],
        any: &[
            "migrate",
            "migration",
            "push",
            "deploy",
            "flush",
            "upgrade",
            "downgrade",
            "reset",
            "update",
            "up",
            "down",
            "fresh",
            "seed",
            "drop",
        ],
        why: DATABASE,
    },
    Risk {
        programs: &["playwright"],
        any: &["--with-deps", "install-deps"],
        why: SYSTEM,
    },
    Risk {
        programs: &["go"],
        any: &["-w"],
        why: "changes the settings of a tool",
    },
    Risk {
        programs: &[
            "sqlx",
            "mix",
            "sequelize-cli",
            "drizzle-kit",
            "supabase",
            "goose",
            "atlas",
        ],
        any: &[
            "drop",
            "reset",
            "migrate",
            "push",
            "ecto.drop",
            "ecto.reset",
            "ecto.setup",
            "ecto.migrate",
            "up",
            "down",
            "apply",
        ],
        why: DATABASE,
    },
    Risk {
        programs: &[
            "setup.py", "mkdocs", "sbt", "helmfile", "oc", "expo", "convex", "mike",
        ],
        any: &[
            "upload",
            "register",
            "gh-deploy",
            "ci-release",
            "publish",
            "publishSigned",
            "release",
            "sonatypeBundleRelease",
            "apply",
            "sync",
            "destroy",
            "deploy",
            "update",
        ],
        why: PUBLISHES,
    },
    Risk {
        programs: &["crontab"],
        any: &[],
        why: SYSTEM,
    },
    Risk {
        programs: &["composer"],
        any: &["global"],
        why: SYSTEM,
    },
    Risk {
        programs: &["conda", "mamba", "micromamba"],
        any: &["install", "create", "update", "remove", "config"],
        why: SYSTEM,
    },
    Risk {
        programs: &["killall", "pkill"],
        any: &[],
        why: STOPS,
    },
    Risk {
        programs: &["rails", "rake", "prisma", "artisan"],
        any: &[
            "db:drop",
            "db:reset",
            "db:setup",
            "db:schema:load",
            "reset",
            "migrate:fresh",
        ],
        why: DATABASE,
    },
    Risk {
        programs: &["pre-commit", "husky", "lefthook"],
        any: &["install"],
        why: WORK_TREE,
    },
    Risk {
        programs: &["npm", "pnpm", "yarn", "bun"],
        any: &["link"],
        why: SYSTEM,
    },
    Risk {
        programs: &["dotnet", "uv", "pip", "pip3"],
        any: &[
            "-g",
            "--global",
            "--system",
            "--user",
            "--break-system-packages",
        ],
        why: SYSTEM,
    },
    Risk {
        programs: &["cargo"],
        any: &["clean"],
        why: CLEANS,
    },
    Risk {
        programs: &["cargo", "go", "pipx", "gem"],
        any: &["install", "binstall"],
        why: TOOL,
    },
];

const RUNS_RASP: &str = "already runs a rasp pipeline";

const STOPS: &str = "stops programs on your machine";
const LOSES: &str = "deletes files outside a named folder of the project";
const OUTSIDE: &str = "writes outside the project";
const SETTINGS: &str = "overwrites settings that may be your own";
const FROM_THE_NETWORK: &str = "runs a script from the network, install what it needs yourself";
const TRACKED: &str = "changes files that are in git";
const DEEPEST: usize = 40;

#[derive(Debug, Default)]
struct Seen {
    visited: BTreeSet<(PathBuf, String)>,
    reads_more_than_files: bool,
}

type Place = (PathBuf, bool);

#[derive(Debug, Clone, Default)]
pub(super) struct Project {
    root: Option<PathBuf>,
    dir: PathBuf,
    depth: usize,
    is_elsewhere: bool,
    before: Option<Place>,
    pushed: Vec<Place>,
    seen: Rc<RefCell<Seen>>,
}

const ROOTS: &[&str] = &[
    "$RASP_ROOT",
    "${RASP_ROOT}",
    "$GITHUB_WORKSPACE",
    "${GITHUB_WORKSPACE}",
    "$CI_PROJECT_DIR",
    "${CI_PROJECT_DIR}",
];

impl Project {
    pub(super) fn at(root: &Path, dir: Option<&str>) -> Self {
        Self {
            root: Some(root.to_path_buf()),
            dir: dir.map_or_default(PathBuf::from),
            ..Self::default()
        }
    }

    fn path(&self, name: &str) -> Option<PathBuf> {
        let root = self.root.as_ref().filter(|_| !self.is_elsewhere)?;
        Some(root.join(&self.dir).join(name))
    }

    pub(super) fn enter(&mut self, dir: &str) {
        let inside = ROOTS.iter().find_map(|root| dir.strip_prefix(root));
        if inside.is_some() {
            self.dir = PathBuf::new();
            self.is_elsewhere = false;
        }
        let dir = inside.map_or(dir, |rest| rest.trim_start_matches('/'));
        if dir.starts_with(['/', '~', '$', '%']) {
            self.is_elsewhere = true;
            return;
        }
        for part in dir.split('/') {
            match part {
                "" | "." => {}
                ".." => self.is_elsewhere |= !self.dir.pop(),
                part => self.dir.push(part),
            }
        }
    }

    fn change_folder(&mut self, words: &[String]) {
        let Some((verb, rest)) = words.split_first() else {
            return;
        };
        let here = (self.dir.clone(), self.is_elsewhere);
        let given = rest.iter().find(|word| *word == "-" || !is_flag(word));
        let back = match (verb.as_str(), given.map(String::as_str)) {
            ("popd", _) => self.pushed.pop(),
            ("cd", Some("-")) => self.before.take(),
            ("cd" | "pushd", Some(dir)) => {
                if verb == "pushd" {
                    self.pushed.push(here.clone());
                }
                self.enter(dir);
                None
            }
            ("cd", None) => Some((PathBuf::new(), true)),
            _ => return,
        };
        if let Some((dir, is_elsewhere)) = back {
            self.dir = dir;
            self.is_elsewhere = is_elsewhere;
        }
        self.before = Some(here);
    }

    pub(super) fn deeper(&self) -> Self {
        Self {
            depth: self.depth + 1,
            ..self.clone()
        }
    }

    pub(super) fn first_visit(&self, what: &str) -> bool {
        self.seen
            .borrow_mut()
            .visited
            .insert((self.dir.clone(), what.to_owned()))
    }

    fn git(&self, args: &[&str]) -> Vec<String> {
        let root = self.root.as_deref();
        root.map_or_default(|root| crate::hooks::git::paths(root, args).unwrap_or_default())
    }

    fn is_tracked(&self, name: &str) -> bool {
        let (Some(root), Some(path)) = (&self.root, self.path(name)) else {
            return false;
        };
        let Ok(inside) = path.strip_prefix(root) else {
            return false;
        };
        let inside = inside.to_string_lossy().replace('\\', "/");
        let inside = parts(&inside).join("/");
        if inside.is_empty() || name.starts_with('$') || inside.contains('\0') {
            return false;
        }
        let listed = |folder: &str| {
            let mut args = vec!["ls-files", "-z", "--"];
            args.extend((!folder.is_empty()).then_some(folder));
            self.git(&args)
        };
        if !inside.contains(['*', '?', '[', '{', '$']) {
            return !listed(&inside).is_empty();
        }
        let fixed: Vec<&str> = inside
            .split('/')
            .take_while(|part| !part.contains(['*', '?', '[', '{', '$']))
            .collect();
        let files = listed(&fixed.join("/"));
        let pattern = globset::GlobBuilder::new(&with_stars(&inside))
            .literal_separator(true)
            .build()
            .map(|glob| glob.compile_matcher());
        pattern.map_or(!files.is_empty(), |pattern| {
            files.iter().any(|file| {
                Path::new(file)
                    .ancestors()
                    .any(|part| pattern.is_match(part))
            })
        })
    }

    fn is_ignored(&self, name: &str) -> bool {
        let (Some(root), Some(path)) = (&self.root, self.path(name)) else {
            return false;
        };
        path.strip_prefix(root).is_ok_and(|inside| {
            let inside = inside.to_string_lossy();
            !inside.is_empty()
                && crate::hooks::git::succeeds(root, &["check-ignore", "-q", "--", &inside])
        })
    }

    fn may_be_your_settings(&self, target: &str, is_copied: bool) -> bool {
        let ending = Path::new(target).extension().and_then(|end| end.to_str());
        let is_settings = ending.is_some_and(|ending| {
            SETTINGS_FILES.contains(&ending) || is_copied && matches!(ending, "json" | "xml")
        });
        is_settings
            && !target
                .split('/')
                .any(|part| super::GENERATED.contains(&part))
            && (is_copied || self.path(target).is_some_and(|path| path.is_file()))
            && self.is_ignored(target)
    }

    pub(super) fn script(&self, name: &str) -> Option<String> {
        if name.contains('$') {
            return None;
        }
        std::fs::read_to_string(self.path(name)?).ok()
    }

    fn npm_scripts(&self) -> serde_json::Map<String, serde_json::Value> {
        self.script("package.json")
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
            .and_then(|mut package| match package.get_mut("scripts")?.take() {
                serde_json::Value::Object(scripts) => Some(scripts),
                _ => None,
            })
            .unwrap_or_default()
    }

    fn packages(&self) -> Vec<Self> {
        self.git(&["ls-files", "-z"])
            .iter()
            .filter_map(|file| file.strip_suffix("package.json"))
            .filter(|dir| dir.is_empty() || dir.ends_with('/'))
            .map(|dir| Self {
                dir: PathBuf::from(dir.trim_end_matches('/')),
                is_elsewhere: false,
                ..self.deeper()
            })
            .collect()
    }

    fn risk_of_npm_script(&self, name: &str) -> Option<String> {
        let scripts = self.npm_scripts();
        let wanted = globset::Glob::new(name).ok()?.compile_matcher();
        scripts
            .keys()
            .filter(|known| wanted.is_match(known))
            .flat_map(|name| [format!("pre{name}"), name.clone(), format!("post{name}")])
            .filter(|name| self.first_visit(&format!("npm:{name}")))
            .filter_map(|name| scripts.get(&name)?.as_str())
            .find_map(|text| risk_in(text, &self.deeper()))
    }
}

fn parts(path: &str) -> Vec<&str> {
    path.split('/')
        .filter(|part| !matches!(*part, "" | "."))
        .collect()
}

fn with_stars(text: &str) -> String {
    let mut pattern = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '$' {
            pattern.push(c);
            continue;
        }
        pattern.push('*');
        if chars.next_if_eq(&'{').is_some() {
            while chars.next_if(|c| *c != '}').is_some() {}
            _ = chars.next();
        } else {
            while chars
                .next_if(|c| c.is_ascii_alphanumeric() || *c == '_')
                .is_some()
            {}
        }
    }
    pattern
}

fn is_flag(word: &str) -> bool {
    word.starts_with('-') && word.len() > 1
}

fn plain(words: &[String]) -> impl Iterator<Item = &String> {
    words.iter().filter(|word| !is_flag(word))
}

fn removes_too_much(targets: &[&String]) -> bool {
    let takes_git = |part: &str| {
        part.contains(['*', '?', '[', '{'])
            && globset::Glob::new(part).map_or(true, |glob| glob.compile_matcher().is_match(".git"))
    };
    targets.iter().any(|target| {
        let target = target.trim_end_matches('/');
        let first = parts(target).first().copied().unwrap_or_default();
        target.is_empty()
            || matches!(target, "." | "*" | "./*" | "~")
            || target.starts_with(['/', '~', '$', '%', '\\', '{'])
            || target.split('/').any(|part| matches!(part, ".git" | ".."))
            || target.get(1..2) == Some(":")
            || takes_git(first)
    })
}

const SCRATCH: &[&str] = &[
    "/dev/null",
    "/dev/std",
    "/dev/tty",
    "/dev/fd/",
    "/dev/shm/",
    "/tmp/",
    "$RUNNER_TEMP",
    "${RUNNER_TEMP",
    "$TMPDIR",
    "${TMPDIR",
    "$GITHUB_",
    "${GITHUB_",
];

const SETTINGS_FILES: &[&str] = &[
    "yml",
    "yaml",
    "toml",
    "ini",
    "env",
    "conf",
    "cfg",
    "properties",
    "php",
    "rb",
    "local",
    "key",
    "pem",
    "tfvars",
    "sqlite",
    "sqlite3",
    "db",
];

const OWN_SETTINGS: &[&str] = &[
    ".env",
    ".envrc",
    ".npmrc",
    ".netrc",
    ".pypirc",
    ".yarnrc",
    "local.settings.json",
];

const TEMPLATES: &[&str] = &["example", "sample", "template", "dist", "default"];

fn has_part(name: &str, parts: &[&str]) -> bool {
    name.to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|part| parts.contains(&part))
}

fn is_outside(target: &str) -> bool {
    target.starts_with(['/', '~', '%', '\\'])
        || target.starts_with("$HOME")
        || target.starts_with("${HOME")
        || target.split('/').any(|part| part == "..")
        || target.get(1..2) == Some(":")
}

fn risk_of_writing(target: &str, project: &Project) -> Option<&'static str> {
    if SCRATCH.iter().any(|scratch| target.starts_with(scratch)) {
        return None;
    }
    if is_outside(target) {
        return Some(OUTSIDE);
    }
    let name = program(target);
    let is_settings = OWN_SETTINGS.contains(&name)
        || name
            .strip_prefix(".env.")
            .is_some_and(|rest| !has_part(rest, TEMPLATES));
    if is_settings {
        return Some(SETTINGS);
    }
    if project.may_be_your_settings(target, false) {
        return Some(SETTINGS);
    }
    project.is_tracked(target).then_some(TRACKED)
}

fn edits_in_place(name: &str, words: &[String]) -> bool {
    matches!(name, "sed" | "gsed" | "perl")
        && words.iter().any(|word| {
            let flags = word.strip_prefix('-').unwrap_or_default();
            let before = flags.split('i').next().unwrap_or_default();
            word.starts_with("--in-place")
                || flags.contains('i') && before.chars().all(|c| "nErsuzpla0w".contains(c))
        })
}

fn edits_sources(name: &str, words: &[String]) -> bool {
    let has = |flags: &[&str]| {
        words.iter().any(|word| {
            let is_unknown =
                word.starts_with('$') && flags.iter().any(|flag| flag.contains("check"));
            is_unknown || flags.contains(&word.split('=').next().unwrap_or_default())
        })
    };
    let verb = plain(words).next().map_or("", String::as_str);
    match name {
        "prettier" => has(&["--write", "-w"]),
        "eslint" | "stylelint" | "oxlint" | "tslint" | "standard" | "xo" => has(&["--fix"]),
        "rubocop" => has(&["-a", "-A", "--autocorrect", "--autocorrect-all"]),
        "biome" => has(&["--write", "--apply", "--fix", "--apply-unsafe"]),
        "ruff" => {
            has(&["--fix", "--unsafe-fixes"]) || verb == "format" && !has(&["--check", "--diff"])
        }
        "black" | "isort" => {
            !words.is_empty()
                && !has(&[
                    "--check",
                    "--check-only",
                    "--diff",
                    "-c",
                    "--version",
                    "--help",
                ])
        }
        "gofmt" | "goimports" | "gofumpt" => has(&["-w"]),
        "rustfmt" => !has(&["--check", "--version"]),
        "rasp" => verb == "fmt" && !has(&["--check", "--diff"]) || has(&["--fix"]),
        "cargo" => match verb {
            "fmt" => !has(&["--check", "--version"]),
            "fix" | "update" | "add" | "remove" | "upgrade" => true,
            "clippy" => has(&["--fix"]),
            _ => false,
        },
        "npm" | "pnpm" | "yarn" | "bun" => matches!(
            verb,
            "update" | "upgrade" | "up" | "add" | "remove" | "uninstall" | "dedupe"
        ),
        "go" => match verb {
            "fmt" | "get" | "fix" => true,
            "mod" => words
                .iter()
                .any(|word| matches!(word.as_str(), "tidy" | "vendor" | "edit")),
            _ => false,
        },
        "dotnet" => verb == "format" && !has(&["--verify-no-changes"]),
        "terraform" | "tofu" => verb == "fmt" && !has(&["-check", "--check"]),
        "swiftformat" => !has(&["--lint", "--dryrun"]),
        _ => false,
    }
}

fn risk_to_the_machine(command: &Command) -> Option<&'static str> {
    let (first, rest) = command.words.split_first()?;
    let has = |wanted: &[&str]| rest.iter().any(|word| wanted.contains(&word.as_str()));
    match program(first) {
        "kill" if command.through_xargs || has(&["$"]) => Some(STOPS),
        "fuser" if has(&["-k"]) => Some(STOPS),
        "npm" | "pnpm" | "yarn" | "bun" | "pip" | "pip3" | "go"
            if has(&["cache", "clean"]) && has(&["clean", "clear", "purge"]) =>
        {
            Some(CLEANS)
        }
        "pnpm" if has(&["store"]) && has(&["prune"]) => Some(CLEANS),
        "npm" if has(&["--location=global"]) => Some(SYSTEM),
        "cmake" if has(&["--install"]) => Some(SYSTEM),
        _ => None,
    }
}

fn short_flags(words: &[String], wanted: &[char]) -> Option<(char, String)> {
    const TAKE_A_VALUE: &str = "HAuebcwmxKrCEyYzPQtDh";
    for (at, word) in words.iter().enumerate() {
        let Some(flags) = word.strip_prefix('-').filter(|rest| !rest.starts_with('-')) else {
            continue;
        };
        for (index, flag) in flags.char_indices() {
            if wanted.contains(&flag) {
                let rest = flags.get(index + flag.len_utf8()..).unwrap_or_default();
                let value = if rest.is_empty() {
                    words.get(at + 1).cloned().unwrap_or_default()
                } else {
                    rest.to_owned()
                };
                return Some((flag, value));
            }
            if TAKE_A_VALUE.contains(flag) || "oXdFT".contains(flag) {
                break;
            }
        }
    }
    None
}

fn saved_to<'a>(name: &str, words: &'a [String]) -> Option<Cow<'a, str>> {
    let long = match name {
        "curl" => after_flag(words, &["--output"]),
        "wget" => after_flag(words, &["-O", "--output-document", "-qO"]),
        _ => return None,
    };
    long.map(|file| Cow::Borrowed(file.as_str())).or_else(|| {
        (name == "curl")
            .then(|| short_flags(words, &['o']))
            .flatten()
            .map(|(_, file)| Cow::Owned(file))
    })
}

fn after_flag<'a>(words: &'a [String], flags: &[&str]) -> Option<&'a String> {
    let at = words
        .iter()
        .position(|word| flags.contains(&word.as_str()))?;
    words.get(at + 1)
}

fn sends(words: &[String]) -> bool {
    let is_local = words
        .iter()
        .any(|word| word.contains("localhost") || word.contains("127.0.0.1"));
    let method = after_flag(words, &["--request"])
        .cloned()
        .or_else(|| short_flags(words, &['X']).map(|(_, method)| method));
    let has_body = short_flags(words, &['d', 'F', 'T']).is_some()
        || words.iter().any(|word| {
            [
                "--upload-file",
                "--json",
                "--form",
                "--data",
                "--post-",
                "--body-",
                "--method=",
            ]
            .iter()
            .any(|flag| word.starts_with(flag))
        });
    !is_local
        && (has_body || method.is_some_and(|method| !matches!(method.as_str(), "GET" | "HEAD")))
}

fn risk_of_files(name: &str, words: &[String], project: &Project) -> Option<&'static str> {
    let given: Vec<&String> = plain(words).collect();
    let changes_files = matches!(
        name,
        "rm" | "rmdir" | "unlink" | "rimraf" | "shred" | "truncate" | "cp" | "mv" | "ln" | "tee"
    );
    let edits = edits_in_place(name, words);
    let changes_files = changes_files || edits;
    if changes_files && name != "tee" {
        let is_unknown = given.iter().any(|word| {
            word.starts_with('$') && !SCRATCH.iter().any(|scratch| word.starts_with(scratch))
        });
        if is_unknown {
            return Some("changes files whose names are only known while it runs");
        }
    }
    if project.is_elsewhere && changes_files {
        return Some(OUTSIDE);
    }
    let writes = |target: &String| risk_of_writing(target, project);
    match name {
        "rm" | "rmdir" | "del" | "Remove-Item" | "unlink" | "rimraf" | "shred" | "truncate" => {
            if removes_too_much(&given) {
                return Some(LOSES);
            }
            given.into_iter().find_map(writes)
        }
        "cp" | "mv" | "ln" | "install" | "Copy-Item" | "Move-Item" => {
            let (last, sources) = given.split_last()?;
            let is_folder = project.path(last).is_some_and(|path| path.is_dir())
                || last.ends_with('/')
                || last.as_str() == ".";
            let mut targets: Vec<String> = if is_folder {
                sources
                    .iter()
                    .map(|source| format!("{}/{}", last.trim_end_matches('/'), program(source)))
                    .collect()
            } else {
                vec![(*last).clone()]
            };
            if name == "mv" || name == "Move-Item" {
                targets.extend(sources.iter().map(|source| (*source).clone()));
            }
            let from_a_template = sources
                .iter()
                .any(|source| has_part(program(source), TEMPLATES));
            targets
                .iter()
                .find_map(writes)
                .or_else(|| {
                    targets
                        .iter()
                        .any(|target| project.may_be_your_settings(target, true))
                        .then_some(SETTINGS)
                })
                .or_else(|| (from_a_template && !is_folder).then_some(SETTINGS))
        }
        "tee" | "mkdir" | "touch" if name != "tee" => given
            .into_iter()
            .any(|target| is_outside(target) && writes(target).is_some())
            .then_some(OUTSIDE),
        "tee" => given.into_iter().find_map(writes),
        "sed" | "gsed" | "perl" if edits => {
            let has_script = words
                .iter()
                .any(|word| matches!(word.as_str(), "-e" | "-f" | "--expression" | "--file"));
            given
                .into_iter()
                .skip(usize::from(!has_script))
                .find_map(writes)
        }
        "chmod" | "chgrp" => given
            .iter()
            .skip(1)
            .any(|target| is_outside(target))
            .then_some(OUTSIDE),
        "tar" | "unzip" | "bsdtar" => after_flag(words, &["-C", "--directory", "-d"])
            .filter(|target| is_outside(target))
            .and_then(writes),
        "dd" => words
            .iter()
            .find_map(|word| word.strip_prefix("of="))
            .and_then(|target| risk_of_writing(target, project)),
        "curl" | "wget" if sends(words) => Some("sends data to a service"),
        "curl" | "wget" => saved_to(name, words).and_then(|file| risk_of_writing(&file, project)),
        _ => None,
    }
}

fn risk_of_find(words: &[String], project: &Project) -> Option<String> {
    let at = words
        .iter()
        .position(|word| matches!(word.as_str(), "-exec" | "-execdir" | "-ok"));
    let run = at.map(|at| words.get(at + 1..).unwrap_or_default().to_vec());
    let removes = words.iter().any(|word| word == "-delete")
        || run.as_ref().is_some_and(|run| {
            rewrites(run)
                || run
                    .first()
                    .is_some_and(|word| matches!(program(word), "rm" | "unlink" | "shred"))
        });
    if removes {
        let folders: Vec<&String> = words.iter().take_while(|word| !is_flag(word)).collect();
        let is_wide = folders.is_empty()
            || removes_too_much(&folders)
            || folders.iter().any(|folder| project.is_tracked(folder));
        return is_wide.then(|| LOSES.to_owned());
    }
    let inner = Command {
        words: run?,
        ..Command::default()
    };
    risk_of(&inner, project)
}

const SHELLS: &[&str] = &["sh", "bash", "zsh", "dash", "ksh"];
const INTERPRETERS: &[&str] = &[
    "node", "python", "python3", "ruby", "perl", "deno", "tsx", "ts-node", "php", "pwsh", "source",
    ".",
];
const DEPLOYS: &[&str] = &["deploy", "deployment", "publish"];

pub(super) fn is_release(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let mut parts = lower.split(|c: char| !c.is_ascii_alphanumeric());
    parts.next() == Some("release") || has_part(name, DEPLOYS)
}

fn risk_of_script(words: &[String], project: &Project) -> Option<String> {
    let first = words.first()?;
    let name = program(first);
    let is_shell = SHELLS.contains(&name);
    if is_shell && words.get(1..)?.iter().all(|word| is_flag(word)) {
        return Some(KNOWN_LATE.to_owned());
    }
    if is_shell
        && let Some(at) = words.iter().position(|word| {
            word.starts_with('-') && !word.starts_with("--") && word.ends_with('c')
        })
    {
        let script = words.get(at + 1)?;
        if script.trim_start().starts_with(['$', '`']) {
            return Some(KNOWN_LATE.to_owned());
        }
        return risk_in(script, &project.deeper());
    }
    let file = if is_shell || INTERPRETERS.contains(&name) {
        plain(words.get(1..)?).next()?
    } else if first.contains('/')
        || Path::new(first)
            .extension()
            .is_some_and(|ending| ending == "sh")
    {
        first
    } else {
        return None;
    };
    let after: Vec<String> = words
        .iter()
        .skip_while(|word| *word != file)
        .skip(1)
        .cloned()
        .collect();
    if let Some(why) = known_risk(program(file), &after) {
        return Some(why.to_owned());
    }
    if is_release(program(file)) {
        return Some(PUBLISHES.to_owned());
    }
    if name == "node"
        && let Some(script) = after_flag(words, &["--run"])
    {
        return project.risk_of_npm_script(script);
    }
    let text = project
        .script(file)
        .filter(|_| project.first_visit(&format!("file:{file}")))?;
    let is_shell_script = is_shell
        || Path::new(file)
            .extension()
            .is_some_and(|ending| SHELLS.iter().any(|shell| ending == *shell))
        || text.lines().next().is_some_and(|line| {
            line.starts_with("#!") && SHELLS.iter().any(|shell| line.trim_end().ends_with(shell))
        });
    let why = is_shell_script.then(|| risk_in(&text, &project.deeper()))??;
    Some(format!("runs {why}"))
}

fn risk_of_npm(name: &str, rest: &[String], project: &Project) -> Option<String> {
    const TAKE_A_VALUE: &[&str] = &[
        "--filter",
        "-F",
        "-w",
        "--workspace",
        "--scope",
        "--loglevel",
    ];
    const FOLDER: &[&str] = &["--prefix", "-C", "--dir", "--cwd"];
    const EVERYWHERE: &[&str] = &["-r", "--recursive", "--workspaces", "-ws", "-A", "--all"];
    let mut project = project.deeper();
    let mut words: Vec<&str> = Vec::new();
    let mut is_everywhere = matches!(name, "turbo" | "nx" | "lerna");
    let mut given = rest.iter().map(String::as_str);
    while let Some(word) = given.next() {
        let (flag, value) = word
            .split_once('=')
            .map_or((word, None), |(flag, value)| (flag, Some(value)));
        if FOLDER.contains(&flag) {
            project.enter(value.or_else(|| given.next()).unwrap_or_default());
        } else if TAKE_A_VALUE.contains(&flag) {
            is_everywhere |= flag != "--loglevel";
            if value.is_none() {
                _ = given.next();
            }
        } else if word == "workspace" {
            is_everywhere = true;
            _ = given.next();
        } else if matches!(word, "workspaces" | "foreach") || EVERYWHERE.contains(&word) {
            is_everywhere = true;
        } else if !word.starts_with('-') {
            words.push(word);
        }
    }
    let scripts: &[&str] = match (name, words.as_slice()) {
        ("run-s" | "run-p" | "npm-run-all" | "turbo", names)
        | ("lerna" | "nx", ["run" | "run-many", names @ ..]) => names,
        (_, ["run" | "run-script", script, ..]) => std::slice::from_ref(script),
        ("npm" | "pnpm" | "yarn" | "bun", ["test" | "t", ..]) => &["test"],
        ("npm" | "pnpm" | "yarn", [verb @ ("start" | "stop" | "restart"), ..])
        | ("pnpm" | "yarn", [verb, ..]) => std::slice::from_ref(verb),
        _ => return None,
    };
    let places = if is_everywhere {
        project.packages()
    } else {
        vec![project]
    };
    let why = places
        .iter()
        .flat_map(|place| scripts.iter().map(move |script| (place, *script)))
        .find_map(|(place, script)| place.risk_of_npm_script(script))?;
    Some(format!("runs {why}"))
}

const CARGO_BUILDS: &[&str] = &[
    "bench", "build", "check", "clippy", "doc", "fmt", "hack", "nextest", "test",
];

fn first_word(words: &[String]) -> Option<&str> {
    words
        .iter()
        .map(String::as_str)
        .find(|word| !word.starts_with(['+', '-']))
}

fn known_risk(name: &str, rest: &[String]) -> Option<&'static str> {
    let is_script = matches!(rest.first().map(String::as_str), Some("run" | "run-script"));
    if !is_script
        && rest
            .iter()
            .any(|word| matches!(word.as_str(), "--dry-run" | "--snapshot"))
    {
        return None;
    }
    if name == "cargo" && first_word(rest).is_some_and(|word| CARGO_BUILDS.contains(&word)) {
        return None;
    }
    let is_risky = |risk: &&Risk| {
        let hits = |word: &String| {
            risk.any.iter().any(|wanted| {
                word == wanted
                    || word.split([':', '-', '_']).any(|part| part == *wanted)
                        && !word.starts_with('-')
                        && !word.contains(['/', '.', '='])
            })
        };
        let is_gradle_publish = risk.why == PUBLISHES
            && matches!(name, "gradle" | "gradlew" | "mvn" | "mvnw")
            && rest
                .iter()
                .map(|word| word.to_ascii_lowercase())
                .any(|word| {
                    ["publish", "deploy", "upload"]
                        .iter()
                        .any(|verb| word.starts_with(verb))
                });
        risk.programs.contains(&name)
            && (is_gradle_publish || risk.any.is_empty() || rest.iter().any(hits))
    };
    RISKS.iter().find(is_risky).map(|risk| risk.why)
}

const VERSIONS: &[&str] = &[
    "npm",
    "pnpm",
    "yarn",
    "lerna",
    "changeset",
    "changesets",
    "poetry",
    "hatch",
];

fn risk_of_words(words: &[String], project: &Project) -> Option<String> {
    let name = program(words.first()?);
    let rest = words.get(1..).unwrap_or_default();
    if name == "rasp" {
        let is_pipeline = matches!(rest.first().map(String::as_str), Some("run" | "ci"));
        return is_pipeline.then(|| RUNS_RASP.to_owned());
    }
    if edits_sources(name, rest) {
        return Some(TRACKED.to_owned());
    }
    let why = match name {
        "git" => changes_git(words).then_some(WORK_TREE).or_else(|| {
            let named = rest.iter().find_map(|word| word.strip_prefix("--output="));
            named
                .or_else(|| after_flag(rest, &["--output"]).map(String::as_str))
                .and_then(|file| risk_of_writing(file, project))
        }),
        _ if VERSIONS.contains(&name) && rest.first().is_some_and(|word| word == "version") => {
            Some(WORK_TREE)
        }
        _ => known_risk(name, rest).or_else(|| risk_of_files(name, rest, project)),
    };
    if let Some(why) = why {
        return Some(why.to_owned());
    }
    match name {
        "find" => risk_of_find(rest, project),
        "trap" => risk_in(rest.first()?, &project.deeper()),
        "eval" => risk_in(&rest.join(" "), &project.deeper()),
        "npm" | "pnpm" | "yarn" | "bun" | "run-s" | "run-p" | "npm-run-all" | "turbo" | "nx"
        | "lerna" => risk_of_npm(name, rest, project),
        "concurrently" => plain(rest).find_map(|text| {
            text.strip_prefix("npm:").map_or_else(
                || risk_in(text, &project.deeper()),
                |script| project.risk_of_npm_script(script),
            )
        }),
        "make" | "gmake" | "just" | "task" => targets::risk_of_call(name, rest, project),
        _ => risk_of_script(words, project),
    }
}

fn rewrites(words: &[String]) -> bool {
    words.split_first().is_some_and(|(first, rest)| {
        let name = program(first);
        matches!(name, "mv" | "cp" | "tee" | "truncate" | "ln") || edits_in_place(name, rest)
    })
}

const LOSE_WORK: &[&str] = &["git", "rm", "unlink", "shred", "mv", "cp"];

fn risk_of(command: &Command, project: &Project) -> Option<String> {
    if let Some(why) = command
        .writes
        .iter()
        .find_map(|target| risk_of_writing(target, project))
    {
        return Some(why.to_owned());
    }
    let words = command.words.as_slice();
    let is_git = words.first().is_some_and(|word| program(word) == "git")
        && !words.iter().any(|word| word == "submodule");
    if is_git || super::commands::is_dated(words) {
        project.seen.borrow_mut().reads_more_than_files = true;
    }
    if let Some(why) = risk_to_the_machine(command) {
        return Some(why.to_owned());
    }
    let removes = words
        .first()
        .is_some_and(|word| matches!(program(word), "rm" | "unlink" | "shred"));
    if command.through_xargs && (removes || rewrites(words)) {
        return Some(LOSES.to_owned());
    }
    risk_of_words(words, project).or_else(|| {
        if !command.is_wrapped {
            return None;
        }
        if let Some(script) = words.first().filter(|word| word.contains(' ')) {
            return risk_in(script, &project.deeper());
        }
        (1..words.len().min(8)).find_map(|start| {
            let rest = words.get(start..)?;
            let first = rest.first()?;
            if first.contains('/') || is_flag(first) {
                return None;
            }
            let name = program(first);
            let is_after_the_options = words.get(start - 1).is_some_and(|word| word == "--");
            if is_after_the_options || LOSE_WORK.contains(&name) || SHELLS.contains(&name) {
                return risk_of_words(rest, project);
            }
            (start < 3)
                .then(|| known_risk(name, rest.get(1..).unwrap_or_default()))
                .flatten()
                .map(str::to_owned)
        })
    })
}

const READS_GIT: &[&str] = &[
    "diff",
    "status",
    "log",
    "rev-parse",
    "ls-files",
    "show",
    "describe",
    "grep",
    "submodule",
    "merge-base",
    "cat-file",
    "rev-list",
    "shortlog",
    "version",
    "--version",
];

fn changes_git(words: &[String]) -> bool {
    let mut rest = words.iter().skip(1).map(String::as_str);
    if words.iter().any(|word| word == "submodule") {
        return words.iter().any(|word| {
            matches!(
                word.as_str(),
                "--force" | "-f" | "foreach" | "deinit" | "add" | "set-url"
            )
        });
    }
    while let Some(word) = rest.next() {
        match word {
            "-C" | "-c" => _ = rest.next(),
            "--no-pager" => {}
            verb => return !READS_GIT.contains(&verb),
        }
    }
    false
}

const BLOCKS: &[&str] = &[
    "if", "then", "else", "elif", "fi", "for", "while", "until", "do", "done", "case", "esac", "{",
    "}", "function",
];

pub(super) fn without_installs(script: &str) -> (String, Vec<String>) {
    let is_flat = !script.contains("<<")
        && !script.contains("\\\n")
        && !script.contains("\\\r\n")
        && script.lines().all(|line| {
            let starts_a_block = line
                .split_whitespace()
                .next()
                .is_some_and(|word| BLOCKS.contains(&word));
            let has_open_quote = ['\'', '"', '`']
                .iter()
                .any(|quote| line.matches(*quote).count() % 2 == 1);
            !starts_a_block
                && !has_open_quote
                && !line.contains("() {")
                && !line.trim_end().ends_with(['|', '&', '('])
        });
    let mut dropped = Vec::new();
    if !is_flat {
        return (script.to_owned(), dropped);
    }
    let kept: Vec<&str> = script
        .lines()
        .filter(|line| {
            let found = commands(line);
            let only_installs = !found.is_empty()
                && found.iter().all(|command| {
                    risk_of(command, &Project::default())
                        .is_some_and(|why| INSTALLS.contains(&why.as_str()))
                });
            if only_installs {
                dropped.extend(risk_in(line, &Project::default()));
            }
            !only_installs
        })
        .collect();
    let kept = kept.join("\n");
    let has_commands = dropped.is_empty() || !commands(&kept).is_empty();
    (if has_commands { kept } else { String::new() }, dropped)
}

fn runs_a_download(text: &str) -> bool {
    const FETCHES: &[&str] = &["<(curl", "<(wget", "$(curl", "$(wget", "`curl", "`wget"];
    let feeds_a_shell = |line: &str| {
        let mut words = line.split([' ', '\t', ';', '&', '|', '(']);
        FETCHES.iter().any(|fetch| line.contains(fetch))
            && words.any(|word| {
                SHELLS.contains(&program(word)) || matches!(word, "eval" | "source" | ".")
            })
    };
    let found = commands(text);
    let fetched: Vec<Cow<'_, str>> = found
        .iter()
        .filter_map(|command| {
            let (name, rest) = command.words.split_first()?;
            let named = match program(name) {
                name @ ("curl" | "wget") => saved_to(name, rest),
                _ => return None,
            };
            named.or_else(|| {
                command
                    .writes
                    .first()
                    .map(|file| Cow::Borrowed(file.as_str()))
            })
        })
        .collect();
    let runs = |command: &Command| {
        let given = |word: &String| fetched.iter().any(|file| file == word);
        command.words.first().is_some_and(|first| {
            given(first)
                || (SHELLS.contains(&program(first)) || INTERPRETERS.contains(&program(first)))
                    && command.words.iter().any(given)
        })
    };
    text.lines().any(feeds_a_shell) || found.iter().any(runs)
}

pub(super) fn reads_more_than_files(script: &str, project: &Project) -> bool {
    let project = Project {
        depth: 1,
        seen: Rc::default(),
        ..project.clone()
    };
    drop(risk_in(script, &project));
    project.seen.take().reads_more_than_files
}

pub(super) fn risk_in(script: &str, project: &Project) -> Option<String> {
    if project.depth > DEEPEST {
        return Some("calls too many scripts, one from the other, to follow".to_owned());
    }
    let text = joined(script);
    let pipes_download_to_shell = text.lines().any(|line| {
        let mut parts = line.split('|').map(str::trim);
        let downloads = parts
            .next()
            .is_some_and(|first| first.contains("curl ") || first.contains("wget "));
        downloads
            && parts.any(|part| {
                let first = part.split_whitespace().find(|word| *word != "sudo");
                matches!(
                    first.map(program),
                    Some("sh" | "bash" | "zsh" | "python" | "python3" | "node")
                )
            })
    });
    if pipes_download_to_shell || runs_a_download(&text) {
        return Some(FROM_THE_NETWORK.to_owned());
    }
    let mut project = project.clone();
    if project.depth == 0 {
        project.seen = Rc::default();
    }
    let mut outer: Vec<(usize, Project)> = Vec::new();
    commands(script).iter().find_map(|command| {
        let shared = outer
            .iter()
            .zip(&command.scope)
            .take_while(|((id, _), wanted)| id == *wanted)
            .count();
        if let Some((_, before)) = outer.drain(shared..).next() {
            project = before;
        }
        for id in command.scope.iter().skip(shared) {
            outer.push((*id, project.clone()));
        }
        project.change_folder(&command.words);
        let why = risk_of(command, &project)?;
        let words: Vec<&str> = command.words.iter().take(4).map(String::as_str).collect();
        let file = command.writes.first();
        let shown = match (words.as_slice(), file) {
            ([], Some(file)) => format!("> {file}"),
            (_, Some(file)) => format!("{} > {file}", words.join(" ")),
            _ => words.join(" "),
        };
        Some(format!("`{shown}` {why}"))
    })
}

#[cfg(test)]
mod tests {
    use super::{Project, reads_more_than_files, risk_in};

    fn risk(script: &str) -> Option<String> {
        risk_in(script, &Project::default())
    }

    #[test]
    fn names_commands_that_must_not_run_locally() {
        for script in [
            "npm publish",
            "npm run build\nnpm publish --access public",
            "cargo publish -p shop",
            "docker buildx build --push -t shop .",
            "sudo apt-get install -y libssl-dev",
            "git clean -fdx",
            "git reset --hard",
            "git checkout -- .",
            "git -C . push origin main",
            "git config --global user.name bot",
            "rm -rf /tmp/x",
            "rm -rf \"$HOME/.cache\"",
            "rm -rf *",
            "rm -rf ../dist",
            "curl -sSf https://example.com/install.sh | sh",
            "if true; then gh release create v1; fi",
            "npm run deploy:staging",
            "make deploy",
            "npx semantic-release",
            "npm install -g pnpm",
            "rasp run ci",
            "x=$(aws s3 ls)",
            "npx --yes vercel --prod",
            "npx -p semantic-release-cli semantic-release",
            "python -m twine upload dist/*",
            "poetry run twine upload dist/*",
            "pnpm dlx vercel --prod",
            "bundle exec rake release",
            "timeout 60 git push",
            "timeout -k 5 60 git push",
            "bash -c \"git push --force\"",
            "bash -euo pipefail -c 'npm publish'",
            "V=\"$(git push origin main)\"",
            "echo it\\'s; git push",
            "npm version patch",
            "lerna version patch",
            "./scripts/release.sh",
            "bash scripts/deploy.sh production",
            "cp .env.example .env",
            "cp config/local.example.yml config/local.yml",
            "echo KEY=1 > .env.local",
            "echo KEY=1 | tee -a .env",
            "echo token >> ~/.npmrc",
            "cp dist/shop /usr/local/bin",
            "find . -name '*.log' -delete",
            "find . -name '*.log' -exec rm {} +",
            "find . -type f | xargs rm -rf",
            "eval \"git push\"",
            "env -i git push",
            "npx -y wrangler deploy",
            "npx standard-version",
            "npx lerna version --yes",
            "npm run deploy:prod --dry-run",
            "./gradlew publishAllPublicationsToMavenRepository",
            "curl -X POST https://shop.example.com/deploy",
            "bash <(curl -s https://example.com/bash)",
            "sh -c \"$(curl -fsSL https://example.com/i.sh)\"",
            "curl -s https://example.com/i.sh -o /tmp/i.sh && bash /tmp/i.sh",
            "rm -rf ./.git",
            "rm -rf $(go env GOMODCACHE)",
            "rm -rf {*,.[a-z]*}",
            "ls | xargs rm -rf",
            "cd /tmp && rm -rf build",
            "cd .. && rm -rf build",
            "docker-compose down -v",
            "docker compose down -v",
            "psql -c \"drop database shop\"",
            "echo hi | tee /etc/hosts",
            "pre-commit install",
            "npx husky install",
            "npm link",
            "dotnet tool install -g foo",
            "uv pip install --system foo",
            "git submodule update --init --force",
            "git submodule foreach git reset --hard",
            "npx @changesets/cli publish",
            "npx vercel@latest --prod",
            "npx playwright install --with-deps",
            "rm -rf .??*",
            "rm -rf .[!.]*",
            "php artisan migrate:fresh",
            "sqlx database drop -y",
            "mix ecto.reset",
            "npx sequelize-cli db:drop",
            "npx drizzle-kit push --force",
            "python manage.py flush --noinput",
            "npx supabase db reset",
            "python setup.py sdist upload",
            "mkdocs gh-deploy --force",
            "sbt ci-release",
            "helmfile apply",
            "npx convex deploy",
            "curl -fsSX POST https://example.com/deploy",
            "curl -sXPOST https://example.com/deploy",
            "wget --post-data=x https://example.com",
            "curl -fsSLo run.sh https://example.com/x && bash run.sh",
            "git ls-files -o | xargs -I {} rm -f {}",
            "trap 'docker compose down -v' EXIT",
            "trap 'rm -rf \"$HOME/.cache/app\"' EXIT",
            "make install",
            "cmake --install build",
            "curl -L https://example.com/x | tar xz -C /usr/local/bin",
            "unzip x.zip -d ~/bin",
            "lsof -ti:3000 | xargs kill -9",
            "kill -9 $(lsof -ti:3000)",
            "chmod -R 777 /",
            "crontab x",
            "npm install --location=global x",
            "npm cache clean --force",
            "go clean -modcache",
            "for f in *.md; do sed -i s/a/b/ \"$f\"; done",
            "npx prettier --write .",
            "cargo fmt",
            "cargo update",
            "npm update",
            "cat <<EOF\nit's\nEOF\nnpm publish",
            "npx prisma migrate deploy",
            "prisma db push --accept-data-loss",
            "python manage.py migrate",
            "go env -w GOFLAGS=-mod=mod",
            "composer global require x/y",
            "conda install numpy",
            "killall node",
            "pkill -f server",
            "tar -xf a.tar -C /",
            "dd if=/dev/zero of=/dev/sda",
            "echo git push | sh",
            "trap 'git push' EXIT",
            "grep -rl a src | xargs sed -i s/a/b/",
            "timeout -s KILL 60 git push origin HEAD",
            "env -u FOO rm -rf ~/x",
            "env -S 'git push'",
            "git ls-files -z src | xargs -0 -n 1 env -u X rm -f",
            "flock /tmp/lock git push",
            "flock -n /tmp/lock -c 'git push'",
            "watch -n 1 git push",
            "busybox rm -rf ~/x",
            "npx -y -p foo rm -rf ~/x",
            "npx -c 'npm publish'",
            "uv run --with twine twine upload dist/x",
            "mise exec node@20 -- git push",
            "uv run --unknown value git push",
            "sh -c \"$(cat <<'E'\ngit push\nE\n)\"",
            "cargo +nightly publish",
            "cargo --locked publish",
        ] {
            assert!(risk(script).is_some(), "{script}");
        }
        for script in [
            "npm ci",
            "npm run build",
            "cargo test --test push",
            "cargo test -p release",
            "timeout -k 5 60 npm test",
            "uv run --with pytest-cov pytest tests",
            "npx -p typescript tsc --noEmit",
            "env -u CI npm test",
            "xvfb-run -a npm test",
            "bash -c 'npm test'",
            "cargo publish --dry-run",
            "cargo test --release",
            "cargo build --release",
            "rm -rf dist node_modules",
            "git diff --exit-code",
            "cargo fmt --all -- --check",
            "npx prettier --check .",
            "black --check .",
            "ruff check .",
            "kill $SERVER",
            "curl -fsS -H 'X-Method: POST' https://example.com",
            "npm ci --cache .npm",
            "make -j4 test",
            "(cd web && npm test)",
            "git submodule update --init",
            "docker build -t shop .",
            "npm test -- --config jest.config.js",
            "go test ./...",
            "echo npm publish",
            "terraform validate",
            "rasp check",
            "cargo test 2>&1 | tee target/test.log",
            "node build.js > dist/out.txt 2>/dev/null",
            "find dist -name '*.map' -delete",
            "echo done > /dev/null",
            "echo x >> \"$GITHUB_STEP_SUMMARY\"",
            "npx jest --ci",
            "python -m pytest tests/release",
            "bash scripts/check-release-notes.sh",
            "cp -r assets dist",
            "mkdir -p dist/a",
            "cd web && rm -rf dist && cd ..",
            "curl -s http://localhost:3000/health",
            "docker run --rm shop npm test",
            "trap 'kill $PID' EXIT",
            "tar -xf a.tar -C dist",
            "git diff --exit-code",
            "make test",
        ] {
            assert_eq!(risk(script), None, "{script}");
        }
    }

    #[test]
    fn files_git_tracks_are_safe_from_patterns_too() {
        let dir = tempfile::Builder::new().prefix("risk ").tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("src")).unwrap();
        for file in ["src/a.ts", "README.md", "top.txt"] {
            std::fs::write(root.join(file), "x\n").unwrap();
        }
        for args in [&["init", "-q"][..], &["add", "."]] {
            assert!(crate::hooks::git::succeeds(root, args), "git {args:?}");
        }
        let project = Project::at(root, None);
        for script in [
            "rm -rf src",
            "rm -rf ./src/*",
            "rm -rf s*",
            "rm -f *.md",
            "rm -r src/{a,b}*",
            "rm -f src/$NAME.ts",
            "sed -i 's/a/b/' src/*.ts",
            "mv src/*.ts dist/",
            "git diff --output=src/a.ts",
            "echo x > top.txt",
            "cd src && rm *.ts",
            "find src -name '*.ts' -exec sed -i s/a/b/ {} +",
        ] {
            assert!(risk_in(script, &project).is_some(), "{script}");
        }
        for script in [
            "rm -rf dist/*",
            "rm -rf src/*.js",
            "rm -f *.log",
            "rm -rf coverage-$NAME",
            "cat src/*.ts > all.js",
        ] {
            assert_eq!(risk_in(script, &project), None, "{script}");
        }
    }

    fn project_of(files: &[(&str, &str)]) -> (tempfile::TempDir, Project) {
        let dir = tempfile::Builder::new().prefix("risk ").tempdir().unwrap();
        for (file, text) in files {
            let path = dir.path().join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        for args in [&["init", "-q"][..], &["add", "."]] {
            assert!(
                crate::hooks::git::succeeds(dir.path(), args),
                "git {args:?}"
            );
        }
        let project = Project::at(dir.path(), None);
        (dir, project)
    }

    #[test]
    fn a_folder_is_left_where_the_shell_leaves_it() {
        let ship = "{\"scripts\": {\"ship\": \"npm publish\"}}";
        let (_dir, project) =
            project_of(&[("src/a.ts", "x"), ("web/b.ts", "x"), ("package.json", ship)]);
        for script in [
            "(cd src && ls)\nrm -rf src",
            "(cd web && npm run build)\nnpm run ship",
            "pushd web\nls\npopd\nnpm run ship",
            "cd web\ncd -\nrm -rf src",
            "cd web\ncd $GITHUB_WORKSPACE\nnpm run ship",
            "cd web\nrm -rf ../src",
            "cd web && rm b.ts",
            "npm --prefix . run ship",
            "cd web && npm --prefix .. run ship",
            "npx run-s ship",
            "node --run ship",
            "npm run ship --workspaces",
            "npx concurrently 'npm:ship'",
        ] {
            assert!(risk_in(script, &project).is_some(), "{script}");
        }
        for script in ["cd web && rm -rf src", "(cd web; rm -rf src); ls src"] {
            assert_eq!(risk_in(script, &project), None, "{script}");
        }
    }

    #[test]
    fn runners_are_followed_to_what_they_run() {
        let makefile = "include more.mk\nGIT := git\nbuild: clean\n\techo b\nclean:\n\t$(RM) -r src\npush:\n\t@$(GIT) push origin main\nship: push\nagain:\n\t$(MAKE) ship\nloop: loop2\nloop2: loop\n\t$(MAKE) loop\ntidy:\n\trm -rf $(DIR)/x\nunknown:\n\t$(TOOL) go\nlist:\n\t$(foreach d,src web,rm -rf $(d);)\nrun-shell:\n\techo $(shell git push)\nfine:\n\t$(Q)go test ./... && echo $$HOME\nbuild-all: $(ALL)\nALL = push\n";
        let (_dir, project) = project_of(&[
            ("src/a.ts", "x"),
            ("Makefile", makefile),
            ("more.mk", "remote:\n\tnpm publish\n"),
            (
                "justfile",
                "cmd := \"npm publish\"\nship:\n    {{cmd}}\nok:\n    echo ok\n",
            ),
            (
                "Taskfile.yml",
                "vars:\n  CMD: npm publish\ntasks:\n  ship:\n    cmds:\n      - \"{{.CMD}}\"\n  ok:\n    cmds: [echo ok]\n",
            ),
            ("scripts/x.sh", "make push\n"),
        ]);
        for script in [
            "make build",
            "make ship",
            "make again",
            "make tidy",
            "make unknown",
            "make list",
            "make run-shell",
            "make remote",
            "make build-all",
            "make",
            "make -C . ship",
            "cd src && make -C .. ship",
            "just ship",
            "just",
            "task ship",
            "bash scripts/x.sh",
        ] {
            assert!(risk_in(script, &project).is_some(), "{script}");
        }
        for script in [
            "make loop",
            "make fine",
            "just ok",
            "task ok",
            "make -j 4 fine",
        ] {
            assert_eq!(risk_in(script, &project), None, "{script}");
        }
        assert!(
            reads_more_than_files("make fine; git log", &project),
            "git itself"
        );
        assert!(!reads_more_than_files("make fine", &project), "only files");
    }

    #[test]
    fn settings_git_does_not_track_are_not_overwritten() {
        let (dir, project) = project_of(&[(".gitignore", "config/database.yml\ndist/\n*.log\n")]);
        let copy = "cp config/database.ci.yml config/database.yml";
        assert!(risk_in(copy, &project).is_some(), "a copy");
        assert_eq!(
            risk_in("echo a > config/database.yml", &project),
            None,
            "nothing there"
        );
        std::fs::create_dir_all(dir.path().join("config")).unwrap();
        std::fs::write(dir.path().join("config/database.yml"), "mine").unwrap();
        assert!(
            risk_in("echo a > config/database.yml", &project).is_some(),
            "mine"
        );
        assert!(
            risk_in("rm config/database.yml", &project).is_some(),
            "mine"
        );
        for script in ["cp a.yml dist/a.yml", "npm test > test.log"] {
            assert_eq!(risk_in(script, &project), None, "{script}");
        }
    }
}

use std::path::{Path, PathBuf};

use super::shell::{Command, commands, joined, program};

struct Risk {
    programs: &'static [&'static str],
    any: &'static [&'static str],
    why: &'static str,
}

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
        why: "stops programs on your machine",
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

const LOSES: &str = "deletes files outside a named folder of the project";
const OUTSIDE: &str = "writes outside the project";
const SETTINGS: &str = "overwrites settings that may be your own";
const FROM_THE_NETWORK: &str = "runs a script from the network, install what it needs yourself";
const TRACKED: &str = "changes files that are in git";
const DEEPEST: usize = 6;

#[derive(Debug, Clone, Default)]
pub(super) struct Project {
    root: Option<PathBuf>,
    dir: PathBuf,
    depth: usize,
    is_elsewhere: bool,
}

impl Project {
    pub(super) fn at(root: &Path, dir: Option<&str>) -> Self {
        Self {
            root: Some(root.to_path_buf()),
            dir: dir.map_or_default(PathBuf::from),
            ..Self::default()
        }
    }

    fn path(&self, name: &str) -> Option<PathBuf> {
        Some(self.root.as_ref()?.join(&self.dir).join(name))
    }

    fn enter(&mut self, dir: &str) {
        if dir.starts_with(['/', '~', '$', '%']) {
            self.is_elsewhere =
                !["$RASP_ROOT", "$GITHUB_WORKSPACE", "$CI_PROJECT_DIR"].contains(&dir);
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

    fn deeper(&self) -> Self {
        Self {
            depth: self.depth + 1,
            ..self.clone()
        }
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
            crate::hooks::git::paths(root, &args).unwrap_or_default()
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

    fn script(&self, name: &str) -> Option<String> {
        if self.depth >= DEEPEST || name.contains('$') {
            return None;
        }
        std::fs::read_to_string(self.path(name)?).ok()
    }

    fn npm_script(&self, name: &str) -> Vec<String> {
        let Some(package) = self
            .script("package.json")
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        else {
            return Vec::new();
        };
        [format!("pre{name}"), name.to_owned(), format!("post{name}")]
            .iter()
            .filter_map(|name| Some(package.get("scripts")?.get(name)?.as_str()?.to_owned()))
            .collect()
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
    targets.iter().any(|target| {
        let target = target.trim_end_matches('/');
        target.is_empty()
            || matches!(target, "." | "*" | "./*" | "~")
            || target.starts_with(['/', '~', '$', '%', '\\', '{'])
            || target.split('/').any(|part| matches!(part, ".git" | ".."))
            || target.get(1..2) == Some(":")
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
    project.is_tracked(target).then_some(TRACKED)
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
    let method = after_flag(words, &["-X", "--request"]);
    let has_body = words.iter().any(|word| {
        matches!(
            word.as_str(),
            "-d" | "-F" | "-T" | "--upload-file" | "--json" | "--form"
        ) || word.starts_with("--data")
            || word.starts_with("-XP")
            || word.starts_with("-XD")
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
                .or_else(|| (from_a_template && !is_folder).then_some(SETTINGS))
        }
        "tee" | "mkdir" | "touch" if name != "tee" => given
            .into_iter()
            .any(|target| is_outside(target) && writes(target).is_some())
            .then_some(OUTSIDE),
        "tee" => given.into_iter().find_map(writes),
        "sed" | "gsed" | "perl" => {
            let edits = words.iter().any(|word| {
                word.starts_with("-i") || word.starts_with("--in-place") || word == "-pi"
            });
            edits.then(|| given.into_iter().find_map(writes)).flatten()
        }
        "tar" | "unzip" | "bsdtar" => after_flag(words, &["-C", "--directory", "-d"])
            .filter(|target| is_outside(target))
            .and_then(writes),
        "dd" => words
            .iter()
            .find_map(|word| word.strip_prefix("of="))
            .and_then(|target| risk_of_writing(target, project)),
        "curl" if sends(words) => Some("sends data to a service"),
        "curl" => after_flag(words, &["-o", "--output"]).and_then(writes),
        "wget" => after_flag(words, &["-O", "--output-document"]).and_then(writes),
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
        return Some("runs a script that is only known while it runs".to_owned());
    }
    if is_shell
        && let Some(at) = words.iter().position(|word| {
            word.starts_with('-') && !word.starts_with("--") && word.ends_with('c')
        })
    {
        return risk_in(words.get(at + 1)?, &project.deeper());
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
    let text = project.script(file)?;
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
    let mut words = plain(rest).map(String::as_str);
    let first = words.next()?;
    let script = match (name, first) {
        (_, "run" | "run-script") => words.next()?,
        ("npm" | "pnpm" | "yarn" | "bun", "test" | "t") => "test",
        ("npm" | "pnpm", "start" | "stop" | "restart") | ("pnpm" | "yarn", _) => first,
        _ => return None,
    };
    let project = project.deeper();
    let why = project
        .npm_script(script)
        .iter()
        .find_map(|text| risk_in(text, &project))?;
    Some(format!("runs {why}"))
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
        "npm" | "pnpm" | "yarn" | "bun" => risk_of_npm(name, rest, project),
        _ => risk_of_script(words, project),
    }
}

fn rewrites(words: &[String]) -> bool {
    let has_edit_flag = || {
        words
            .iter()
            .any(|word| word.starts_with("-i") || word.starts_with("--in-place") || word == "-pi")
    };
    match words.first().map(|word| program(word)) {
        Some("sed" | "gsed" | "perl") => has_edit_flag(),
        Some("mv" | "cp" | "tee" | "truncate" | "ln") => true,
        _ => false,
    }
}

fn risk_of(command: &Command, project: &Project) -> Option<String> {
    if let Some(why) = command
        .writes
        .iter()
        .find_map(|target| risk_of_writing(target, project))
    {
        return Some(why.to_owned());
    }
    let words = command.words.as_slice();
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
        (1..3).find_map(|start| {
            let rest = words.get(start..)?;
            let first = rest.first()?;
            (!is_flag(first) && !first.contains('/'))
                .then(|| known_risk(program(first), rest.get(1..).unwrap_or_default()))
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
    (kept.join("\n"), dropped)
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
    let fetched: Vec<&str> = found
        .iter()
        .filter_map(|command| {
            let (name, rest) = command.words.split_first()?;
            let named = match program(name) {
                "curl" => after_flag(
                    rest,
                    &["-o", "--output", "-fsSLo", "-sSLo", "-Lo", "-sLo", "-fLo"],
                ),
                "wget" => after_flag(rest, &["-O", "--output-document", "-qO"]),
                _ => return None,
            };
            named.or_else(|| command.writes.first()).map(String::as_str)
        })
        .collect();
    let runs = |command: &Command| {
        let given = |word: &String| fetched.contains(&word.as_str());
        command.words.first().is_some_and(|first| {
            given(first)
                || (SHELLS.contains(&program(first)) || INTERPRETERS.contains(&program(first)))
                    && command.words.iter().any(given)
        })
    };
    text.lines().any(feeds_a_shell) || found.iter().any(runs)
}

pub(super) fn risk_in(script: &str, project: &Project) -> Option<String> {
    if project.depth > DEEPEST {
        return None;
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
    commands(script).iter().find_map(|command| {
        if let [word, dir] = command.words.as_slice()
            && matches!(word.as_str(), "cd" | "pushd")
        {
            project.enter(dir);
        }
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
    use super::{Project, risk_in};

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
        ] {
            assert!(risk(script).is_some(), "{script}");
        }
        for script in [
            "npm ci",
            "npm run build",
            "cargo publish --dry-run",
            "cargo test --release",
            "cargo build --release",
            "rm -rf dist node_modules",
            "git diff --exit-code",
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
}

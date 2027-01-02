use std::borrow::Cow;
use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::LazyLock;

use super::intent;
use super::known::locks_anew;
use super::known::{self, Judgement};
use super::places::{self, Values, filled, with_known_folders};
use super::rewrites::{self, Written};
use super::runners;
use super::shell::{Command, SHELLS, commands, joined, program};
use super::targets;

struct Risk {
    programs: &'static [&'static str],
    any: &'static [&'static str],
    why: &'static str,
}

const NOT_FOLLOWED: &str = "runs a script rasp cannot follow";
const NOT_THERE: &str = "runs a script that is not in the project yet";
const NAMED_LATE: &str = "changes files whose names are only known while it runs";
const KNOWN_LATE: &str = "runs a script that is only known while it runs";
const PUBLISHES: &str = "publishes or deploys";
const SYSTEM: &str = "changes the system, install what it needs yourself";
const OVERWRITES: &str = "writes a file git ignores, which may be your own";
const TOOLCHAIN: &str = "changes which toolchain is installed";
const TOOL: &str = "installs a tool, install it yourself";
const CLEANS: &str = "throws away what the build has cached";
const INSTALLS: &[&str] = &[SYSTEM, TOOLCHAIN, TOOL, CLEANS];
const LEAVES_THE_WORK: &[&str] = &[
    SYSTEM,
    TOOLCHAIN,
    TOOL,
    CLEANS,
    PUBLISHES,
    ACCOUNT,
    WORK_TREE,
    SETTINGS,
    FROM_THE_NETWORK,
];

pub(super) fn is_an_install(why: &str) -> bool {
    LEAVES_THE_WORK.iter().any(|known| why.contains(known))
}
const ACCOUNT: &str = "asks GitHub or GitLab with your own account";
const DATABASE: &str = "changes a database";
const CLONES: &str = "clones another repository";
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
            "deno",
            "jsr",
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
            "pkg-pr-new",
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
        programs: &["rebar3"],
        any: &["publish", "cut", "retire", "owner"],
        why: PUBLISHES,
    },
    Risk {
        programs: &[
            "ng",
            "astro",
            "asv",
            "conftest",
            "nuxi",
            "nuxt",
            "promtool",
            "semgrep",
            "svelte-kit",
            "xcrun",
        ],
        any: &[
            "deploy",
            "publish",
            "push",
            "gh-pages",
            "notarytool",
            "altool",
        ],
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
        programs: &["terraform", "tofu"],
        any: &["test"],
        why: "may create real resources",
    },
    Risk {
        programs: &["cypress"],
        any: &["--record"],
        why: "reports to a service",
    },
    Risk {
        programs: &["sysctl"],
        any: &["-w", "--write", "-p", "--system"],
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
const IGNORED: &str = "deletes files git ignores, which may be your own";
const OUTSIDE: &str = "writes outside the project";
const SETTINGS: &str = "overwrites settings that may be your own";
const FROM_THE_NETWORK: &str = "runs a script from the network, install what it needs yourself";
const TRACKED: &str = "changes files that are in git";
const DEEPEST: usize = 40;
const MOST_QUESTIONS: usize = 2000;
pub(super) const TOO_MANY: &str = "calls too many scripts, one from the other, to follow";
const MADE_AGAIN: &[&str] = &[
    "artifact",
    "bench",
    "bin",
    "build",
    "bundle",
    "cache",
    "cov",
    "dist",
    "doc",
    "egg",
    "gen",
    "junit",
    "log",
    "node_modules",
    "obj",
    "out",
    "profile",
    "release",
    "report",
    "result",
    "site",
    "target",
    "temp",
    "test",
    "tmp",
    "vendor",
    "venv",
];
const MADE_ENDINGS: &[&str] = &[
    "a",
    "class",
    "d",
    "dll",
    "dylib",
    "exe",
    "gcda",
    "gcno",
    "gz",
    "o",
    "profdata",
    "profraw",
    "pyc",
    "so",
    "tar",
    "tgz",
    "tsbuildinfo",
    "whl",
    "xml",
    "zip",
];

#[derive(Debug, Default)]
struct Seen {
    visited: BTreeSet<(PathBuf, String)>,
    functions: BTreeSet<String>,
    reads_more_than_files: bool,
    runs: Option<Vec<Run>>,
}

type Question = (PathBuf, Option<PathBuf>, Rc<Values>, String);

#[derive(Debug, Default)]
struct Asked {
    answers: BTreeMap<Question, Option<String>>,
    open: usize,
}

#[derive(Debug)]
pub(super) struct Run {
    pub(super) words: Vec<String>,
    pub(super) env: BTreeMap<String, String>,
    pub(super) project: Project,
}

#[derive(Debug, Clone, Default)]
pub(super) struct Root {
    path: PathBuf,
    allow: Rc<[String]>,
    ignored: Rc<RefCell<BTreeMap<String, bool>>>,
}

impl Root {
    pub(super) fn new(path: &Path, allow: &[String]) -> Self {
        Self {
            path: path.to_path_buf(),
            allow: allow.into(),
            ignored: Rc::default(),
        }
    }

    pub(super) fn ignores(&self, path: &str) -> bool {
        if let Some(known) = self.ignored.borrow().get(path) {
            return *known;
        }
        let folder = format!("{path}/");
        let ignores = crate::hooks::git::ignored(&self.path, &[path, &folder])
            .is_ok_and(|ignored| !ignored.is_empty());
        _ = self.ignored.borrow_mut().insert(path.to_owned(), ignores);
        ignores
    }
}

impl std::ops::Deref for Root {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.path
    }
}

pub(super) type Judged = Result<(), String>;

pub(super) fn judged(why: Option<String>) -> Judged {
    why.map_or(Ok(()), Err)
}

enum Spot {
    Inside(PathBuf),
    Outside,
}

enum Script {
    Text(String),
    Missing,
    Hidden,
}

type Place = (PathBuf, bool);

#[derive(Debug, Clone, Default)]
pub(super) struct Project {
    root: Option<PathBuf>,
    allow: Rc<[String]>,
    dir: PathBuf,
    beside: Option<PathBuf>,
    values: Rc<Values>,
    tracked: Rc<OnceCell<Vec<String>>>,
    depth: usize,
    is_elsewhere: bool,
    before: Option<Place>,
    pushed: Vec<Place>,
    seen: Rc<RefCell<Seen>>,
    asked: Rc<RefCell<Asked>>,
    is_only_publishing: bool,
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
    pub(super) fn at(root: &Root, dir: Option<&str>) -> Self {
        Self {
            root: Some(root.path.clone()),
            allow: Rc::clone(&root.allow),
            dir: dir.map_or_default(PathBuf::from),
            ..Self::default()
        }
    }

    fn spot(&self, name: &str) -> Spot {
        let after = |base: &str| {
            name.strip_prefix(base)
                .filter(|rest| rest.is_empty() || rest.starts_with('/'))
        };
        let from_the_root = ROOTS.iter().copied().find_map(after);
        let (mut dir, rest) = if let Some(rest) = from_the_root {
            (PathBuf::new(), rest)
        } else if let Some(rest) = after(places::BESIDE) {
            let Some(beside) = &self.beside else {
                return Spot::Outside;
            };
            (beside.clone(), rest)
        } else {
            let here = after(places::HERE);
            if here.is_none() && is_absolute(name) || self.is_elsewhere {
                return Spot::Outside;
            }
            (self.dir.clone(), here.unwrap_or(name))
        };
        for part in rest.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    if !dir.pop() {
                        return Spot::Outside;
                    }
                }
                part => dir.push(part),
            }
        }
        Spot::Inside(dir)
    }

    fn path(&self, name: &str) -> Option<PathBuf> {
        let root = self.root.as_ref()?;
        match self.spot(name) {
            Spot::Inside(path) => Some(root.join(path)),
            Spot::Outside => None,
        }
    }

    pub(super) fn enter(&mut self, dir: &str) {
        match self.spot(dir) {
            Spot::Inside(dir) if !dir.to_string_lossy().contains('$') => {
                self.dir = dir;
                self.is_elsewhere = false;
            }
            _ => {
                let is_within = self.is_elsewhere && !is_absolute(dir);
                let before = if is_within {
                    std::mem::take(&mut self.dir)
                } else {
                    PathBuf::new()
                };
                self.dir = before.join(dir);
                self.is_elsewhere = true;
            }
        }
    }

    fn is_outside(&self, target: &str) -> bool {
        matches!(self.spot(target), Spot::Outside)
            && (target.starts_with(['/', '~', '%', '\\'])
                || target.starts_with("$HOME")
                || target.starts_with("${HOME")
                || target.split('/').any(|part| part == "..")
                || target.get(1..2) == Some(":")
                || target.starts_with(places::BESIDE)
                || target.starts_with(places::HERE))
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
            ("cd", None) => Some((PathBuf::from("~"), true)),
            _ => return,
        };
        if let Some((dir, is_elsewhere)) = back {
            self.dir = dir;
            self.is_elsewhere = is_elsewhere;
        }
        self.before = Some(here);
    }

    pub(super) fn with_values(mut self, env: &BTreeMap<String, String>) -> Self {
        let values = env
            .iter()
            .map(|(name, value)| (name.clone(), vec![value.clone()]));
        self.values = Rc::new(values.collect());
        self
    }

    pub(super) fn has(&self, name: &str) -> bool {
        self.path(name).is_some_and(|path| path.exists())
    }

    fn has_module(&self, name: &str) -> bool {
        let path = name.replace('.', "/");
        [
            format!("{path}.py"),
            path.clone(),
            format!("src/{path}"),
            format!("src/{path}.py"),
        ]
        .iter()
        .any(|path| self.has(path))
    }

    pub(super) const fn is_real(&self) -> bool {
        self.root.is_some()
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

    pub(super) fn is_endless(&self) -> bool {
        self.seen.borrow().visited.len() > MOST_QUESTIONS
    }

    fn git(&self, args: &[&str]) -> Vec<String> {
        let root = self.root.as_deref();
        let found = root.and_then(|root| crate::hooks::git::look(root, args).ok());
        found.map_or_default(|found| crate::hooks::git::listed(&found.stdout))
    }

    #[cfg(unix)]
    fn can_run(&self, name: &str) -> bool {
        use std::os::unix::fs::PermissionsExt as _;
        self.path(name)
            .and_then(|path| std::fs::metadata(path).ok())
            .is_some_and(|found| found.permissions().mode() & 0o111 != 0)
    }

    #[cfg(not(unix))]
    #[expect(clippy::unused_self, reason = "it is needed on Unix")]
    const fn can_run(&self, _name: &str) -> bool {
        true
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
        if inside.is_empty() || inside.contains('\0') {
            return false;
        }
        let all = self.tracked.get_or_init(|| {
            let mut files = self.git(&["ls-files", "-z"]);
            files.sort_unstable();
            files
        });
        let listed = |folder: &str| -> Vec<&String> {
            let prefix = format!("{folder}/");
            let start = all.partition_point(|file| file.as_str() < folder);
            all.iter()
                .skip(start)
                .take_while(|file| file.starts_with(folder))
                .filter(|file| folder.is_empty() || *file == folder || file.starts_with(&prefix))
                .collect()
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

    pub(super) fn beside(&self, dir: Option<&str>, env: &BTreeMap<String, String>) -> Self {
        Self {
            dir: dir.map_or_default(PathBuf::from),
            seen: Rc::default(),
            ..self.clone()
        }
        .with_values(env)
    }

    pub(super) fn runs_of(&self, script: &str) -> Vec<Run> {
        let project = Self {
            depth: 1,
            seen: Rc::new(RefCell::new(Seen {
                runs: Some(Vec::new()),
                ..Seen::default()
            })),
            ..self.clone()
        };
        drop(risk_in(script, &project));
        project.seen.take().runs.unwrap_or_default()
    }

    fn remember(&self, command: &Command) {
        if self.seen.borrow().runs.is_none() {
            return;
        }
        let mut env: BTreeMap<String, String> = self
            .values
            .iter()
            .map(|(name, values)| (name.clone(), values.join("\n")))
            .collect();
        env.extend(command.sets.iter().cloned());
        let run = Run {
            words: command.words.clone(),
            env,
            project: Self {
                seen: Rc::default(),
                ..self.clone()
            },
        };
        self.seen
            .borrow_mut()
            .runs
            .get_or_insert_default()
            .push(run);
    }

    pub(super) fn folder(&self, name: &str) -> Option<String> {
        let Spot::Inside(path) = self.spot(name) else {
            return None;
        };
        let path = path.to_string_lossy().replace('\\', "/");
        let is_plain = |c: char| c.is_alphanumeric() || " ./_-+@".contains(c);
        (path.chars().all(is_plain) && !path.starts_with('-')).then_some(path)
    }

    pub(super) fn can_start_afresh(&self, folder: &str, keeps: &[&str]) -> bool {
        !keeps
            .iter()
            .any(|name| self.is_tracked(&format!("$RASP_ROOT/{folder}/{name}")))
    }

    fn is_ignored(&self, name: &str) -> bool {
        let (Some(root), Some(path)) = (&self.root, self.path(name)) else {
            return false;
        };
        path.strip_prefix(root).is_ok_and(|inside| {
            let inside = inside.to_string_lossy();
            let folder = format!("{inside}/");
            let is_listed = |path: &str| crate::hooks::git::ignores(root, path);
            !inside.is_empty() && (is_listed(&inside) || is_listed(&folder))
        })
    }

    fn may_be_your_data(&self, target: &str) -> bool {
        let target = target.trim_end_matches('/');
        let ending = Path::new(target).extension().and_then(|end| end.to_str());
        let is_made = ending.is_some_and(|ending| MADE_ENDINGS.contains(&ending))
            || target.split('/').any(|part| {
                let part = part.to_ascii_lowercase();
                super::GENERATED.contains(&part.as_str())
                    || part.len() > 2 && part.starts_with('.') && !part.starts_with(".env")
                    || part.ends_with('~')
                    || MADE_AGAIN.iter().any(|made| part.contains(made))
            });
        !is_made && self.is_ignored(target)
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
        match self.read(name) {
            Script::Text(text) => Some(text),
            Script::Missing | Script::Hidden => None,
        }
    }

    fn read(&self, name: &str) -> Script {
        let Some(path) = self.path(name) else {
            return Script::Hidden;
        };
        if path.to_string_lossy().contains('$') {
            return Script::Hidden;
        }
        match rasp_write::read(&path) {
            Ok(bytes) if bytes.contains(&0) => Script::Hidden,
            Ok(bytes) => Script::Text(String::from_utf8_lossy(&bytes).into_owned()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Script::Missing,
            Err(_) => Script::Hidden,
        }
    }

    pub(super) fn counts(&self, why: &str) -> bool {
        !self.is_only_publishing || may_send_away(why)
    }

    pub(super) fn values_of(&self, name: &str) -> &[String] {
        self.values.get(name).map_or(&[], Vec::as_slice)
    }

    pub(super) fn publishes(
        &self,
        what: String,
        judge: impl FnOnce(&Self) -> Option<String>,
    ) -> Option<String> {
        let question = (
            self.dir.clone(),
            self.beside.clone(),
            Rc::clone(&self.values),
            what,
        );
        {
            let mut asked = self.asked.borrow_mut();
            if let Some(answer) = asked.answers.get(&question) {
                return answer.clone();
            }
            if asked.answers.len() >= MOST_QUESTIONS {
                return Some(TOO_MANY.to_owned());
            }
            drop(asked.answers.insert(question.clone(), None));
            asked.open += 1;
        }
        let on_its_own = Self {
            seen: Rc::default(),
            is_only_publishing: true,
            ..self.deeper()
        };
        let why = judge(&on_its_own).filter(|why| may_send_away(why));
        let mut asked = self.asked.borrow_mut();
        asked.open -= 1;
        if asked.open == 0 {
            asked.answers.clear();
        } else {
            drop(asked.answers.insert(question, why.clone()));
        }
        why
    }

    fn following(&self, file: &str) -> Self {
        let beside = match self.spot(file) {
            Spot::Inside(path) => path.parent().map(Path::to_path_buf),
            Spot::Outside => None,
        };
        Self {
            beside,
            ..self.deeper()
        }
    }

    pub(super) fn matching(&self, pattern: &str) -> Vec<String> {
        let (folder, last) = pattern.rsplit_once('/').unwrap_or(("", pattern));
        let glob = globset::Glob::new(last).map(|glob| glob.compile_matcher());
        let entries = self
            .path(folder)
            .filter(|_| !folder.contains(['*', '?', '[']))
            .map(|path| rasp_write::own_folder(&path));
        let (Ok(glob), Some(entries)) = (glob, entries) else {
            return Vec::new();
        };
        let mut found: Vec<String> = entries
            .into_iter()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| glob.is_match(name) && !name.starts_with('.'))
            .map(|name| {
                if folder.is_empty() {
                    name
                } else {
                    format!("{folder}/{name}")
                }
            })
            .collect();
        found.sort();
        found
    }

    fn is_function(&self, name: &str) -> bool {
        self.seen.borrow().functions.contains(name)
    }

    fn composer_script(&self, name: &str) -> Option<Judged> {
        let text = self.script("composer.json")?;
        let package: serde_json::Value = serde_json::from_str(&text).ok()?;
        let script = package.get("scripts")?.get(name)?;
        let lines: Vec<&str> = match script {
            serde_json::Value::Array(lines) => {
                lines.iter().filter_map(serde_json::Value::as_str).collect()
            }
            other => vec![other.as_str()?],
        };
        if !self.first_visit(&format!("composer:{name}")) {
            return Some(Ok(()));
        }
        let why = lines.into_iter().find_map(|line| {
            let line = line
                .strip_prefix("@php ")
                .map_or_else(|| line.to_owned(), |rest| format!("php {rest}"));
            match line.strip_prefix('@') {
                Some(other) if other.starts_with("putenv") => None,
                Some(other) => {
                    let called = other.split_whitespace().next().unwrap_or_default();
                    if called == "composer" {
                        risk_in(other, &self.deeper())
                    } else {
                        self.composer_script(called)
                            .map_or_else(|| Some(KNOWN_LATE.to_owned()), Result::err)
                    }
                }
                None if line.contains("::") && !line.contains(' ') => None,
                None => risk_in(&line, &self.deeper()),
            }
            .filter(|why| self.counts(why))
        });
        Some(judged(why))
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

    fn risk_of_more(&self, script: &str, given: &[String]) -> Option<String> {
        let updates = given.iter().any(|word| word == "-u");
        let scripts = self.npm_scripts();
        let text = scripts.get(script)?.as_str()?;
        let takes_snapshots = ["jest", "vitest", "ava", "mocha", "react-scripts"]
            .iter()
            .any(|tool| text.contains(tool));
        (updates && takes_snapshots).then(|| TRACKED.to_owned())
    }

    fn risk_of_hook(&self, name: &str) -> Option<String> {
        let scripts = self.npm_scripts();
        [format!("pre{name}"), name.to_owned(), format!("post{name}")]
            .iter()
            .filter_map(|name| scripts.get(name)?.as_str())
            .find_map(|text| risk_in(text, &self.deeper()))
    }

    fn deno_tasks(&self) -> serde_json::Map<String, serde_json::Value> {
        let text = ["deno.json", "deno.jsonc"]
            .iter()
            .find_map(|file| self.script(file))
            .unwrap_or_default();
        crate::deep_json::from_str(&text)
            .ok()
            .and_then(
                |mut config: serde_json::Value| match config.get_mut("tasks")?.take() {
                    serde_json::Value::Object(tasks) => Some(tasks),
                    _ => None,
                },
            )
            .unwrap_or_default()
    }

    fn has_deno_task(&self, name: &str) -> bool {
        self.deno_tasks().contains_key(name) || self.npm_scripts().contains_key(name)
    }

    fn risk_of_deno_task(&self, name: &str) -> Option<String> {
        let tasks = self.deno_tasks();
        let Some(task) = tasks.get(name) else {
            return self.risk_of_npm_script(name);
        };
        if !self.first_visit(&format!("deno:{name}")) {
            return None;
        }
        let needs = task
            .get("dependencies")
            .and_then(serde_json::Value::as_array);
        let run = task.as_str().or_else(|| task.get("command")?.as_str());
        needs
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_str)
            .find_map(|need| self.risk_of_deno_task(need))
            .or_else(|| risk_in(run?, &self.deeper()))
    }

    fn risk_of_npm_script(&self, name: &str) -> Option<String> {
        let scripts = self.npm_scripts();
        let pattern = name
            .strip_prefix('/')
            .map(|rest| rest.strip_suffix('/').map(regex::Regex::new));
        let pattern = match pattern {
            _ if name.contains('$') && pattern.is_none() => return Some(KNOWN_LATE.to_owned()),
            Some(Some(Ok(pattern))) => Some(pattern),
            Some(_) => return Some(KNOWN_LATE.to_owned()),
            None => None,
        };
        let wanted = globset::Glob::new(name).ok()?.compile_matcher();
        let is_wanted = |known: &str| {
            pattern
                .as_ref()
                .map_or_else(|| wanted.is_match(known), |pattern| pattern.is_match(known))
        };
        scripts
            .keys()
            .filter(|known| is_wanted(known))
            .flat_map(|name| [format!("pre{name}"), name.clone(), format!("post{name}")])
            .filter(|name| self.first_visit(&format!("npm:{name}")))
            .filter_map(|name| scripts.get(&name)?.as_str())
            .find_map(|text| risk_in(text, &self.deeper()))
    }
}

fn is_absolute(path: &str) -> bool {
    path.starts_with(['/', '~', '%', '\\', '$']) || path.get(1..2) == Some(":")
}

pub(super) fn runs(why: &str) -> String {
    let inner = why.strip_prefix('`').and_then(|rest| rest.split_once("` "));
    let Some((what, then)) = inner else {
        return why.to_owned();
    };
    let is_named = then
        .strip_prefix("runs ")
        .and_then(|rest| rest.strip_prefix(what))
        .filter(|rest| rest.starts_with(", which "));
    is_named.map_or_else(
        || format!("runs `{what}`, which {then}"),
        |rest| format!("runs `{what}`{rest}"),
    )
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

fn removes_too_much(targets: &[&String], project: &Project) -> bool {
    let takes_git = |part: &str| {
        part.contains(['*', '?', '[', '{'])
            && globset::Glob::new(part).map_or(true, |glob| glob.compile_matcher().is_match(".git"))
    };
    targets.iter().any(|target| {
        if target.starts_with(places::TEMPORARY) {
            return false;
        }
        let is_named = ROOTS
            .iter()
            .chain([&places::BESIDE, &places::HERE])
            .any(|base| target.starts_with(base))
            || target.split('/').any(|part| part == "..");
        let inside = match project.spot(target) {
            Spot::Inside(path) if is_named => path.to_string_lossy().replace('\\', "/"),
            _ => (*target).clone(),
        };
        let target = inside.trim_end_matches('/');
        let first = parts(target).first().copied().unwrap_or_default();
        target.is_empty()
            || matches!(target, "." | "*" | "./*" | "~")
            || target.starts_with(['/', '~', '$', '%', '\\', '{'])
            || target.split('/').any(|part| matches!(part, ".git" | ".."))
            || target.get(1..2) == Some(":")
            || takes_git(first)
    })
}

const STARTS: &str = "starts another command from its own program text";

fn started_by_awk(words: &[String]) -> impl Iterator<Item = Option<&str>> {
    let calls = words.iter().flat_map(|word| word.split("system(").skip(1));
    calls.map(|call| {
        let text = call.trim_start().strip_prefix('"')?;
        let (script, after) = text.split_once('"')?;
        after.trim_start().starts_with(')').then_some(script)
    })
}

const SCRATCH: &[&str] = &[
    "/dev/null",
    "/dev/std",
    "/dev/tty",
    "/dev/fd/",
    "/dev/shm/",
    "/tmp/",
    places::TEMPORARY,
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

fn risk_of_writing(target: &str, project: &Project) -> Option<&'static str> {
    if project.is_elsewhere && !is_absolute(target) {
        let whole = project.dir.join(target);
        let whole = whole.to_string_lossy().replace('\\', "/");
        let is_known = ["/", "~", "$HOME", "${HOME"]
            .iter()
            .any(|home| whole.starts_with(home));
        if is_known {
            let goes_up = whole.split('/').any(|part| part == "..");
            let is_scratch = !goes_up && SCRATCH.iter().any(|scratch| whole.starts_with(scratch));
            return (!is_scratch).then_some(OUTSIDE);
        }
    }
    let is_in_the_project = matches!(project.spot(target), Spot::Inside(_));
    let folder = format!("{target}/");
    if !is_in_the_project && SCRATCH.iter().any(|scratch| folder.starts_with(scratch)) {
        return None;
    }
    if project.is_outside(target) {
        return Some(OUTSIDE);
    }
    if target.starts_with('$') && !is_in_the_project {
        return Some(NAMED_LATE);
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
    if project.is_tracked(target) {
        return Some(TRACKED);
    }
    let is_settings = Path::new(target)
        .extension()
        .and_then(|ending| ending.to_str())
        .is_some_and(|ending| SETTINGS_FILES.contains(&ending));
    (!is_settings && project.may_be_your_data(target)).then_some(OVERWRITES)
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

fn installs_nearby(rest: &[String]) -> bool {
    given_to(rest, &["--prefix"]).is_some_and(|prefix| {
        let goes_up = prefix.split('/').any(|part| part == "..");
        let is_scratch = SCRATCH.iter().any(|scratch| prefix.starts_with(scratch));
        !prefix.is_empty() && !goes_up && (is_scratch || !is_absolute(prefix))
    })
}

fn risk_to_the_machine(command: &Command) -> Option<&'static str> {
    let (first, rest) = command.words.split_first()?;
    let has = |wanted: &[&str]| rest.iter().any(|word| wanted.contains(&word.as_str()));
    match program(first) {
        "kill" if command.through_xargs || has(&["$"]) => Some(STOPS),
        "fuser" if has(&["-k"]) => Some(STOPS),
        "npm" | "pnpm" | "yarn" | "bun" | "pip" | "pip3"
            if has(&["cache"]) && has(&["clean", "clear", "purge", "rm"]) =>
        {
            Some(CLEANS)
        }
        "go" if has(&["clean"]) => Some(CLEANS),
        "uv" if has(&["python"]) && has(&["install", "uninstall"]) => Some(TOOLCHAIN),
        "uv" if has(&["tool"]) && has(&["install"]) => Some(TOOL),
        "pnpm" if has(&["store"]) && has(&["prune"]) => Some(CLEANS),
        "npm" if has(&["--location=global"]) => Some(SYSTEM),
        "cmake" if has(&["--install"]) && !installs_nearby(rest) => Some(SYSTEM),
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

pub(super) fn saved_to<'a>(name: &str, words: &'a [String]) -> Option<Cow<'a, str>> {
    let long = match name {
        "curl" => given_to(words, &["--output"]),
        "wget" => given_to(words, &["-O", "--output-document", "-qO"]).or_else(|| {
            let mut flags = words.iter().filter(|word| !word.starts_with("--"));
            flags.find_map(|word| Some(word.strip_prefix('-')?.split_once('O')?.1))
        }),
        _ => return None,
    };
    long.map(Cow::Borrowed).or_else(|| {
        let named = (name == "curl")
            .then(|| short_flags(words, &['o']))
            .flatten()
            .map(|(_, file)| Cow::Owned(file));
        let takes_the_name = name == "wget"
            || words
                .iter()
                .any(|word| word == "--remote-name" || word == "-O")
            || short_flags(words, &['O']).is_some();
        let from_the_address = || {
            let address = plain(words).find(|word| word.contains("://"))?;
            let path = address.split(['?', '#']).next()?;
            path.rsplit('/').next().filter(|last| !last.is_empty())
        };
        named.or_else(|| {
            takes_the_name
                .then(from_the_address)
                .flatten()
                .map(Cow::Borrowed)
        })
    })
}

fn after_flag<'a>(words: &'a [String], flags: &[&str]) -> Option<&'a String> {
    let at = words
        .iter()
        .position(|word| flags.contains(&word.as_str()))?;
    words.get(at + 1)
}

fn given_to<'a>(words: &'a [String], flags: &[&str]) -> Option<&'a str> {
    let glued = |word: &'a String| {
        let (flag, value) = word.split_once('=')?;
        (flag.starts_with("--") && flags.contains(&flag)).then_some(value)
    };
    after_flag(words, flags)
        .map(String::as_str)
        .or_else(|| words.iter().find_map(glued))
}

fn is_this_machine(address: &str) -> bool {
    let after = address
        .split_once("://")
        .map_or(address, |(_, after)| after);
    let host = after.split(['/', '?', '#']).next().unwrap_or_default();
    let host = host.rsplit('@').next().unwrap_or_default();
    host.starts_with("[::1]")
        || matches!(
            host.split(':').next(),
            Some("localhost" | "127.0.0.1" | "0.0.0.0")
        )
}

fn sends(name: &str, words: &[String]) -> bool {
    let is_elsewhere = |word: &String| {
        let is_an_address = ["http://", "https://", "ftp://"]
            .iter()
            .any(|scheme| word.starts_with(scheme));
        is_an_address && !is_this_machine(word)
    };
    let is_local =
        plain(words).any(|word| is_this_machine(word)) && !words.iter().any(is_elsewhere);
    let method = given_to(words, &["--request", "--method"])
        .map(str::to_owned)
        .or_else(|| short_flags(words, &['X']).map(|(_, method)| method));
    let has_body = name == "curl" && short_flags(words, &['d', 'F', 'T']).is_some()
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

const UNPACKS: &str = "unpacks an archive over files git tracks";

fn unpacks(name: &str, words: &[String]) -> bool {
    let first = words.first().map_or_default(String::as_str);
    let has = |flags: &[&str]| words.iter().any(|word| flags.contains(&word.as_str()));
    match name {
        "unzip" => !words
            .iter()
            .filter_map(|word| word.strip_prefix('-'))
            .filter_map(|flags| flags.split('d').next())
            .any(|flags| flags.contains(['l', 't', 'p', 'Z', 'v', 'z'])),
        "7z" | "7za" | "7zz" | "7zr" => matches!(first, "x" | "e"),
        _ => {
            let is_bundled = !first.starts_with('-') && first.contains('x');
            !has(&["-O", "--to-stdout"])
                && (is_bundled || has_short(words, 'x') || has(&["--extract", "--get"]))
        }
    }
}

fn has_short(words: &[String], wanted: char) -> bool {
    words
        .iter()
        .filter_map(|word| word.strip_prefix('-'))
        .any(|flags| !flags.starts_with('-') && flags.contains(wanted))
}

fn has_long(words: &[String]) -> bool {
    words.iter().any(|word| word == "--no-target-directory")
}

const GIVEN: &str = "a-file";
const MOST_FILES: usize = 500;

fn risk_of_merging(source: &str, target: &str, project: &Project) -> Option<&'static str> {
    let from = project.path(source).filter(|path| path.is_dir());
    let Some(from) = from else {
        let is_the_root =
            matches!(project.spot(target), Spot::Inside(path) if path.as_os_str().is_empty());
        return (is_the_root || project.is_tracked(target)).then_some(TRACKED);
    };
    let mut folders = vec![from.clone()];
    let mut seen = 0;
    while let Some(folder) = folders.pop() {
        let Ok(entries) = rasp_write::list(&folder) else {
            return Some(TRACKED);
        };
        for entry in entries {
            let path = entry.path();
            seen += 1;
            if seen > MOST_FILES {
                return Some(TRACKED);
            }
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                folders.push(path);
                continue;
            }
            let Ok(name) = path.strip_prefix(&from) else {
                continue;
            };
            let name = name.to_string_lossy().replace('\\', "/");
            let over = risk_of_writing(&format!("{target}/{name}"), project);
            if over.is_some() {
                return over;
            }
        }
    }
    None
}

fn risk_of_copying(name: &str, words: &[String], project: &Project) -> Option<&'static str> {
    let long = words
        .iter()
        .find_map(|word| word.strip_prefix("--target-directory="))
        .map(str::to_owned)
        .or_else(|| after_flag(words, &["-t", "--target-directory"]).cloned());
    let mut given: Vec<&String> = plain(words).collect();
    let folder = long.map(|folder| format!("{}/", folder.trim_end_matches('/')));
    if let Some(folder) = &folder {
        given.retain(|word| word.trim_end_matches('/') != folder.trim_end_matches('/'));
        given.push(folder);
    }
    let writes = |target: &String| risk_of_writing(target, project);
    let (last, sources) = given.split_last()?;
    if name == "cp" {
        let merges = |source: &&String| {
            source.ends_with(['/', '.']) || has_short(words, 'T') || has_long(words)
        };
        let over = sources
            .iter()
            .filter(|source| merges(source))
            .find_map(|source| risk_of_merging(source, last, project));
        if over.is_some() {
            return over;
        }
    }
    let is_folder = project.path(last).is_some_and(|path| path.is_dir())
        || last.ends_with('/')
        || last.as_str() == ".";
    let mut targets: Vec<String> = if is_folder {
        sources
            .iter()
            .map(|source| {
                let source = program(source.trim_end_matches('/'));
                format!("{}/{source}", last.trim_end_matches('/'))
            })
            .collect()
    } else {
        vec![(*last).clone()]
    };
    if name == "mv" || name == "Move-Item" {
        targets.extend(sources.iter().map(|source| (*source).clone()));
    }
    let is_deep = ['a', 'r', 'R'].iter().any(|flag| has_short(words, *flag))
        || words.iter().any(|word| word == "--recursive");
    let is_a_build = |source: &str| is_deep && has_part(source, &["dist"]);
    let from_a_template = sources
        .iter()
        .map(|source| program(source))
        .any(|source| has_part(source, TEMPLATES) && !is_a_build(source));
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

fn risk_of_files(name: &str, words: &[String], project: &Project) -> Option<&'static str> {
    let given: Vec<&String> = plain(words).collect();
    let changes_files = matches!(
        name,
        "rm" | "rmdir"
            | "unlink"
            | "rimraf"
            | "del-cli"
            | "shred"
            | "truncate"
            | "cp"
            | "mv"
            | "ln"
            | "tee"
    );
    let edits = edits_in_place(name, words);
    let changes_files = changes_files || edits;
    if changes_files && name != "tee" {
        let is_unknown = given.iter().any(|word| {
            word.starts_with('$')
                && !SCRATCH.iter().any(|scratch| word.starts_with(scratch))
                && matches!(project.spot(word), Spot::Outside)
        });
        if is_unknown {
            return Some(NAMED_LATE);
        }
    }
    if project.is_elsewhere && changes_files {
        return Some(OUTSIDE);
    }
    let writes = |target: &String| risk_of_writing(target, project);
    match name {
        "rm" | "rmdir" | "del" | "del-cli" | "Remove-Item" | "unlink" | "rimraf" | "shred"
        | "truncate" => {
            if removes_too_much(&given, project) {
                return Some(LOSES);
            }
            if given.iter().any(|target| project.may_be_your_data(target)) {
                return Some(IGNORED);
            }
            given.into_iter().find_map(writes)
        }
        "cp" | "mv" | "ln" | "install" | "Copy-Item" | "Move-Item" => {
            risk_of_copying(name, words, project)
        }
        "tee" | "mkdir" | "touch" if name != "tee" => given
            .into_iter()
            .any(|target| project.is_outside(target) && writes(target).is_some())
            .then_some(OUTSIDE),
        "tee" => given.into_iter().find_map(writes),
        "sed" | "gsed" | "perl" if edits => {
            const SCRIPT: &[&str] = &["-e", "-f", "--expression", "--file"];
            let has_script = words.iter().any(|word| SCRIPT.contains(&word.as_str()));
            let mut is_next_a_script = false;
            words
                .iter()
                .filter(|word| {
                    let is_next = SCRIPT.contains(&word.as_str());
                    let is_a_script = std::mem::replace(&mut is_next_a_script, is_next);
                    !is_a_script && !is_flag(word)
                })
                .skip(usize::from(!has_script))
                .find_map(writes)
        }
        "chmod" | "chgrp" => given.iter().skip(1).find_map(|target| {
            if project.is_outside(target) {
                return Some(OUTSIDE);
            }
            let is_a_change = name != "chmod" || !project.can_run(target);
            (is_a_change && project.is_tracked(target)).then_some(TRACKED)
        }),
        "tar" | "unzip" | "bsdtar" | "7z" | "7za" | "7zz" | "7zr" => {
            let glued = words.iter().find_map(|word| {
                word.strip_prefix("--directory=")
                    .or_else(|| word.strip_prefix("-o").filter(|_| name.starts_with('7')))
                    .or_else(|| word.strip_prefix("-d").filter(|_| name == "unzip"))
                    .filter(|folder| !folder.is_empty())
            });
            let target = glued
                .map(str::to_owned)
                .or_else(|| after_flag(words, &["-C", "--directory", "-d"]).cloned());
            if let Some(target) = target.as_ref().filter(|target| project.is_outside(target)) {
                return writes(target);
            }
            let target = target.unwrap_or_else(|| ".".to_owned());
            let is_the_root =
                matches!(project.spot(&target), Spot::Inside(path) if path.as_os_str().is_empty());
            (unpacks(name, words) && (is_the_root || project.is_tracked(&target)))
                .then_some(UNPACKS)
        }
        "cmake" | "ctest" | "make" | "gmake" | "ninja" => {
            let flags: &[&str] = match name {
                "cmake" => &["-B", "--build"],
                "ctest" => &["--test-dir"],
                _ => &["-C"],
            };
            let glued = || {
                let mut words = words.iter();
                words.find_map(|word| flags.iter().find_map(|flag| word.strip_prefix(flag)))
            };
            after_flag(words, flags)
                .map(String::as_str)
                .or_else(glued)
                .filter(|target| project.is_outside(target))
                .and_then(|target| risk_of_writing(target, project))
        }
        "meson" => given
            .into_iter()
            .any(|target| target.starts_with("..") && project.is_outside(target))
            .then_some(OUTSIDE),
        "dd" => words
            .iter()
            .find_map(|word| word.strip_prefix("of="))
            .and_then(|target| risk_of_writing(target, project)),
        "curl" | "wget" if sends(name, words) => Some("sends data to a service"),
        "curl" if given_to(words, &["-K", "--config"]).is_some() => {
            Some("reads from a file what it asks for or sends")
        }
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
            || removes_too_much(&folders, project)
            || folders.iter().any(|folder| project.is_tracked(folder));
        return is_wide.then(|| LOSES.to_owned());
    }
    let inner = Command {
        words: run?,
        ..Command::default()
    };
    risk_of(&inner, project)
}

const INTERPRETERS: &[&str] = &[
    "node", "python", "python3", "ruby", "perl", "deno", "tsx", "ts-node", "php", "pwsh", "source",
    ".",
];
const DEPLOYS: &[&str] = &["deploy", "deployment", "publish"];

pub(super) fn is_release(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let mut parts = lower.split(|c: char| !c.is_ascii_alphanumeric());
    let is_a_test = has_part(name, &["test", "tests"]);
    parts.next() == Some("release") && !is_a_test || has_part(name, DEPLOYS)
}

fn shell_script(words: &[String]) -> Result<&String, Option<&String>> {
    let mut rest = words.iter().skip(1);
    while let Some(word) = rest.next() {
        let is_cluster = word.starts_with(['-', '+']) && !word.starts_with("--") && word.len() > 1;
        if is_cluster && word.contains('c') {
            return Err(rest.find(|word| !is_flag(word)));
        }
        if is_cluster && word.ends_with(['o', 'O']) || matches!(word.as_str(), "--rcfile") {
            _ = rest.next();
        } else if !is_cluster && !word.starts_with("--") {
            return Ok(word);
        }
    }
    Err(None)
}

static TELLS: LazyLock<Option<regex::Regex>> = LazyLock::new(|| {
    regex::Regex::new(
        r#"\b(?:git|hub|npm|pnpm|yarn|cargo|twine|docker|podman|gh|gem|poetry|uv|helm|dotnet|nuget)(?:['", \[\]]+-[cC]['", \[\]]+[^'", ]+)*['", \[\]]+(?:push|publish|upload|release|deploy)\b"#,
    )
    .ok()
});

fn tells(text: &str) -> bool {
    TELLS.as_ref().is_none_or(|tells| tells.is_match(text))
}

fn is_named_as_shell(file: &str) -> bool {
    let ending = Path::new(file).extension().and_then(|end| end.to_str());
    ending.is_some_and(|ending| SHELLS.contains(&ending))
}

pub(super) fn is_shell_script(file: &str, text: &str) -> bool {
    is_named_as_shell(file)
        || text.lines().next().is_some_and(|line| {
            line.starts_with("#!")
                && line
                    .split([' ', '/', '\t'])
                    .any(|word| SHELLS.contains(&word))
        })
}

fn is_made_by_autoconf(file: &str, text: &str) -> bool {
    let mut start = text.lines().take(10);
    program(file) == "configure" && start.any(|line| line.contains("Generated by GNU Autoconf"))
}

pub(super) fn risk_of_configure(file: &str, project: &Project) -> Option<String> {
    let project = Project {
        seen: Rc::default(),
        ..project.clone()
    };
    let is_allowed = project
        .allow
        .iter()
        .any(|name| program(name) == "configure");
    if is_allowed {
        return None;
    }
    risk_of_file(file, true, &project)
}

fn risk_of_file(file: &str, is_shell: bool, project: &Project) -> Option<String> {
    const SET_UP: &[&str] = &["/activate", "/.cargo/env", "/nvm.sh"];
    if SET_UP.iter().any(|known| file.ends_with(known)) || project.root.is_none() {
        return None;
    }
    let what = |why: &str| Some(format!("{why} ({})", places::shown(file)));
    if file.contains(['*', '?', '[']) {
        let files = project.matching(file);
        if files.is_empty() {
            return what(NOT_FOLLOWED);
        }
        return files
            .iter()
            .find_map(|file| risk_of_file(file, is_shell, project));
    }
    let is_folder = project.path(file).is_some_and(|path| path.is_dir());
    if is_folder && !is_shell {
        return None;
    }
    let endings = [".js", ".mjs", ".cjs", ".ts", "/index.js"];
    let guessed = endings.map(|ending| format!("{file}{ending}"));
    let file = if is_shell || project.has(file) {
        file
    } else {
        guessed
            .iter()
            .find(|name| project.has(name))
            .map_or(file, String::as_str)
    };
    let text = match project.read(file) {
        Script::Text(text) => text,
        Script::Hidden => return what(NOT_FOLLOWED),
        Script::Missing => {
            let is_built = !is_shell
                && !is_named_as_shell(file)
                && (project.is_ignored(file)
                    || file.split('/').any(|part| super::GENERATED.contains(&part)));
            return if is_built { None } else { what(NOT_THERE) };
        }
    };
    if !project.first_visit(&format!("file:{file}")) || is_made_by_autoconf(file, &text) {
        return None;
    }
    if is_shell {
        let why = risk_in(&text, &project.following(file))?;
        return Some(runs(&why));
    }
    risk_of_text(file, &text, &project.following(file))
}

pub(super) fn risk_of_text(name: &str, text: &str, project: &Project) -> Option<String> {
    if is_shell_script(name, text) {
        return risk_in(text, project).map(|why| runs(&why));
    }
    if text.contains("git") {
        project.seen.borrow_mut().reads_more_than_files = true;
    }
    tells(text).then(|| PUBLISHES.to_owned())
}

fn deno_task<'a>(name: &str, rest: &'a [String], project: &Project) -> Option<&'a String> {
    let given = rest.iter().find(|word| !is_flag(word))?;
    let is_a_file = given.contains(['.', '/']) && !given.contains(':') || project.has(given);
    (name == "deno" && !is_a_file && project.has_deno_task(given)).then_some(given)
}
const KEEP_WHAT_FOLLOWS: &[&str] = &[
    "ava",
    "cypress",
    "eslint",
    "jest",
    "mocha",
    "mypy",
    "nox",
    "playwright",
    "prettier",
    "pytest",
    "rspec",
    "ruff",
    "tox",
    "tsc",
    "vitest",
];

fn ends_a_cluster(flag: &str, last: char, before: &str) -> bool {
    flag.strip_prefix('-')
        .and_then(|letters| letters.strip_suffix(last))
        .is_some_and(|others| others.chars().all(|letter| before.contains(letter)))
}

fn risk_of_script(words: &[String], project: &Project) -> Option<Judged> {
    let first = words.first()?;
    let name = program(first);
    let late = || Some(Err(KNOWN_LATE.to_owned()));
    let is_shell = SHELLS.contains(&name) || matches!(first.as_str(), "." | "source");
    let verb = words.get(1).map_or("", String::as_str);
    if name == "deno" && verb != "run" && !verb.contains('.') {
        return None;
    }
    let file = if is_shell && first != "." && first != "source" {
        match shell_script(words) {
            Ok(file) => file,
            Err(Some(script)) if !script.trim_start().starts_with(['$', '`']) => {
                return Some(judged(risk_in(script, &project.deeper())));
            }
            Err(_) if words.iter().any(|word| word == "--version") => return Some(Ok(())),
            Err(_) => return late(),
        }
    } else if INTERPRETERS.contains(&name) {
        let rest = words.get(1..).unwrap_or_default();
        let rest = match rest {
            [run, rest @ ..] if name == "deno" && run == "run" => rest,
            _ => rest,
        };
        if let Some(task) = deno_task(name, rest, project) {
            return Some(judged(project.risk_of_deno_task(task)));
        }
        if let Some(script) = given_to(rest, &["--run"]).filter(|_| name == "node") {
            return Some(judged(project.risk_of_npm_script(script)));
        }
        let is_always_code = |flag: &str| match name {
            "node" | "bun" | "deno" => matches!(flag, "-e" | "--eval" | "-p" | "--print" | "-pe"),
            "ruby" | "perl" => ends_a_cluster(flag, 'e', "0123456789aclnpsSwW"),
            _ => name.starts_with("python") && ends_a_cluster(flag, 'c', "bBdEhiIOPqRsSuvx"),
        };
        let flags = ["-c", "-e", "-r", "--eval", "-p", "--print", "-pe"];
        let is_code = |flag: &str, code: &str| {
            is_always_code(flag) || flags.contains(&flag) && code.contains([' ', '(', ';'])
        };
        if let Some(code) = rest
            .iter()
            .zip(rest.iter().skip(1))
            .filter(|_| !matches!(name, "source" | "."))
            .find(|(flag, code)| is_code(flag, code))
            .map(|(_, code)| code)
        {
            let removes = [
                "rmtree",
                "rmSync",
                "rmdirSync",
                "unlink",
                "rm_rf",
                "os.remove",
            ]
            .iter()
            .any(|call| code.contains(call));
            let why = if removes {
                Some(LOSES)
            } else {
                tells(code).then_some(PUBLISHES)
            };
            return Some(judged(why.map(str::to_owned)));
        }
        let takes_a_value = |word: &String| {
            matches!(
                word.as_str(),
                "-r" | "--require" | "--import" | "--loader" | "-W" | "-X" | "-d" | "-I"
            )
        };
        let mut skip = false;
        let file = rest.iter().find(|word| {
            let is_value = std::mem::replace(&mut skip, takes_a_value(word));
            !is_value && !is_flag(word)
        });
        match file {
            Some(file) if file != "-" => file,
            None if !rest.is_empty() => return Some(Ok(())),
            _ => return late(),
        }
    } else if first.contains('/') || is_named_as_shell(first) {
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
    let called = program(file);
    if let Some(why) = known_risk(called, &after) {
        return Some(Err(why.to_owned()));
    }
    if !is_shell && known::is_installed(file) {
        let mut words = after;
        words.insert(0, called.to_owned());
        return Some(judged(risk_of_words(&words, project)));
    }
    if is_release(called) {
        return Some(Err(PUBLISHES.to_owned()));
    }
    let is_program = !is_shell && !INTERPRETERS.contains(&name);
    if is_program && project.allow.contains(file) {
        return Some(Ok(()));
    }
    let has_no_ending = is_program && !called.contains('.');
    let runs_in_a_shell = is_shell
        || has_no_ending
            && project
                .script(file)
                .is_some_and(|text| !text.starts_with("#!"));
    let why = risk_of_file(file, runs_in_a_shell, project);
    Some(judged(why.or_else(|| {
        (!runs_in_a_shell)
            .then(|| risk_of_editing(file, &after, project))
            .flatten()
    })))
}

fn risk_of_editing(file: &str, given: &[String], project: &Project) -> Option<String> {
    let is_only_a_check = given
        .iter()
        .any(|word| known::CHECKING.contains(&word.as_str()));
    if is_only_a_check || project.allow.iter().any(|allowed| allowed == file) {
        return None;
    }
    let Script::Text(text) = project.read(file) else {
        return None;
    };
    if is_shell_script(file, &text) {
        return None;
    }
    let written = rewrites::written_by(&text);
    let is_given_files = || {
        given.iter().any(|word| {
            let value = word
                .split_once('=')
                .map_or(word.as_str(), |(_, value)| value);
            !is_flag(value) && project.is_tracked(value)
        })
    };
    let file = places::shown(file);
    if let Some(name) = tracked_file_in(&written, project) {
        return Some(format!("{TRACKED} ({file} writes {name})"));
    }
    let edits =
        written.edits_unnamed && (given.iter().any(|word| word == GIVEN) || is_given_files());
    edits.then(|| format!("{TRACKED} ({file})"))
}

fn tracked_file_in<'a>(written: &'a Written, project: &Project) -> Option<&'a String> {
    written
        .files
        .iter()
        .find(|name| project.is_tracked(name) || project.is_tracked(&format!("$RASP_ROOT/{name}")))
}

pub(super) fn risk_of_code(text: &str, project: &Project) -> Option<String> {
    risk_of_text("step.py", text, project).or_else(|| {
        tracked_file_in(&rewrites::written_by(text), project)
            .map(|name| format!("{TRACKED} ({name})"))
    })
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
        ("npm" | "pnpm" | "yarn", ["test" | "t", ..]) => &["test"],
        ("npm" | "pnpm" | "yarn" | "bun", [verb @ ("start" | "stop" | "restart"), ..]) => {
            std::slice::from_ref(verb)
        }
        _ => &[],
    };
    let places = if is_everywhere {
        project.packages()
    } else {
        vec![project]
    };
    if places.iter().any(|place| place.is_elsewhere) && !scripts.is_empty() {
        return Some(NOT_FOLLOWED.to_owned());
    }
    if let Some(why) = risk_of_install_scripts(name, words.first().copied(), rest, &places) {
        return Some(why);
    }
    let is_script = |script: &str| {
        places
            .iter()
            .any(|place| place.npm_scripts().contains_key(script))
    };
    let for_bun = match words.as_slice() {
        ["run", file, ..] | [file, ..] if name == "bun" => Some(*file),
        _ => None,
    };
    if let Some(file) = for_bun.filter(|file| !is_script(file) && !known::has_verb(name, file)) {
        let place = places.first()?;
        if place.has(file) {
            let mut program = vec!["node".to_owned()];
            program.extend(rest.iter().skip_while(|word| *word != file).cloned());
            return risk_of_words(&program, place);
        }
    }
    let bare = words
        .first()
        .filter(|verb| matches!(name, "pnpm" | "yarn" | "bun") && !known::has_verb(name, verb));
    if let Some(verb) = bare.filter(|verb| !is_script(verb)) {
        let program: Vec<String> = rest
            .iter()
            .skip_while(|word| word != verb)
            .cloned()
            .collect();
        return risk_of_words(&program, places.first()?);
    }
    let bare = bare.copied();
    let why = places
        .iter()
        .flat_map(|place| {
            scripts
                .iter()
                .copied()
                .chain(bare)
                .map(move |script| (place, script))
        })
        .find_map(|(place, script)| {
            place
                .risk_of_npm_script(script)
                .or_else(|| place.risk_of_more(script, rest))
        })?;
    Some(runs(&why))
}

const COMPOSER_HOOKS: &[&str] = &[
    "pre-install-cmd",
    "post-install-cmd",
    "pre-update-cmd",
    "post-update-cmd",
    "pre-autoload-dump",
    "post-autoload-dump",
];

const COMPOSER_UPDATE_HOOKS: &[&str] = &[
    "pre-update-cmd",
    "post-update-cmd",
    "pre-autoload-dump",
    "post-autoload-dump",
];

fn composer_command(rest: &[String]) -> Option<&str> {
    let mut given = plain(rest).map(String::as_str);
    let verb = given
        .next()
        .filter(|verb| !matches!(*verb, "run" | "run-script"));
    verb.or_else(|| given.next())
}

fn composer_hooks(script: &str, rest: &[String]) -> &'static [&'static str] {
    match script {
        _ if rest.iter().any(|word| word == "--no-scripts") => &[],
        "i" | "install" => COMPOSER_HOOKS,
        "u" | "update" | "upgrade" => COMPOSER_UPDATE_HOOKS,
        _ => &[],
    }
}

fn risk_of_mise(rest: &[String], project: &Project) -> Option<String> {
    let task = plain(rest).nth(1).map_or("", String::as_str);
    if is_release(task) {
        return Some(PUBLISHES.to_owned());
    }
    let is_allowed = ["mise", "mise run"]
        .iter()
        .any(|name| project.allow.iter().any(|allowed| allowed == name));
    (!is_allowed).then(|| {
        "runs a task of mise, which rasp does not follow; name `mise run` in `allow` under [ci] to import it".to_owned()
    })
}

fn may_send_away(why: &str) -> bool {
    [PUBLISHES, TOO_MANY].iter().any(|part| why.contains(part))
}

fn pushes(words: &[String]) -> bool {
    let mut rest = words.iter().map(String::as_str);
    let is_git = rest.next().is_some_and(|first| program(first) == "git");
    let mut verb = None;
    while let Some(word) = rest.next() {
        match word {
            "-C" | "-c" => _ = rest.next(),
            _ if word.starts_with('-') => {}
            _ => {
                verb = Some(word);
                break;
            }
        }
    }
    is_git && verb == Some("push")
}

fn risk_of_install_scripts(
    name: &str,
    verb: Option<&str>,
    rest: &[String],
    places: &[Project],
) -> Option<String> {
    let is_manager = matches!(name, "npm" | "pnpm" | "yarn" | "bun");
    let hooks: &[&str] = match verb {
        _ if !is_manager || rest.iter().any(|word| word == "--ignore-scripts") => &[],
        None if name != "yarn" => &[],
        None | Some("ci" | "i" | "install") => &["install", "prepublish", "prepare"],
        Some("pack") => &["prepack", "prepare", "postpack"],
        _ => &[],
    };
    places
        .iter()
        .flat_map(|place| hooks.iter().map(move |hook| (place, hook)))
        .find_map(|(place, hook)| {
            let why = place.publishes(format!("npm {hook}"), |place| place.risk_of_hook(hook))?;
            Some(format!("runs the scripts of package.json, where {why}"))
        })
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

fn only_asks_rustup(rest: &[String]) -> bool {
    let words: Vec<&str> = rest.iter().map(String::as_str).collect();
    matches!(
        words.as_slice(),
        ["-V" | "--version" | "show" | "which" | "default" | "toolchain"]
            | ["show" | "which", ..]
            | [
                "toolchain" | "component" | "target" | "override",
                "list",
                ..
            ]
    )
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

fn risk_in_a_container(name: &str, rest: &[String]) -> Option<&'static str> {
    let runs = matches!(
        name,
        "docker" | "docker-compose" | "podman" | "podman-compose"
    ) && rest
        .iter()
        .any(|word| matches!(word.as_str(), "exec" | "run"));
    let inside = |start: usize| {
        let (first, after) = rest.get(start..)?.split_first()?;
        let name = program(first);
        let words = rest.get(start..)?;
        if SHELLS.contains(&name) {
            let Err(Some(script)) = shell_script(words) else {
                return None;
            };
            let publishing = Project {
                is_only_publishing: true,
                ..Project::default()
            };
            if risk_in(script, &publishing).is_some() {
                return Some(PUBLISHES);
            }
            let why = risk_in(script, &Project::default())?;
            return why.contains(DATABASE).then_some(DATABASE);
        }
        if name == "git" && after.iter().any(|word| word == "push") {
            return Some(PUBLISHES);
        }
        let has_verbs = |risk: &Risk| risk.programs.contains(&name) && !risk.any.is_empty();
        known_risk(name, after)
            .filter(|why| *why == DATABASE || *why == PUBLISHES && RISKS.iter().any(has_verbs))
    };
    runs.then(|| (1..rest.len()).find_map(inside)).flatten()
}

fn pushes_an_image(name: &str, rest: &[String]) -> bool {
    matches!(name, "docker" | "podman")
        && rest.iter().any(|word| {
            word == "--push=true" || word.contains("type=registry") || word.contains("push=true")
        })
}

fn run_by_go(name: &str, rest: &[String]) -> Option<Vec<String>> {
    const OWN: &[&str] = &[
        "addr2line",
        "asm",
        "buildid",
        "compile",
        "cover",
        "covdata",
        "link",
        "nm",
        "objdump",
        "pprof",
        "test2json",
        "trace",
        "vet",
    ];
    let (verb, rest) = rest.split_first().filter(|_| name == "go")?;
    let at = rest.iter().position(|word| !word.starts_with('-'))?;
    let given = rest.get(at)?;
    let program = match verb.as_str() {
        "run" => intent::program_of_a_module(given)?,
        "tool" if !OWN.contains(&given.as_str()) => {
            intent::program_of_a_module(given).unwrap_or(given)
        }
        _ => return None,
    };
    let mut inner = vec![program.to_owned()];
    inner.extend(rest.iter().skip(at + 1).cloned());
    Some(inner)
}

fn risk_of_a_tool(
    words: &[String],
    name: &str,
    rest: &[String],
    project: &Project,
) -> Option<&'static str> {
    const OUTPUT: &[&str] = &["-o", "--out", "--outfile", "--output", "--output-file"];
    let output = given_to(rest, OUTPUT);
    if output.is_some_and(|file| project.is_tracked(file)) {
        return Some(TRACKED);
    }
    if output.is_some_and(|file| risk_of_writing(file, project) == Some(OUTSIDE)) {
        return known_risk(name, rest).or(Some(OUTSIDE));
    }
    match name {
        "git" => changes_git(words)
            .map(|verb| if verb == "clone" { CLONES } else { WORK_TREE })
            .or_else(|| {
                let named = rest.iter().find_map(|word| word.strip_prefix("--output="));
                named
                    .or_else(|| after_flag(rest, &["--output"]).map(String::as_str))
                    .and_then(|file| risk_of_writing(file, project))
            }),
        "gzip" | "gunzip" | "bzip2" | "bunzip2" | "xz" | "unxz" | "zstd" => {
            let keeps = short_flags(rest, &['c', 'k', 't', 'l']).is_some()
                || rest
                    .iter()
                    .any(|word| matches!(word.as_str(), "--keep" | "--stdout" | "--rm=false"));
            let mut files = plain(rest).filter(|_| !keeps && name != "zstd");
            files.find_map(|file| {
                let unpacked = [".gz", ".bz2", ".xz"]
                    .iter()
                    .find_map(|end| file.strip_suffix(end));
                risk_of_writing(file, project).or_else(|| risk_of_writing(unpacked?, project))
            })
        }
        "openssl" => ["-out", "-keyout"]
            .iter()
            .filter_map(|flag| after_flag(rest, &[flag]))
            .find_map(|file| risk_of_writing(file, project)),
        "awk" | "gawk" if rest.iter().any(|word| word == "inplace") => Some(TRACKED),
        "awk" | "gawk" => started_by_awk(rest).find_map(|script| {
            script.map_or(Some(STARTS), |script| {
                risk_in(script, &project.deeper()).map(|_| STARTS)
            })
        }),
        "sort" => after_flag(rest, &["-o"]).and_then(|file| risk_of_writing(file, project)),
        _ if VERSIONS.contains(&name) && rest.first().is_some_and(|word| word == "version") => {
            Some(WORK_TREE)
        }
        _ if pushes_an_image(name, rest) => Some(PUBLISHES),
        "gh" | "glab" => Some(risk_of_gh(rest, project)),
        "wrangler" if first_word(rest) == Some("types") => {
            let file = plain(rest).nth(1).map(String::as_str);
            risk_of_writing(file.unwrap_or("worker-configuration.d.ts"), project)
        }
        "goreleaser" if !known::only_builds_a_release(rest) => Some(PUBLISHES),
        "yarn" if known::changes_a_package(rest) => Some(PUBLISHES),
        _ => known_risk(name, rest)
            .or_else(|| risk_in_a_container(name, rest))
            .or_else(|| risk_of_files(name, rest, project)),
    }
}

fn risk_of_gh(rest: &[String], project: &Project) -> &'static str {
    const OWN: &[&str] = &[
        "alias",
        "api",
        "auth",
        "cache",
        "codespace",
        "config",
        "gist",
        "gpg-key",
        "issue",
        "label",
        "mr",
        "pr",
        "project",
        "release",
        "repo",
        "ruleset",
        "run",
        "secret",
        "ssh-key",
        "variable",
        "workflow",
    ];
    const READ: &[&str] = &[
        "checks", "diff", "download", "list", "status", "view", "watch",
    ];
    let mut words = plain(rest).map(String::as_str);
    let noun = words.next().unwrap_or_default();
    let verb = words.next().unwrap_or_default();
    match noun {
        _ if project.is_only_publishing => PUBLISHES,
        "extension" if verb == "install" => TOOL,
        _ if OWN.contains(&noun) && !READ.contains(&verb) => PUBLISHES,
        _ => ACCOUNT,
    }
}

fn risk_of_uv(rest: &[String], project: &Project) -> Option<String> {
    let cause = locks_anew(rest, |name| {
        let values = project.values.get(name)?;
        values
            .iter()
            .map(String::as_str)
            .find(|value| !value.is_empty())
    })?;
    (!project.is_ignored("uv.lock"))
        .then(|| format!("writes uv.lock anew because of {cause}, and git tracks that file"))
}

fn publishes_in_an_option(words: &[String], project: &Project) -> bool {
    let shows = matches!(
        words.first().map_or("", |word| program(word)),
        "echo" | "printf" | "grep"
    );
    let after = words.windows(2).filter_map(|pair| match pair {
        [flag, value] if flag.starts_with("--") => Some(value.as_str()),
        _ => None,
    });
    let within = words
        .iter()
        .filter_map(|word| word.rsplit_once('='))
        .map(|(_, value)| value);
    !shows
        && after
            .chain(within)
            .filter(|value| value.contains(' '))
            .any(|value| {
                let why = project.publishes(value.to_owned(), |project| risk_in(value, project));
                why.is_some()
            })
}

fn risk_of_own_program(name: &str, project: &Project) -> Option<String> {
    const FOLDERS: &[&str] = &["bin", "ci", "script", "scripts", "tools"];
    FOLDERS.iter().find_map(|folder| {
        let file = format!("{folder}/{name}");
        let text = project.script(&file)?;
        let what = format!("script {file}");
        let why = project.publishes(what, |project| risk_of_text(&file, &text, project));
        why.map(|_| format!("may run {file} of the project, which {PUBLISHES}"))
    })
}

fn only_locks(name: &str, rest: &[String], project: &Project) -> bool {
    let lock = match (name, first_word(rest).unwrap_or_default()) {
        ("cargo", "update" | "generate-lockfile") => "Cargo.lock".to_owned(),
        ("composer", "u" | "update" | "upgrade") => {
            const BUMP: &str = "bump-after-update";
            let folder = given_to(rest, &["-d", "--working-dir"]).unwrap_or(".");
            let bumps = rest.iter().any(|word| word.contains(BUMP) || word == "-g")
                || project
                    .script(&format!("{folder}/composer.json"))
                    .is_none_or(|text| text.contains(BUMP));
            if bumps {
                return false;
            }
            format!("{folder}/composer.lock")
        }
        _ => return false,
    };
    project.is_real() && !project.is_tracked(&lock)
}

fn in_a_bin_folder(rest: &[String], project: &Project) -> Option<(Vec<String>, Project)> {
    let [bin, folder, inner @ ..] = rest else {
        return None;
    };
    if bin != "bin" || folder == "all" || inner.is_empty() {
        return None;
    }
    let mut project = project.clone();
    project.enter(&format!("vendor-bin/{folder}"));
    Some(([&["composer".to_owned()], inner].concat(), project))
}

fn risk_of_composer_hooks(hooks: &[&str], project: &Project) -> Option<String> {
    hooks.iter().find_map(|hook| {
        let why = project.publishes(format!("composer {hook}"), |project| {
            project.composer_script(hook)?.err()
        })?;
        Some(format!("runs `{hook}` of composer.json, where {why}"))
    })
}

fn risk_of_rasp(name: &str, rest: &[String]) -> Option<String> {
    let is_pipeline = matches!(rest.first().map(String::as_str), Some("run" | "ci"));
    let edits = known::edits_sources(name, rest);
    is_pipeline
        .then_some(RUNS_RASP)
        .or_else(|| edits.then_some(TRACKED))
        .map(str::to_owned)
}

fn risk_of_words(words: &[String], project: &Project) -> Option<String> {
    let first = words.first()?;
    if project.is_function(first) {
        return None;
    }
    if publishes_in_an_option(words, project) {
        return Some(PUBLISHES.to_owned());
    }
    if !first.contains('/')
        && let Some(why) = risk_of_own_program(first, project)
    {
        return Some(why);
    }
    if first.contains(char::is_whitespace) {
        return risk_in(&words.join(" "), &project.deeper());
    }
    let is_a_folder_we_know = matches!(project.spot(first), Spot::Inside(_));
    if first.starts_with('$') && !is_a_folder_we_know {
        let sets_a_variable = words.get(1).is_some_and(|word| word == "=")
            || first.starts_with("$env:") && first.contains('=');
        return (!sets_a_variable).then(|| KNOWN_LATE.to_owned());
    }
    let name = program(first);
    let rest = words.get(1..).unwrap_or_default();
    if name == "rasp" {
        return risk_of_rasp(name, rest);
    }
    let through = rest.iter().find_map(|word| word.strip_prefix("-exec="));
    if name == "go"
        && let Some(runner) = through.or_else(|| after_flag(rest, &["-exec"]).map(String::as_str))
        && let Some(why) = risk_in(runner, &project.deeper())
    {
        return Some(why);
    }
    if let Some(why) = (name == "uv").then(|| risk_of_uv(rest, project)).flatten() {
        return Some(why);
    }
    if let Some(inner) = known::wrapped(name, rest) {
        return risk_of_words(inner, project);
    }
    if intent::flag_publishes(rest) || intent::runs_a_release(name, rest) {
        return Some(PUBLISHES.to_owned());
    }
    if let Some(inner) = run_by_go(name, rest) {
        return risk_of_words(&inner, project);
    }
    let verb = first_word(rest).unwrap_or_default();
    if name == "rustup" && only_asks_rustup(rest) {
        return None;
    }
    if name == "composer"
        && let Some((inner, project)) = in_a_bin_folder(rest, project)
    {
        return risk_of_words(&inner, &project);
    }
    if !first.contains('/') && !only_locks(name, rest, project) && known::edits_sources(name, rest)
    {
        return Some(TRACKED.to_owned());
    }
    if known::only_looks_at_versions(name, rest) {
        return None;
    }
    if name == "mise" && matches!(verb, "r" | "run") {
        return risk_of_mise(rest, project);
    }
    let why = risk_of_a_tool(words, name, rest, project);
    if let Some(why) = why {
        return Some(why.to_owned());
    }
    let followed = match name {
        "git" => return None,
        "deno" if rest.first().is_some_and(|verb| verb == "task") => {
            return deno_task(name, rest.get(1..)?, project).map_or_else(
                || Some(KNOWN_LATE.to_owned()),
                |task| project.risk_of_deno_task(task),
            );
        }
        "find" => risk_of_find(rest, project),
        "tox" | "nox" | "rake" | "cargo" => runners::risk_of_runner(name, rest, project),
        "trap" => return risk_in(rest.first()?, &project.deeper()),
        "eval" => return risk_in(&rest.join(" "), &project.deeper()),
        "npm" | "pnpm" | "yarn" | "bun" | "run-s" | "run-p" | "npm-run-all" | "turbo" | "nx"
        | "lerna" => {
            if let Some(why) = risk_of_npm(name, rest, project) {
                return Some(why);
            }
            if matches!(name, "pnpm" | "yarn" | "bun" | "turbo") {
                return None;
            }
            None
        }
        "concurrently" => plain(rest).find_map(|text| {
            text.strip_prefix("npm:").map_or_else(
                || risk_in(text, &project.deeper()),
                |script| project.risk_of_npm_script(script),
            )
        }),
        "make" | "gmake" | "just" | "task" if rest == ["--version"] => None,
        "make" | "gmake" | "just" | "task" => {
            return targets::risk_of_call(name, rest, project);
        }
        "composer" => {
            let script = composer_command(rest)?;
            if let Some(judged) = project.composer_script(script) {
                return judged.err();
            }
            risk_of_composer_hooks(composer_hooks(script, rest), project)
        }
        _ => match risk_of_script(words, project) {
            Some(judged) => return judged.err(),
            None => None,
        },
    };
    followed.or_else(|| match known::judge(name, rest, &project.allow) {
        Judgement::Local => None,
        Judgement::Unknown(label) => Some(format!(
            "runs {label}, which rasp does not know; name it in `allow` under [ci] to import it"
        )),
    })
}

fn rewrites(words: &[String]) -> bool {
    words.split_first().is_some_and(|(first, rest)| {
        let name = program(first);
        matches!(name, "mv" | "cp" | "tee" | "truncate" | "ln") || edits_in_place(name, rest)
    })
}

fn risk_of(command: &Command, project: &Project) -> Option<String> {
    let values = &project.values;
    let is_a_shell = |word: &String| SHELLS.contains(&program(word));
    if command.words.first().is_some_and(is_a_shell)
        && let Err(Some(script)) = shell_script(&command.words)
        && let [whole] = filled(std::slice::from_ref(script), values).as_slice()
        && whole.len() > 1
    {
        return risk_in(&whole.join(" "), &project.deeper());
    }
    let runs = filled(&command.words, values);
    let set_for_it: Vec<String> = command
        .sets
        .iter()
        .filter(|_| !command.words.is_empty())
        .map(|(name, value)| format!("{name}={value}"))
        .collect();
    if publishes_in_an_option(&set_for_it, project) {
        return Some(PUBLISHES.to_owned());
    }
    let writes: Vec<String> = command
        .writes
        .iter()
        .flat_map(|target| filled(std::slice::from_ref(target), values))
        .map(|words| words.join(" "))
        .collect();
    runs.into_iter().find_map(|words| {
        let command = Command {
            words,
            writes: writes.clone(),
            ..command.clone()
        };
        risk_of_one(&command, project)
    })
}

fn risk_of_one(command: &Command, project: &Project) -> Option<String> {
    project.remember(command);
    if let Some(why) = command
        .writes
        .iter()
        .find_map(|target| risk_of_writing(target, project))
    {
        return Some(why.to_owned());
    }
    let words = command.words.as_slice();
    if project.is_only_publishing && pushes(words) {
        return Some(PUBLISHES.to_owned());
    }
    if intent::reads_more_than_files(words) {
        project.seen.borrow_mut().reads_more_than_files = true;
    }
    if let Some(why) = risk_to_the_machine(command) {
        return Some(why.to_owned());
    }
    if let Some(given) = &command.given_to_uv {
        let given = [&["run".to_owned()], given.as_slice()].concat();
        if let Some(why) = risk_of_uv(&given, project) {
            return Some(why);
        }
    }
    if let Some((manager, given)) = &command.given_to_a_manager
        && let Some(judged) = runners::risk_of_own_script(manager, given, project)
    {
        return judged.err();
    }
    let removes = words
        .first()
        .is_some_and(|word| matches!(program(word), "rm" | "unlink" | "shred"));
    if command.through_xargs && (removes || rewrites(words)) {
        return Some(LOSES.to_owned());
    }
    if command.through_xargs
        && let Some((first, rest)) = words.split_first()
        && known::edits_sources(program(first), &[rest, &[GIVEN.to_owned()]].concat())
    {
        return Some(TRACKED.to_owned());
    }
    if command.through_xargs
        && let Some(Err(why)) = risk_of_script(&[words, &[GIVEN.to_owned()]].concat(), project)
    {
        return Some(why);
    }
    let is_an_archive = command.is_module
        && matches!(
            words.first().map(String::as_str),
            Some("zipfile" | "tarfile")
        );
    if is_an_archive {
        let mut given = words
            .iter()
            .skip_while(|word| !matches!(word.as_str(), "-e" | "--extract"));
        let target = given.nth(2).map_or(".", String::as_str);
        let is_unpacked = words
            .iter()
            .any(|word| matches!(word.as_str(), "-e" | "--extract"));
        let is_over = project.folder(target).is_none_or(|folder| {
            folder.is_empty() || project.is_tracked(&format!("$RASP_ROOT/{folder}"))
        });
        return (is_unpacked && is_over).then(|| UNPACKS.to_owned());
    }
    if command.is_module
        && let Some(module) = words.first()
        && !known::is_known(module)
        && project.has_module(module)
    {
        return is_release(module).then(|| PUBLISHES.to_owned());
    }
    risk_of_words(words, project).or_else(|| {
        let is_runner = |name: &String| KEEP_WHAT_FOLLOWS.contains(&program(name));
        if !command.is_wrapped || words.first().is_some_and(is_runner) {
            return None;
        }
        let options = words.iter().position(|word| word == "--")?;
        let rest = words.get(options + 1..)?;
        let is_a_flag = rest.first().is_some_and(|word| word.starts_with('-'));
        (!is_a_flag).then(|| risk_of_words(rest, project)).flatten()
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
    "blame",
    "check-ignore",
    "count-objects",
    "diff-files",
    "diff-index",
    "diff-tree",
    "for-each-ref",
    "ls-remote",
    "ls-tree",
    "name-rev",
    "show-ref",
    "var",
];

fn only_lists(verb: &str, rest: &[&str]) -> bool {
    const LISTS: &[&str] = &[
        "--show-current",
        "--list",
        "-l",
        "-a",
        "-r",
        "-v",
        "-vv",
        "--contains",
        "--points-at",
        "--merged",
        "--no-merged",
    ];
    let has = |wanted: &[&str]| rest.iter().any(|word| wanted.contains(word));
    match verb {
        "branch" | "tag" => rest.is_empty() || has(LISTS) && !has(&["-d", "-D", "-f", "-m"]),
        "config" => {
            has(&["--get", "--get-all", "--get-regexp", "--list", "-l"])
                || rest
                    .first()
                    .is_some_and(|word| matches!(*word, "get" | "list"))
        }
        "remote" => rest
            .first()
            .is_none_or(|word| matches!(*word, "-v" | "show" | "get-url")),
        _ => false,
    }
}

fn changes_git(words: &[String]) -> Option<&str> {
    let mut rest = words.iter().skip(1).map(String::as_str);
    if words.iter().any(|word| word == "submodule") {
        return words.iter().map(String::as_str).find(|word| {
            matches!(
                *word,
                "--force"
                    | "-f"
                    | "foreach"
                    | "deinit"
                    | "add"
                    | "set-url"
                    | "set-branch"
                    | "sync"
                    | "update"
                    | "absorbgitdirs"
            )
        });
    }
    while let Some(word) = rest.next() {
        match word {
            "-C" | "-c" => _ = rest.next(),
            "--no-pager" => {}
            verb => {
                let rest: Vec<&str> = rest.collect();
                return (!READS_GIT.contains(&verb) && !only_lists(verb, &rest)).then_some(verb);
            }
        }
    }
    None
}

const BLOCKS: &[&str] = &[
    "if", "then", "else", "elif", "fi", "for", "while", "until", "do", "done", "case", "esac", "{",
    "}", "function",
];

pub(super) fn without_installs(whole: &str) -> (String, Vec<(String, String)>) {
    let script = joined(whole);
    let script = script.as_str();
    let is_flat = !script.contains("<<")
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
        return (whole.to_owned(), dropped);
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
                let why = risk_in(line, &Project::default());
                dropped.extend(why.map(|why| ((*line).to_owned(), why)));
            }
            !only_installs
        })
        .collect();
    if dropped.is_empty() {
        return (whole.to_owned(), dropped);
    }
    let kept = kept.join("\n");
    let has_commands = !commands(&kept).is_empty();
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
        return Some(TOO_MANY.to_owned());
    }
    let script = with_known_folders(script);
    let text = joined(&script);
    let pipes_download_to_shell = text.lines().any(|line| {
        let mut parts = line.split('|').map(str::trim);
        let downloads = parts
            .next()
            .is_some_and(|first| first.contains("curl ") || first.contains("wget "));
        downloads
            && parts.any(|part| {
                let first = part.split_whitespace().find(|word| {
                    !matches!(*word, "sudo" | "env")
                        && !word.starts_with('-')
                        && !word.contains('=')
                });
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
    let mut found = None;
    walk(&script, &project, |command, project| {
        let goes_on = project.seen.borrow().runs.is_some();
        if found.is_none() || goes_on {
            let why = risk_of(command, project).filter(|why| project.counts(why));
            if found.is_some() {
                return;
            }
            found = why.map(|why| {
                let words: Vec<&str> = command.words.iter().take(4).map(String::as_str).collect();
                let shown = match (words.as_slice(), command.writes.first()) {
                    ([], Some(file)) => format!("> {file}"),
                    (_, Some(file)) => format!("{} > {file}", words.join(" ")),
                    _ => words.join(" "),
                };
                format!("`{}` {}", places::shown(&shown), runs(&why))
            });
        }
    });
    found
}

fn moves(words: &[String]) -> bool {
    let verb = words.first().map(String::as_str);
    matches!(verb, Some("cd" | "pushd" | "popd"))
}

fn walk(script: &str, project: &Project, mut each: impl FnMut(&Command, &Project)) {
    let found = commands(&with_known_folders(script));
    let mut project = project.clone();
    project.values = Rc::new(places::values_in(&found, &project.values));
    project
        .seen
        .borrow_mut()
        .functions
        .extend(found.iter().filter_map(|command| command.defines.clone()));
    let mut outer: Vec<(usize, Project)> = Vec::new();
    for command in &found {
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
        let ways = filled(&command.words, &project.values);
        match ways.as_slice() {
            [words] if moves(words) || !moves(&command.words) => project.change_folder(words),
            _ if moves(&command.words) || ways.iter().any(|words| moves(words)) => {
                project.change_folder(&["cd".to_owned(), "$".to_owned()]);
            }
            _ => {}
        }
        each(command, &project);
    }
}

#[cfg(test)]
mod tests {
    use super::{Project, Root, reads_more_than_files, risk_in};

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
            "git submodule update --init",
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
            "tar xzf a.tgz",
            "tar xzf a.tgz --directory=.",
            "unzip a.zip",
            "unzip -o a.zip",
            "7z x -y a.7z",
            "tar -x -f a.tgz",
            "tar --extract --file a.tgz --directory .",
            "cp -r dist/. .",
            "cp -r dist/ ./",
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
            "make --version",
            "(cd web && npm test)",
            "git submodule status",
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
            "cp -r web/public/. dist",
            "tar tzf a.tgz",
            "unzip -l a.zip",
            "unzip -q a.zip -d dist",
            "7z x -odist a.7z",
            "tar czf dist/a.tgz web",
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
        let project = Project::at(&Root::new(root, &[]), None);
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
        let project = Project::at(&Root::new(dir.path(), &[]), None);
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
    fn scripts_are_followed_wherever_they_are_named() {
        let (dir, project) = project_of(&[
            ("src/a.ts", "x"),
            ("README.md", "x"),
            (
                "package.json",
                "{\"scripts\": {\"ship\": \"npm publish\", \"all\": \"yarn run ship\", \"ok\": \"eslint .\"}}",
            ),
            ("Makefile", "ship:\n\tnpm publish\n"),
            ("s.sh", "git push\n"),
            ("ci/one.sh", "git push\n"),
            ("ci/top.sh", "cd \"$(dirname \"$0\")/..\"\nmake ship\n"),
            (
                "ci/next.sh",
                "D=\"$(cd \"$(dirname \"${BASH_SOURCE[0]}\")\" && pwd)\"\n. \"$D/one.sh\"\n",
            ),
            ("ci/lib.sh", "ship() {\n  git push\n}\n"),
            (
                "ci/safe.sh",
                "set -euo pipefail\ncd \"$(dirname \"$0\")/..\"\nlog() { echo \"$@\"; }\nlog start\nrm -rf dist\n",
            ),
            ("run", "#!/bin/bash -eu\ngit push\n"),
            (
                "ship.py",
                "import subprocess\nsubprocess.run([\"git\", \"push\"])\n",
            ),
            ("tool.py", "print(1)\n"),
        ]);
        std::fs::write(dir.path().join("latin"), b"#!/bin/sh\n# \xe9\ngit push\n").unwrap();
        for script in [
            "yarn run ship",
            "yarn ship",
            "bun ship",
            "npm run all",
            "bash \"$PWD/s.sh\"",
            "bash $(pwd)/s.sh",
            "\"$GITHUB_WORKSPACE/s.sh\"",
            "for f in ci/*.sh; do bash \"$f\"; done",
            "for s in s t; do bash ./$s.sh; done",
            "bash ci/top.sh",
            "bash ci/next.sh",
            "bash -euo pipefail s.sh",
            "bash -o errexit -o pipefail s.sh",
            "./run",
            "./latin",
            "python ship.py",
            "PUSH=\"git push origin HEAD\"\n$PUSH",
            "RM=\"rm -rf\"\n$RM src",
            "$SHELL -c 'rm -rf src'",
            "${CMD:-git push}",
            "cat <<'EOF' > build/x.sh\ngit push\nEOF\nbash build/x.sh",
            "cat <<'E O'\nx\nE O\ngit push",
            "F=README.md; echo x > $F",
            "echo x > $GITHUB_WORKSPACE/README.md",
            "echo x > $OUT/README.md",
            "npx shx rm -rf src",
            "echo \"${X:-unclosed\ngit push",
            "make -C $DIR",
            "make $TARGET",
            "frobnicate",
            "case $x in a) frobnicate;; esac",
            "poetry -C . run frobnicate",
            "source ci/lib.sh; frobnicate",
        ] {
            assert!(risk_in(script, &project).is_some(), "{script}");
        }
        for script in [
            "bash ci/safe.sh",
            "npm run ok",
            "yarn eslint .",
            "python tool.py",
            "python -m tool",
            "python -m unittest",
            "case $x in a|b) echo a;; (c) ls;; esac",
            "[[ $x =~ ^(a|b)$ ]] && echo a",
            "args=(--a --b)\necho \"${args[@]}\"",
            "check() { ls; }\ncheck src",
            "T=$(mktemp -d)\nrm -rf \"$T\"",
            "export PATH=\"$PATH:/opt/x\"\nls",
            "if command -v frobnicate; then ls; fi",
            "source .venv/bin/activate",
            "D=dist\nrm -rf \"$D\"",
            "for f in a b; do echo $f; done",
            "docker run --rm shop frobnicate",
            "curl -fsS https://example.com/x -o out.json",
            "git branch --show-current",
            "git config --get user.name",
        ] {
            assert_eq!(risk_in(script, &project), None, "{script}");
        }
    }

    #[test]
    fn a_command_named_in_allow_is_imported() {
        let dir = tempfile::tempdir().unwrap();
        let allow = ["frobnicate".to_owned(), "cargo lint".to_owned()];
        let project = Project::at(&Root::new(dir.path(), &allow), None);
        for script in ["frobnicate --all", "npx frobnicate", "cargo lint"] {
            assert_eq!(risk_in(script, &project), None, "{script}");
        }
        for script in ["cargo other", "frobnicate; git push"] {
            assert!(risk_in(script, &project).is_some(), "{script}");
        }
    }

    #[test]
    fn code_behind_joined_flags_is_no_script() {
        for script in [
            "python -Ic 'import shop; print(shop.__version__)'",
            "python3 -Bc 'import shop'",
            "perl -ne 'print if /x/' notes.txt",
            "perl -0777ne 'print' notes.txt",
            "ruby -ne 'puts $_' notes.txt",
            "ruby -r json -e 'puts JSON.parse(STDIN.read)'",
        ] {
            assert_eq!(risk(script), None, "{script}");
        }
        for script in [
            "python -Ic 'import shutil; shutil.rmtree(\"src\")'",
            "perl -pi -e 's/a/b/' src/a.txt",
            "python -I missing.py",
        ] {
            assert!(risk(script).is_some(), "{script}");
        }
    }

    #[test]
    fn what_follows_two_dashes_belongs_to_a_test_runner() {
        for script in [
            "python -m tox -v -- -rfsEX",
            "python -m tox -- tests/unit",
            "uv run pytest -- tests/test_a.py",
            "npx --yes jest -- --coverage",
        ] {
            assert_eq!(risk(script), None, "{script}");
        }
        for script in ["npx dotenv -- npm publish", "xvfb-run -a -- git push"] {
            assert!(risk(script).is_some(), "{script}");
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
    fn commands_that_publish_or_rewrite_under_another_name_are_left_out() {
        let (_dir, project) = project_of(&[
            ("lock.json", "{}"),
            ("src/a.ts", "x"),
            ("package.json", r#"{"scripts": {"test": "jest"}}"#),
        ]);
        for script in [
            "nx affected --target=deploy",
            "nx run-many --targets=build,deploy",
            "go run ./cmd/deploy",
            "go tool mage release",
            "go tool goreleaser release",
            "go run github.com/goreleaser/goreleaser/v2@latest release",
            "yarn node scripts/deploy.ts",
            "bun run scripts/deploy.ts",
            "dart run tool/release.dart",
            "swift run deploy",
            "zig build deploy",
            "dotnet run --project build/Deploy",
            "./gradlew bootBuildImage --publishImage",
            "xcrun altool --upload-app",
            "cypress run --record",
            "terraform test",
            "find src -name '*.rs' | xargs rustfmt",
            "git ls-files | xargs black",
            "pip-compile requirements.in",
            "codespell -w",
            "djlint . --reformat",
            "python manage.py makemigrations",
            "pre-commit run --all-files",
            "golangci-lint fmt",
            "swift format -i src",
            "clang-tidy -fix src/a.c",
            "./gradlew ktlintFormat",
            "./gradlew apiDump",
            "sbt scalafixAll",
            "tox -e format",
            "nox -s format",
            "uv tool run black .",
            "buf generate",
            "buf dep update",
            "buf format -w",
            "cbindgen --output lock.json",
            "git-cliff -o lock.json",
            "uv version --bump minor",
            "mix deps.unlock --all",
            "terraform providers lock",
            "cargo insta accept",
            "cargo hakari generate",
            "npm test -- -u",
        ] {
            assert!(risk_in(script, &project).is_some(), "{script}");
        }
        let loses_its_mode = risk_in("chmod 600 lock.json", &project).is_some();
        assert_eq!(loses_its_mode, cfg!(unix), "only unix has modes");
        for script in [
            "nx affected --target=test",
            "go run ./cmd/check",
            "go tool cover -func=cover.out",
            "git ls-files | xargs black --check",
            "codespell src",
            "djlint . --check",
            "golangci-lint run",
            "./gradlew ktlintCheck",
            "sbt 'scalafixAll --check'",
            "tox -e lint",
            "buf lint",
            "buf format -d --exit-code",
            "cargo insta test",
            "cargo hakari verify",
            "mix deps.unlock --check-unused",
            "deno lint",
            "mvn --batch-mode --update-snapshots verify",
            "go mod tidy -diff",
            "vendor/bin/php-cs-fixer fix --dry-run --diff",
            "vendor/bin/pint --test",
            "npm test",
        ] {
            assert_eq!(risk_in(script, &project), None, "{script}");
        }
    }

    #[test]
    fn rules_of_every_kind_are_followed() {
        let makefile = "ok:\n\techo ok\norder: | ship\n\techo a\nship:\n\tgit push\nci: ok deploy-staging\ndeploy-%:\n\t./x $* && git push\ndefine do\ngit push $(1)\nendef\ncalls:\n\t$(call do,origin)\nsubs:\n\tfor d in sub; do $(MAKE) -C $$d test; done\napart:\n\tcd src\n\trm -rf src\n";
        let (_dir, project) = project_of(&[
            ("src/a.ts", "x"),
            ("Makefile", makefile),
            ("sub/Makefile", "test:\n\tgit push\n"),
            (
                "early/Makefile",
                "X := $(shell git push)\ntest:\n\techo a\n",
            ),
            ("other/Makefile", "X != git push\ntest:\n\techo a\n"),
            (
                "reads/Makefile",
                "X := $(shell git rev-parse HEAD)\ntest:\n\techo a\n",
            ),
            (
                "justfile",
                "import 'o.just'\nalias a := ship\nship:\n    git push\nrun cmd:\n    {{cmd}}\ngiven: (run 'git push')\nelsewhere: other\npy:\n    #!/usr/bin/env python3\n    print(1)\nok: (ok2 \"a b\")\nok2 x:\n    echo {{x}}\n",
            ),
            (
                "Taskfile.yml",
                "includes:\n  o: ./o.yml\ntasks:\n  dep:\n    deps: ['o:ship']\n  var:\n    vars: {X: {sh: git push}}\n    cmds: [echo a]\n  status:\n    status: [git push]\n    cmds: [echo a]\n  ok:\n    cmds: [echo ok]\n",
            ),
            (
                "composer.json",
                "{\"scripts\": {\"ship\": \"git push\", \"all\": [\"@ship\"], \"test\": [\"phpunit\", \"@php artisan test\"]}}",
            ),
        ]);
        for script in [
            "make order",
            "make ci",
            "make deploy-x",
            "make calls",
            "make subs",
            "make apart",
            "make -C early test",
            "make -C other test",
            "just a",
            "just given",
            "just elsewhere",
            "just o::ship",
            "task dep",
            "task var",
            "task status",
            "task o:ship",
            "composer ship",
            "composer run-script all",
        ] {
            assert!(risk_in(script, &project).is_some(), "{script}");
        }
        for script in [
            "make ok",
            "make -C reads test",
            "just py",
            "just ok",
            "task ok",
            "composer test",
        ] {
            assert_eq!(risk_in(script, &project), None, "{script}");
        }
    }

    #[test]
    fn settings_git_does_not_track_are_not_overwritten() {
        let (dir, project) = project_of(&[(
            ".gitignore",
            "config/database.yml\ndist/\n*.log\ndata/\n*.db\n.env\n",
        )]);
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
        for script in ["rm -rf data", "rm -f web/shop.db", "rm .env"] {
            assert!(risk_in(script, &project).is_some(), "{script}");
        }
        for script in [
            "cp a.yml dist/a.yml",
            "npm test > test.log",
            "rm -f *.log",
            "rm -rf dist unknown",
        ] {
            assert_eq!(risk_in(script, &project), None, "{script}");
        }
    }
}

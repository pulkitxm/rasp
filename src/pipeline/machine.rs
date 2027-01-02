use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{MAIN_SEPARATOR_STR, Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use regex::bytes::Regex;
use serde::{Deserialize, Serialize};
use twox_hash::XxHash3_128;

use super::Loaded;
use super::cache::{Cache, Content, Kept, Reads};
use super::environments::{self, Places};
use super::generated;
use super::graph::Node;
use super::installed;
use super::programs::{self, Names};
use super::started::Started;
use crate::browsers;

pub(super) const JAVA_HOME: &str = "JAVA_HOME";

const CHOSEN_AT_HOME: [&str; 7] = [
    ".cache/node/corepack/lastKnownGood.json",
    ".config/mise/config.toml",
    ".nodenv/version",
    ".pyenv/version",
    ".rbenv/version",
    ".tool-versions",
    ".volta/tools/user/platform.json",
];

const SETTINGS_AT_HOME: [(&str, &[&str]); 8] = [
    ("cargo", &[".cargo/config", ".cargo/config.toml"]),
    (
        "go",
        &[".config/go/env", "Library/Application Support/go/env"],
    ),
    ("gradle", OF_GRADLE_AT_HOME),
    ("gradlew", OF_GRADLE_AT_HOME),
    ("mvn", OF_MAVEN_AT_HOME),
    ("mvnw", OF_MAVEN_AT_HOME),
    ("mypy", &[".config/mypy/config", ".mypy.ini"]),
    (
        "ruff",
        &[
            ".config/ruff/.ruff.toml",
            ".config/ruff/pyproject.toml",
            ".config/ruff/ruff.toml",
        ],
    ),
];
const SETTINGS_BELOW_A_VARIABLE: [(&str, &str, &[&str]); 7] = [
    ("cargo", "CARGO_HOME", &["config", "config.toml"]),
    ("go", "APPDATA", &["go/env"]),
    ("go", "GOENV", &[""]),
    ("go", "XDG_CONFIG_HOME", &["go/env"]),
    ("mypy", "XDG_CONFIG_HOME", &["mypy/config"]),
    ("ruff", "APPDATA", OF_RUFF),
    ("ruff", "XDG_CONFIG_HOME", OF_RUFF),
];
const OF_RUFF: &[&str] = &["ruff/.ruff.toml", "ruff/pyproject.toml", "ruff/ruff.toml"];
const OF_GRADLE_AT_HOME: &[&str] = &[
    ".gradle/gradle.properties",
    ".gradle/init.gradle",
    ".gradle/init.gradle.kts",
];
const OF_MAVEN_AT_HOME: &[&str] = &[".m2/settings.xml", ".m2/toolchains.xml"];

const READ_BY_TOOLS: [&str; 73] = [
    "BUNDLE_GEMFILE",
    "CC",
    "CFLAGS",
    "CGO_CFLAGS",
    "CGO_CPPFLAGS",
    "CGO_CXXFLAGS",
    "CGO_LDFLAGS",
    "CI",
    "CLASSPATH",
    "CPATH",
    "CPLUS_INCLUDE_PATH",
    "CPPFLAGS",
    "CXX",
    "CXXFLAGS",
    "C_INCLUDE_PATH",
    "ESLINT_USE_FLAT_CONFIG",
    "GEM_HOME",
    "GEM_PATH",
    "GODEBUG",
    "GOENV_VERSION",
    "GRADLE_OPTS",
    "GRADLE_USER_HOME",
    "JAVACMD",
    JAVA_HOME,
    "JAVA_OPTS",
    "JAVA_TOOL_OPTIONS",
    "JDK_JAVAC_OPTIONS",
    "JDK_JAVA_OPTIONS",
    "LANG",
    "LANGUAGE",
    "LC_ALL",
    "LC_COLLATE",
    "LC_CTYPE",
    "LDFLAGS",
    "LIBRARY_PATH",
    "MAVEN_ARGS",
    "MAVEN_OPTS",
    "MYPYPATH",
    "NODENV_VERSION",
    "NODE_ENV",
    "NODE_OPTIONS",
    "NODE_PATH",
    "PHPRC",
    "PHP_INI_SCAN_DIR",
    "PKG_CONFIG_PATH",
    "PYENV_VERSION",
    "PYRIGHT_PYTHON_FORCE_VERSION",
    "PYRIGHT_PYTHON_PYLANCE_VERSION",
    "PYTEST_ADDOPTS",
    "PYTEST_PLUGINS",
    "PYTHONDEVMODE",
    "PYTHONHASHSEED",
    "PYTHONHOME",
    "PYTHONNOUSERSITE",
    "PYTHONOPTIMIZE",
    "PYTHONPATH",
    "PYTHONSAFEPATH",
    "PYTHONUTF8",
    "PYTHONWARNINGS",
    "RACK_ENV",
    "RAILS_ENV",
    "RBENV_VERSION",
    "RUBYLIB",
    "RUBYOPT",
    "RUFF_CONFIG",
    "RUSTDOCFLAGS",
    "SDKROOT",
    "TOOLCHAINS",
    "TZ",
    "UV_PROJECT_ENVIRONMENT",
    "UV_PYTHON",
    "VIRTUAL_ENV",
    "_JAVA_OPTIONS",
];

const OF_JAVA: [&str; 3] = ["GRADLE_USER_HOME", "JAVACMD", JAVA_HOME];

const OF_GRADLE: &str = "ORG_GRADLE_PROJECT_";

const OF_ONE_RUN: [&str; 50] = [
    "ACTIONS_CACHE_URL",
    "ACTIONS_ID_TOKEN_REQUEST_TOKEN",
    "ACTIONS_ID_TOKEN_REQUEST_URL",
    "ACTIONS_RESULTS_URL",
    "ACTIONS_RUNTIME_TOKEN",
    "ACTIONS_RUNTIME_URL",
    "BASH_ENV",
    "CIRCLE_BUILD_NUM",
    "CIRCLE_BUILD_URL",
    "CIRCLE_OIDC_TOKEN",
    "CIRCLE_OIDC_TOKEN_V2",
    "CIRCLE_TOKEN",
    "CIRCLE_WORKFLOW_ID",
    "CIRCLE_WORKFLOW_JOB_ID",
    "CIRCLE_WORKFLOW_WORKSPACE_ID",
    "CI_CONCURRENT_ID",
    "CI_CONCURRENT_PROJECT_ID",
    "CI_DEPENDENCY_PROXY_PASSWORD",
    "CI_DEPLOY_PASSWORD",
    "CI_JOB_ID",
    "CI_JOB_STARTED_AT",
    "CI_JOB_TOKEN",
    "CI_JOB_URL",
    "CI_PIPELINE_CREATED_AT",
    "CI_PIPELINE_ID",
    "CI_PIPELINE_IID",
    "CI_PIPELINE_URL",
    "CI_REGISTRY_PASSWORD",
    "CI_REPOSITORY_URL",
    "CI_RUNNER_ID",
    "CI_RUNNER_SHORT_TOKEN",
    "GH_TOKEN",
    "GITHUB_ACTION",
    "GITHUB_ACTION_PATH",
    "GITHUB_ENV",
    "GITHUB_EVENT_PATH",
    "GITHUB_OUTPUT",
    "GITHUB_PATH",
    "GITHUB_RUN_ATTEMPT",
    "GITHUB_RUN_ID",
    "GITHUB_RUN_NUMBER",
    "GITHUB_STATE",
    "GITHUB_STEP_SUMMARY",
    "GITHUB_TOKEN",
    "RUNNER_NAME",
    "RUNNER_TEMP",
    "RUNNER_TRACKING_ID",
    "TEMP",
    "TMP",
    "TMPDIR",
];

const FOLDERS_OF_THE_CI: [&str; 9] = [
    ".appveyor",
    ".azure-pipelines",
    ".buildkite",
    ".circleci",
    ".forgejo",
    ".gitea",
    ".github",
    ".gitlab",
    ".woodpecker",
];
const FILES_OF_THE_CI: [&str; 9] = [
    ".appveyor",
    ".cirrus",
    ".drone",
    ".gitlab-ci",
    ".travis",
    ".woodpecker",
    "appveyor",
    "azure-pipelines",
    "bitbucket-pipelines",
];

const BUILT_INTO_THE_SHELL: [&str; 7] = ["echo", "false", "kill", "printf", "pwd", "test", "true"];

const CALLED_BY_NAME: [(&str, &[&str]); 2] = [
    ("just", &["justfile", "Justfile", ".justfile"]),
    ("make", &["GNUmakefile", "makefile", "Makefile"]),
];

const OF_GIT: [&str; 47] = [
    "GIT_ADVICE",
    "GIT_ALLOW_PROTOCOL",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_ASKPASS",
    "GIT_ATTR_",
    "GIT_AUTHOR_",
    "GIT_CEILING_DIRECTORIES",
    "GIT_COMMITTER_",
    "GIT_COMMON_DIR",
    "GIT_CONFIG",
    "GIT_CURL_VERBOSE",
    "GIT_DEFAULT_",
    "GIT_DIFF_",
    "GIT_DIR",
    "GIT_DISCOVERY_ACROSS_FILESYSTEM",
    "GIT_EDITOR",
    "GIT_EXEC_PATH",
    "GIT_EXTERNAL_DIFF",
    "GIT_FLUSH",
    "GIT_GLOB_PATHSPECS",
    "GIT_HTTP_",
    "GIT_ICASE_PATHSPECS",
    "GIT_IMPLICIT_WORK_TREE",
    "GIT_INDEX_",
    "GIT_INTERNAL_",
    "GIT_LITERAL_PATHSPECS",
    "GIT_MERGE_",
    "GIT_NAMESPACE",
    "GIT_NOGLOB_PATHSPECS",
    "GIT_NO_",
    "GIT_OBJECT_DIRECTORY",
    "GIT_OPTIONAL_LOCKS",
    "GIT_PAGER",
    "GIT_PREFIX",
    "GIT_PROTOCOL",
    "GIT_PROXY_",
    "GIT_PUSH_",
    "GIT_QUARANTINE_PATH",
    "GIT_REFLOG_ACTION",
    "GIT_REPLACE_REF_BASE",
    "GIT_SEQUENCE_EDITOR",
    "GIT_SHALLOW_FILE",
    "GIT_SSH",
    "GIT_SSL_",
    "GIT_TERMINAL_PROMPT",
    "GIT_TRACE",
    "GIT_WORK_TREE",
];

const OF_THE_TERMINAL: [&str; 12] = [
    "COLORTERM",
    "COLUMNS",
    "FORCE_COLOR",
    "HOME",
    "LINES",
    "NO_COLOR",
    "OLDPWD",
    "PATH",
    "PWD",
    "SHLVL",
    "TERM",
    "_",
];

const BEFORE_A_NAME: [&[u8]; 13] = [
    b"(",
    b"[",
    b"{",
    b"!(",
    b".get(",
    b".fetch(",
    b".key?(",
    b"::var(",
    b"::var_os(",
    b"iron[",
    b"iron.get(",
    b"iron.setdefault(",
    b"ironmentvariable(",
];

fn starts_with(text: &[u8], start: &[u8]) -> bool {
    text.get(..start.len())
        .is_some_and(|text| text.eq_ignore_ascii_case(start))
}

fn name_at(text: &[u8]) -> Option<&str> {
    let is_in_a_name = |byte: &u8| byte.is_ascii_alphanumeric() || *byte == b'_';
    let end = text.iter().position(|byte| !is_in_a_name(byte));
    let name = std::str::from_utf8(text.get(..end.unwrap_or(text.len()))?).ok()?;
    name.starts_with(|first: char| !first.is_ascii_digit())
        .then_some(name)
}

fn quoted(text: &[u8]) -> Option<&str> {
    let text = text.trim_ascii_start();
    let is_quote = |first: &&u8| matches!(first, b'"' | b'\'' | b'`');
    _ = text.first().filter(is_quote)?;
    name_at(text.get(1..)?)
}

fn read_at<'a>(before: &[u8], after: &'a [u8]) -> Option<&'a str> {
    if before.ends_with(b"_SER") {
        return quoted(after.strip_prefix(b"ER[")?);
    }
    let owner = before
        .split_last_chunk::<2>()
        .filter(|(_, last)| last.eq_ignore_ascii_case(b"en"))
        .map(|(owner, _)| owner)?;
    if let Some(start) = BEFORE_A_NAME.iter().find(|start| starts_with(after, start)) {
        let inside = after.get(start.len()..)?;
        let is_bare = *start == b"{";
        return quoted(inside).or_else(|| is_bare.then(|| name_at(inside)).flatten());
    }
    let member = after.strip_prefix(b"?").unwrap_or(after);
    let is_of_the_process = owner.ends_with(b"process.") || owner.ends_with(b"import.meta.");
    is_of_the_process
        .then(|| name_at(member.strip_prefix(b".")?))
        .flatten()
}

fn in_code(text: &[u8]) -> impl Iterator<Item = &str> {
    memchr::memchr2_iter(b'v', b'V', text)
        .filter_map(|at| read_at(text.get(..at)?, text.get(at + 1..)?))
}

fn in_scripts(text: &[u8]) -> impl Iterator<Item = &str> {
    memchr::memchr_iter(b'$', text).filter_map(|at| {
        let after = text.get(at + 1..)?;
        name_at(
            after
                .strip_prefix(b"{")
                .or_else(|| after.strip_prefix(b"("))
                .unwrap_or(after),
        )
    })
}

static READS_THE_ENVIRONMENT: LazyLock<Regex> = LazyLock::new(|| {
    let ways = r"process\.env|node:process|Bun\.env|\benviron|getenv|[gG]et[eE]nv|LookupEnv|expandvars|printenv|\bENV\b|env::|\$_ENV";
    #[expect(
        clippy::unwrap_used,
        reason = "the pattern is fixed and a test reads it"
    )]
    Regex::new(ways).unwrap()
});

fn like_variables(text: &[u8]) -> impl Iterator<Item = &str> {
    let reads = READS_THE_ENVIRONMENT.is_match(text);
    let text = text.get(..if reads { text.len() } else { 0 });
    text.unwrap_or_default()
        .split(|byte| !byte.is_ascii_alphanumeric() && *byte != b'_')
        .filter(|word| {
            let of_a_name =
                |byte: &u8| byte.is_ascii_uppercase() || byte.is_ascii_digit() || *byte == b'_';
            word.len() > 1
                && word.first().is_some_and(u8::is_ascii_uppercase)
                && word.iter().all(of_a_name)
        })
        .filter_map(|word| std::str::from_utf8(word).ok())
}

fn is_a_script(name: &str) -> bool {
    let last = name.rsplit('/').next().unwrap_or(name);
    let (stem, end) = last.rsplit_once('.').unwrap_or((last, ""));
    matches!(end, "sh" | "bash" | "mk" | "just" | "yml" | "yaml")
        || matches!(stem, "Makefile" | "makefile" | "GNUmakefile" | "justfile")
        || last == "package.json"
}

fn is_of_the_ci(name: &str) -> bool {
    let mut folders = name.split('/');
    let last = folders.next_back().unwrap_or(name);
    let stem = last
        .strip_suffix(".yml")
        .or_else(|| last.strip_suffix(".yaml"));
    last == "Jenkinsfile"
        || stem.is_some_and(|stem| {
            FILES_OF_THE_CI.contains(&stem)
                || folders.any(|folder| FOLDERS_OF_THE_CI.contains(&folder))
        })
}

pub(super) fn set(path: &mut OsString, folder: &Path, name: &str) {
    path.clear();
    path.push(folder);
    path.push(MAIN_SEPARATOR_STR);
    if cfg!(windows) {
        path.push(name.replace('/', MAIN_SEPARATOR_STR));
    } else {
        path.push(name);
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub(super) struct Named {
    variables: Names,
    programs: Names,
}

fn add<'a>(names: &mut Names, found: impl Iterator<Item = &'a str>) {
    for name in found {
        if !names.contains(name) {
            _ = names.insert(name.to_owned());
        }
    }
}

fn is_binary(text: &[u8]) -> bool {
    const LOOK: usize = 8192;
    memchr::memchr(0, text.get(..LOOK).unwrap_or(text)).is_some()
}

fn names_in(dir: &Path, files: &[String], kept: &[Option<Kept>]) -> Named {
    let mut named = Named::default();
    let mut path = OsString::new();
    let files = files.iter().enumerate();
    for (at, file) in files.filter(|(_, file)| !is_of_the_ci(file)) {
        let text = if let Some(Some(kept)) = kept.get(at) {
            Cow::Borrowed(kept.bytes())
        } else {
            set(&mut path, dir, file);
            let Ok(text) = rasp_write::read(Path::new(&path)) else {
                continue;
            };
            Cow::Owned(text)
        };
        if is_binary(&text) {
            continue;
        }
        add(&mut named.variables, in_code(&text));
        add(&mut named.variables, like_variables(&text));
        if is_a_script(file) || text.starts_with(b"#!") {
            add(&mut named.variables, in_scripts(&text));
        }
        if programs::may_start_programs(file) {
            add(
                &mut named.programs,
                programs::programs_in(file, &text).into_iter(),
            );
        }
        if file.rsplit('/').next() == Some("binding.gyp") {
            let needed = programs::to_build_an_addon();
            add(&mut named.programs, needed.into_iter());
        }
    }
    named
}

fn known_names(cache: &Cache, dir: &Path, content: &Content) -> Arc<Named> {
    static KNOWN: Mutex<BTreeMap<String, Arc<Named>>> = Mutex::new(BTreeMap::new());
    if content.files.is_empty() {
        return Arc::default();
    }
    let hash = content.hash.as_str();
    let kept = || content.kept.lock().unwrap_or_else(PoisonError::into_inner);
    let kept = std::mem::take(&mut *kept());
    let known = || KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(named) = known().get(hash) {
        return Arc::clone(named);
    }
    let named = Arc::new(cache.named(hash).unwrap_or_else(|| {
        let named = names_in(dir, &content.files, &kept);
        cache.keep_named(hash, &named);
        named
    }));
    drop(known().insert(hash.to_owned(), Arc::clone(&named)));
    named
}

fn is_the_same(left: &str, right: &str) -> bool {
    if cfg!(windows) {
        left.eq_ignore_ascii_case(right)
    } else {
        left == right
    }
}

struct Variable {
    name: String,
    value: OsString,
    is_read_by_tools: bool,
}

static SET: LazyLock<Vec<Variable>> = LazyLock::new(|| {
    let mut set: Vec<_> = std::env::vars_os()
        .filter_map(|(name, value)| Some((name.into_string().ok()?, value)))
        .filter(|(name, _)| {
            !OF_THE_TERMINAL.iter().any(|own| is_the_same(own, name))
                && !OF_GIT.iter().any(|own| name.starts_with(own))
                && !name.starts_with("RASP_")
        })
        .map(|(name, value)| Variable {
            is_read_by_tools: READ_BY_TOOLS.iter().any(|read| is_the_same(read, &name))
                || name.starts_with(OF_GRADLE),
            name,
            value,
        })
        .collect();
    set.sort_unstable_by(|left, right| left.name.cmp(&right.name));
    set
});

fn add_variables(all: &mut Vec<u8>, node: &Node, named: &[Arc<Named>], has_java: bool) {
    let run = node.spec.run.as_deref().into_iter();
    let in_the_task: Vec<&str> = run
        .chain(node.spec.env.values().map(String::as_str))
        .flat_map(|text| in_scripts(text.as_bytes()).chain(like_variables(text.as_bytes())))
        .collect();
    for variable in SET.iter() {
        let name = variable.name.as_str();
        if node.spec.env.contains_key(name) {
            continue;
        }
        let is_in_the_task = in_the_task.iter().any(|named| is_the_same(named, name));
        let is_in_a_file = named.iter().any(|named| {
            let variables = &named.variables;
            variables.contains(name)
                || cfg!(windows) && variables.iter().any(|named| is_the_same(named, name))
        });
        let is_read_by_a_tool = variable.is_read_by_tools
            && (has_java || !OF_JAVA.iter().any(|own| is_the_same(own, name)));
        if is_in_the_task || is_in_a_file || is_read_by_a_tool {
            all.extend(name.as_bytes());
            let is_of_one_run = OF_ONE_RUN.iter().any(|own| is_the_same(own, name));
            if is_in_the_task || !is_of_one_run {
                all.push(b'=');
                all.extend(variable.value.as_encoded_bytes());
            }
            all.push(0);
        }
    }
}

fn add_called_file(programs: &mut Names, dir: &Path, name: &str) {
    let text = std::fs::read(dir.join(name)).ok();
    if let Some(text) = text.filter(|text| !is_binary(text)) {
        add(programs, programs::programs_in(name, &text).into_iter());
    }
}

fn words_of(text: &str) -> impl Iterator<Item = &str> {
    let is_around_a_word = |sign: char| sign.is_whitespace() || "\"'`();&|<>=$".contains(sign);
    text.split(is_around_a_word).filter(|word| !word.is_empty())
}

const NAME_A_FILE_TO_READ: [&str; 14] = [
    "--config",
    "--config-file",
    "--env-file",
    "--env-file-if-exists",
    "--experimental-loader",
    "--import",
    "--loader",
    "--project",
    "--rcfile",
    "--require",
    "--settings",
    "-c",
    "-p",
    "-r",
];

fn files_to_start_with<'a>(run: &'a str, dir: &Path) -> Vec<&'a str> {
    let first = run.trim_start().split([';', '|', '&', '\n']).next();
    let trimmed = |word: &'a str| word.trim_matches(|sign: char| "\"'`()".contains(sign));
    let mut found = Vec::new();
    let mut before = "";
    for word in first.unwrap_or_default().split_whitespace().map(trimmed) {
        let option = std::mem::replace(&mut before, word);
        let (option, file) = word
            .split_once('=')
            .filter(|(name, _)| name.starts_with("--"))
            .unwrap_or((option, word));
        let is_written = matches!(option, "-o" | ">" | ">>" | "--output");
        let is_read = NAME_A_FILE_TO_READ.contains(&option);
        let path = dir.join(file);
        if !file.is_empty()
            && !is_written
            && path.is_file()
            && (is_read || file.contains('/') && super::cache::is_a_program(&path))
        {
            found.push(file);
        }
    }
    found
}

static ASKS_GIT: LazyLock<regex::Regex> = LazyLock::new(|| {
    let asks = concat!(
        r"\bgit(?:\.exe)?(?:\s+-[cC]\s+\S+|\s+--\S+)*\s+",
        "(describe|diff|for-each-ref|log|name-rev|rev-list|rev-parse|shortlog|show|status|",
        r"symbolic-ref|tag)\b(\s+--show-)?",
    );
    #[expect(
        clippy::unwrap_used,
        reason = "the pattern is fixed and a test reads it"
    )]
    regex::Regex::new(asks).unwrap()
});

fn add_answers_of_git(all: &mut Vec<u8>, run: &str, dir: &Path) {
    let asked: BTreeSet<&str> = ASKS_GIT
        .captures_iter(run)
        .filter(|found| found.get(2).is_none())
        .filter_map(|found| Some(found.get(1)?.as_str()))
        .collect();
    if asked.is_empty() {
        return;
    }
    let reads_the_tree =
        asked.contains("diff") || asked.contains("status") || run.contains("--dirty");
    let questions: [(bool, &[&str]); 4] = [
        (true, &["rev-parse", "--quiet", "--verify", "HEAD"]),
        (true, &["symbolic-ref", "--quiet", "HEAD"]),
        (true, &["for-each-ref", "refs/tags"]),
        (reads_the_tree, &["status", "--porcelain=v2", "-z"]),
    ];
    for (_, question) in questions.iter().filter(|(is_asked, _)| *is_asked) {
        if let Ok(answer) = crate::hooks::git::look(dir, question) {
            all.extend(answer.stdout);
        }
        all.push(0);
    }
}

fn add_environments(
    all: &mut Vec<u8>,
    loaded: &Loaded,
    node: &Node,
    read: &[(&Path, &Content)],
    starts_python: bool,
) {
    let run = node.spec.run.as_deref().unwrap_or_default();
    let set = node.spec.env.values().map(String::as_str);
    let places = Places {
        dir: &node.dir,
        top: loaded.around.top(),
        words: std::iter::once(run)
            .chain(set)
            .flat_map(words_of)
            .flat_map(|word| word.split(if cfg!(windows) { ';' } else { ':' }))
            .filter(|word| !word.is_empty())
            .collect(),
        read,
        needs_python: starts_python || environments::has_python(read),
    };
    places.add_to(all);
}

fn programs_of(node: &Node, named: &[Arc<Named>]) -> Names {
    let run = node.spec.run.as_deref().unwrap_or_default();
    let words = run.split(|sign: char| !sign.is_alphanumeric() && !"_-+.".contains(sign));
    let mut programs: Names = words
        .filter(|word| {
            word.starts_with(char::is_alphabetic) && !BUILT_INTO_THE_SHELL.contains(word)
        })
        .map(ToOwned::to_owned)
        .collect();
    if programs.contains("cargo") {
        let commands: Names = programs
            .iter()
            .map(|word| format!("cargo-{word}"))
            .collect();
        programs.extend(commands);
    }
    for (program, files) in CALLED_BY_NAME {
        if programs.contains(program) {
            for file in files {
                add_called_file(&mut programs, &node.dir, file);
            }
        }
    }
    let made = Reads::new(&node.spec.outputs, &[], false).ok();
    let is_made = |word: &str| {
        let name = word.strip_prefix("./").unwrap_or(word);
        made.as_ref().is_some_and(|made| made.file(name))
    };
    for word in words_of(run).filter(|word| !is_made(word)) {
        add_called_file(&mut programs, &node.dir, word);
    }
    add(
        &mut programs,
        programs::programs_in("", run.as_bytes()).into_iter(),
    );
    for named in named {
        add(&mut programs, named.programs.iter().map(String::as_str));
    }
    if std::env::var_os("VIRTUAL_ENV").is_some() {
        _ = programs.insert("python".to_owned());
    }
    programs
}

fn add_scripts_of_packages(programs: &mut Names, node: &Node, root: &Path) {
    let folders = node.dir.ancestors();
    for folder in folders.take_while(|folder| folder.starts_with(root)) {
        add_called_file(programs, folder, "package.json");
    }
}

pub(super) fn fingerprint(
    cache: &Cache,
    loaded: &Loaded,
    node: &Node,
    read: &[(&Path, &Content)],
) -> String {
    let named: Vec<Arc<Named>> = read
        .iter()
        .map(|(dir, content)| known_names(cache, dir, content))
        .filter(|named| !named.variables.is_empty() || !named.programs.is_empty())
        .collect();
    let mut programs = programs_of(node, &named);
    let starts_python = programs::starts_python(&programs);
    let mut tools = programs::tools(&loaded.around, programs.clone());
    if tools.contains_key("node") {
        add_scripts_of_packages(&mut programs, node, &loaded.root);
        tools = programs::tools(&loaded.around, programs);
    }
    let mut all = Vec::new();
    let run = node.spec.run.as_deref().unwrap_or_default();
    let own = read.first().map_or(&[][..], |(_, content)| &content.files);
    let is_known = |name: &str| own.iter().any(|file| file == name);
    for file in files_to_start_with(run, &node.dir) {
        if !is_known(file.strip_prefix("./").unwrap_or(file)) {
            programs::add_file(&loaded.around, &mut all, &node.dir.join(file));
        }
    }
    for file in super::step::named_by_settings_of_programs(node, loaded, own) {
        programs::add_file(&loaded.around, &mut all, &file);
    }
    add_answers_of_git(&mut all, run, &node.dir);
    add_variables(&mut all, node, &named, tools.contains_key("java"));
    for tool in tools.values() {
        all.extend(&tool.seen);
    }
    add_environments(&mut all, loaded, node, read, starts_python);
    if tools.contains_key(programs::BROWSERS) {
        for file in browsers::packages_above(&node.dir, &loaded.root) {
            programs::add_file(&loaded.around, &mut all, &file);
        }
        let set = node.spec.env.iter();
        for browser in set.filter_map(|(name, value)| browsers::chosen_by(name, value)) {
            let mut started = Started::default();
            started.add(&loaded.around, &browser);
            all.extend(started.seen);
        }
    }
    if tools.contains_key("node") {
        installed::add(
            &loaded.around,
            &mut all,
            node,
            loaded.around.top(),
            &installed::OF_NODE,
        );
        generated::add(&loaded.around, &mut all, node, read);
    }
    if tools.contains_key("php") {
        installed::add(
            &loaded.around,
            &mut all,
            node,
            loaded.around.top(),
            &installed::OF_PHP,
        );
    }
    if let Some(home) = std::env::home_dir() {
        let settings = SETTINGS_AT_HOME.iter();
        let settings = settings.filter(|(name, _)| tools.contains_key(*name));
        let chosen = CHOSEN_AT_HOME
            .iter()
            .chain(settings.flat_map(|(_, files)| files.iter()))
            .map(|name| home.join(name));
        for file in chosen.filter(|file| file.is_file()) {
            programs::add_file(&loaded.around, &mut all, &file);
        }
    }
    for (_, variable, names) in SETTINGS_BELOW_A_VARIABLE
        .iter()
        .filter(|(tool, ..)| tools.contains_key(*tool))
    {
        let folder = programs::variable(variable);
        let files = names
            .iter()
            .filter_map(|name| Some(folder.as_ref()?.join(name).components().collect()));
        for file in files.filter(|file: &PathBuf| file.is_file()) {
            programs::add_file(&loaded.around, &mut all, &file);
        }
    }
    format!("{:032x}", XxHash3_128::oneshot(&all))
}

#[cfg(test)]
mod tests;

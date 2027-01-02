use std::borrow::Cow;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{MAIN_SEPARATOR_STR, Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use sysinfo::System;
use twox_hash::XxHash3_128;

use super::Loaded;
use super::brought::{Brought, Seen, files_before};
use super::cache::{Cache, Content, Kept, Reads};
use super::graph::Node;
use super::programs::{self, Names, Tools};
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

const READ_BY_TOOLS: [&str; 43] = [
    "BUNDLE_GEMFILE",
    "CC",
    "CFLAGS",
    "CPPFLAGS",
    "CXX",
    "CXXFLAGS",
    "GEM_HOME",
    "GEM_PATH",
    "GOENV_VERSION",
    "GRADLE_OPTS",
    JAVA_HOME,
    "JAVA_TOOL_OPTIONS",
    "JDK_JAVA_OPTIONS",
    "LANG",
    "LANGUAGE",
    "LC_ALL",
    "LC_COLLATE",
    "LC_CTYPE",
    "LDFLAGS",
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
    "PYTEST_ADDOPTS",
    "PYTHONDEVMODE",
    "PYTHONHASHSEED",
    "PYTHONOPTIMIZE",
    "PYTHONPATH",
    "PYTHONUTF8",
    "PYTHONWARNINGS",
    "RACK_ENV",
    "RAILS_ENV",
    "RBENV_VERSION",
    "RUBYLIB",
    "RUBYOPT",
    "TZ",
    "VIRTUAL_ENV",
];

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
                && !name.starts_with("GIT_")
                && !name.starts_with("RASP_")
        })
        .map(|(name, value)| Variable {
            is_read_by_tools: READ_BY_TOOLS.iter().any(|read| is_the_same(read, &name)),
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
        .flat_map(|text| in_scripts(text.as_bytes()))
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
        let is_read_by_a_tool = variable.is_read_by_tools && (has_java || name != JAVA_HOME);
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
    let is_around_a_word = |sign: char| sign.is_whitespace() || "\"'`();&|<>=$".contains(sign);
    let made = Reads::new(&node.spec.outputs, &[], false).ok();
    let is_made = |word: &str| {
        let name = word.strip_prefix("./").unwrap_or(word);
        made.as_ref().is_some_and(|made| made.file(name))
    };
    for word in run
        .split(is_around_a_word)
        .filter(|word| !word.is_empty() && !is_made(word))
    {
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

#[derive(Debug, Default)]
pub(super) struct Machine {
    variables: Vec<u8>,
    pub(super) tools: Tools,
    pub(super) files: Seen,
    pub(super) at_home: Seen,
}

impl Machine {
    pub(super) fn holding(tools: Tools) -> Self {
        Self {
            tools,
            ..Self::default()
        }
    }

    pub(super) fn look(
        cache: &Cache,
        loaded: &Loaded,
        node: &Node,
        read: &[(&Path, &Content)],
        brought: &[&Brought],
    ) -> Option<Self> {
        let named: Vec<Arc<Named>> = read
            .iter()
            .map(|(dir, content)| known_names(cache, dir, content))
            .collect();
        let around = &loaded.around;
        let mut programs = programs_of(node, &named);
        let mut tools = programs::tools(around, programs.clone(), brought)?;
        if tools.contains_key("node") {
            add_scripts_of_packages(&mut programs, node, &loaded.root);
            tools = programs::tools(around, programs, brought)?;
        }
        let mut variables = Vec::new();
        add_variables(&mut variables, node, &named, tools.contains_key("java"));
        let whole = |file: PathBuf| {
            let mut seen = Vec::new();
            programs::add_file(around, &mut seen, &file);
            (file, seen)
        };
        let mut files = Vec::new();
        if tools.contains_key(programs::BROWSERS) {
            let packages = browsers::packages_above(&node.dir, &loaded.root);
            files.extend(packages.into_iter().map(whole));
            let set = node.spec.env.iter();
            for browser in set.filter_map(|(name, value)| browsers::chosen_by(name, value)) {
                let mut started = Started::default();
                started.add(around, &browser);
                files.push((browser, started.seen));
            }
        }
        let chosen = std::env::home_dir().into_iter();
        let chosen = chosen.flat_map(|home| CHOSEN_AT_HOME.map(|name| home.join(name)));
        let at_home = chosen.filter(|file| file.is_file()).map(whole).collect();
        Some(Self {
            variables,
            tools,
            files: files_before(brought, files)?,
            at_home: files_before(brought, at_home)?,
        })
    }

    pub(super) fn fingerprint(&self) -> String {
        let mut all = self.variables.clone();
        for tool in self.tools.values() {
            tool.add_to(&mut all);
        }
        for (_, seen) in self.files.iter().chain(&self.at_home) {
            all.extend(seen);
        }
        format!("{:032x}", XxHash3_128::oneshot(&all))
    }
}

pub(super) fn system() -> &'static str {
    static SYSTEM: LazyLock<String> = LazyLock::new(|| {
        let version = System::os_version().or_else(System::kernel_version);
        let [name, version] = [System::name(), version].map(Option::unwrap_or_default);
        format!("{name} {version} {}", System::cpu_arch())
    });
    &SYSTEM
}

#[cfg(test)]
mod tests;

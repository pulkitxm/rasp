use std::borrow::Cow;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{MAIN_SEPARATOR_STR, Path};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use twox_hash::XxHash3_128;

use super::Loaded;
use super::cache::{Cache, Content, Kept, Reads};
use super::called::{self, Called};
use super::graph::Node;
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

const READ_BY_TOOLS: [&str; 90] = [
    "BABEL_ENV",
    "BROWSERSLIST",
    "BROWSERSLIST_ENV",
    "BUNDLE_GEMFILE",
    "BUNDLE_PATH",
    "BUNDLE_WITH",
    "BUNDLE_WITHOUT",
    "BUN_ENV",
    "CC",
    "CFLAGS",
    "CGO_CFLAGS",
    "CGO_CPPFLAGS",
    "CGO_CXXFLAGS",
    "CGO_LDFLAGS",
    "CMAKE_BUILD_TYPE",
    "CMAKE_GENERATOR",
    "CMAKE_PREFIX_PATH",
    "CMAKE_TOOLCHAIN_FILE",
    "COVERAGE_PROCESS_START",
    "CPATH",
    "CPLUS_INCLUDE_PATH",
    "CPPFLAGS",
    "CXX",
    "CXXFLAGS",
    "C_INCLUDE_PATH",
    "DJANGO_SETTINGS_MODULE",
    "DOTNET_ROOT",
    "DYLD_LIBRARY_PATH",
    "FLASK_ENV",
    "GEM_HOME",
    "GEM_PATH",
    "GODEBUG",
    "GOENV_VERSION",
    "GRADLE_OPTS",
    JAVA_HOME,
    "JAVA_TOOL_OPTIONS",
    "JDK_JAVA_OPTIONS",
    "JRUBY_OPTS",
    "LANG",
    "LANGUAGE",
    "LC_ALL",
    "LC_COLLATE",
    "LC_CTYPE",
    "LC_MESSAGES",
    "LC_NUMERIC",
    "LC_TIME",
    "LDFLAGS",
    "LD_LIBRARY_PATH",
    "LD_PRELOAD",
    "LIBRARY_PATH",
    "MACOSX_DEPLOYMENT_TARGET",
    "MAVEN_OPTS",
    "MIX_ENV",
    "MYPYPATH",
    "NODENV_VERSION",
    "NODE_ENV",
    "NODE_OPTIONS",
    "NODE_PATH",
    "PERL5LIB",
    "PERL5OPT",
    "PHPRC",
    "PHP_INI_SCAN_DIR",
    "PKG_CONFIG_PATH",
    "PLAYWRIGHT_BROWSERS_PATH",
    "PYENV_VERSION",
    "PYTEST_ADDOPTS",
    "PYTHONDEVMODE",
    "PYTHONHASHSEED",
    "PYTHONHOME",
    "PYTHONOPTIMIZE",
    "PYTHONPATH",
    "PYTHONUTF8",
    "PYTHONWARNINGS",
    "RACK_ENV",
    "RAILS_ENV",
    "RBENV_VERSION",
    "RSPEC_OPTS",
    "RUBYLIB",
    "RUBYOPT",
    "SDKROOT",
    "SOURCE_DATE_EPOCH",
    "SPEC_OPTS",
    "TSX_TSCONFIG_PATH",
    "TS_NODE_COMPILER_OPTIONS",
    "TS_NODE_PROJECT",
    "TZ",
    "UV_PYTHON",
    "UV_RESOLUTION",
    "VIRTUAL_ENV",
    "XDEBUG_MODE",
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

const BEFORE_A_NAME: [&[u8]; 25] = [
    b"(",
    b"[",
    b"{",
    b"!(",
    b":",
    b" = ",
    b"var=",
    b"().get(",
    b"()[",
    b".get(",
    b".fetch(",
    b".has(",
    b".has_key?(",
    b".include?(",
    b".key?(",
    b"::var(",
    b"::var_os(",
    b"iron[",
    b"iron.get(",
    b"iron.pop(",
    b"iron.setdefault(",
    b"ironb[b",
    b"ironment[",
    b"ironment.containsKey(",
    b"ironmentvariable(",
];

const OWNERS_IN_SCRIPTS: [&[u8]; 3] = [b"process.", b"import.meta.", b"Bun."];
const OWNERS_IN_APPS: [&[u8]; 2] = [b"Platform.", b"processInfo."];
const BEFORE_A_NAME_IN_SCRIPTS: [&[u8]; 5] =
    [b"printenv ", b" -v ", b"ifdef ", b"ifndef ", b"defined "];
const SHORTEST: usize = 2;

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
    let mut starts = BEFORE_A_NAME
        .iter()
        .filter(|start| starts_with(after, start))
        .peekable();
    if starts.peek().is_some() {
        return starts.find_map(|start| {
            let inside = after.get(start.len()..)?;
            let is_bare = *start == b"{" || *start == b":" && b"${".contains(owner.last()?);
            quoted(inside).or_else(|| is_bare.then(|| name_at(inside)).flatten())
        });
    }
    let member = after.strip_prefix(b"?").unwrap_or(after);
    ends_with_one_of(owner, &OWNERS_IN_SCRIPTS)
        .then(|| name_at(member.strip_prefix(b".")?))
        .flatten()
}

fn ends_with_one_of(text: &[u8], ends: &[&[u8]]) -> bool {
    ends.iter().any(|end| text.ends_with(end))
}

fn goes_on(after: &[u8]) -> bool {
    after
        .first()
        .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
}

fn takes_all(before: &[u8], after: &[u8]) -> bool {
    let Some(owner) = before.strip_suffix(b"en") else {
        return false;
    };
    let line = || {
        let end = memchr::memchr(b'\n', after).unwrap_or(after.len());
        after.get(..end).unwrap_or_default()
    };
    if let Some(rest) = after.strip_prefix(b"ironment") {
        return !goes_on(rest) && ends_with_one_of(owner, &OWNERS_IN_APPS);
    }
    if let Some(rest) = after.strip_prefix(b"iron") {
        return !goes_on(rest);
    }
    !goes_on(after) && ends_with_one_of(owner, &OWNERS_IN_SCRIPTS)
        || owner.ends_with(b"$") && after.starts_with(b"/static/")
        || owner.trim_ascii_end().ends_with(b"{") && {
            let line = line().trim_ascii_end();
            let line = line.strip_suffix(b";").unwrap_or(line);
            [b"process\"", b"process'"]
                .iter()
                .any(|end| line.ends_with(*end))
        }
}

fn in_capitals(text: &[u8]) -> impl Iterator<Item = &str> {
    let is_in_a_name = |byte: &u8| byte.is_ascii_alphanumeric() || *byte == b'_';
    text.split(move |byte| !is_in_a_name(byte))
        .filter(|word| {
            word.len() >= SHORTEST
                && word.first().is_some_and(|first| !first.is_ascii_digit())
                && word.iter().any(u8::is_ascii_uppercase)
                && !word.iter().any(u8::is_ascii_lowercase)
        })
        .filter_map(|word| std::str::from_utf8(word).ok())
}

#[derive(Debug, PartialEq, Eq)]
enum Read<'a> {
    Named(&'a str),
    All,
}

fn reads(text: &[u8]) -> impl Iterator<Item = Read<'_>> {
    memchr::memchr2_iter(b'v', b'V', text).filter_map(|at| {
        let (before, after) = (text.get(..at)?, text.get(at + 1..)?);
        read_at(before, after)
            .map(Read::Named)
            .or_else(|| takes_all(before, after).then_some(Read::All))
    })
}

fn in_scripts(text: &[u8]) -> impl Iterator<Item = &str> {
    let with_a_sign = memchr::memchr_iter(b'$', text).filter_map(|at| {
        let after = text.get(at + 1..)?;
        let inside = after
            .strip_prefix(b"{")
            .map(|inside| inside.strip_prefix(b"#").unwrap_or(inside))
            .map(|inside| inside.strip_prefix(b"!").unwrap_or(inside));
        name_at(inside.or_else(|| after.strip_prefix(b"(")).unwrap_or(after))
    });
    let after_a_word = BEFORE_A_NAME_IN_SCRIPTS.iter().flat_map(|word| {
        memchr::memmem::find_iter(text, *word)
            .filter_map(|at| name_at(text.get(at + word.len()..)?.trim_ascii_start()))
    });
    with_a_sign.chain(after_a_word)
}

fn is_a_script(name: &str) -> bool {
    let last = name.rsplit('/').next().unwrap_or(name);
    let (stem, end) = last.rsplit_once('.').unwrap_or((last, ""));
    matches!(
        end,
        "sh" | "bash" | "zsh" | "ksh" | "fish" | "mk" | "just" | "yml" | "yaml" | "npmrc"
    ) || matches!(stem, "Makefile" | "makefile" | "GNUmakefile" | "justfile")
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

fn add_read(names: &mut Names, text: &[u8]) {
    let mut takes_all = false;
    let found = reads(text).filter_map(|read| match read {
        Read::Named(name) => Some(name),
        Read::All => {
            takes_all = true;
            None
        }
    });
    add(names, found);
    if takes_all {
        add(names, in_capitals(text));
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
        add_read(&mut named.variables, &text);
        if is_a_script(file) || text.starts_with(b"#!") {
            add(&mut named.variables, in_scripts(&text));
        }
        if file.rsplit('/').next() == Some("tox.ini") {
            add(&mut named.variables, in_capitals(&text));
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
    let path = dir.join(name);
    let text = path.is_file().then(|| std::fs::read(path).ok()).flatten();
    if let Some(text) = text.filter(|text| !is_binary(text)) {
        add(programs, programs::programs_in(name, &text).into_iter());
    }
}

fn programs_of(node: &Node, named: &[Arc<Named>]) -> Names {
    let run = node.spec.run.as_deref().unwrap_or_default();
    let words = run.split(|sign: char| !sign.is_alphanumeric() && !"_-+.".contains(sign));
    let mut programs: Names = words
        .filter(|word| called::may_be_a_program(word) && !BUILT_INTO_THE_SHELL.contains(word))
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
    let called = Called::find(node, &loaded.root);
    let mut programs = programs_of(node, &named);
    add(&mut programs, called.programs.iter().map(String::as_str));
    let mut tools = programs::tools(&loaded.around, programs.clone());
    if tools.contains_key("node") {
        add_scripts_of_packages(&mut programs, node, &loaded.root);
        tools = programs::tools(&loaded.around, programs);
    }
    let mut all = Vec::new();
    add_variables(&mut all, node, &named, tools.contains_key("java"));
    for tool in tools.values() {
        all.extend(&tool.seen);
    }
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
    called.add(&mut all, &node.dir);
    if let Some(home) = std::env::home_dir() {
        let chosen = CHOSEN_AT_HOME.iter().map(|name| home.join(name));
        for file in chosen.filter(|file| file.is_file()) {
            programs::add_file(&loaded.around, &mut all, &file);
        }
    }
    format!("{:032x}", XxHash3_128::oneshot(&all))
}

#[cfg(test)]
mod tests;

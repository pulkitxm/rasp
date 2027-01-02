use std::borrow::Cow;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{MAIN_SEPARATOR_STR, Path};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use twox_hash::XxHash3_128;

use super::Loaded;
use super::cache::{Cache, Content, Kept, Reads};
use super::called;
use super::chosen;
use super::config::Shell;
use super::graph::Node;
use super::programs::{self, Names};
use super::repository::{self, Asked};
use super::started::Started;
use super::variables::{self, Counts};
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
    variables::in_code(text, read_at).into_iter()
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
    const ENDS: [&str; 14] = [
        "sh", "bash", "mk", "just", "yml", "yaml", "zsh", "fish", "ksh", "dash", "template",
        "tmpl", "tpl", "envsubst",
    ];
    const NAMES: [&str; 5] = [
        "Makefile",
        "makefile",
        "GNUmakefile",
        "justfile",
        "Justfile",
    ];
    let last = name.rsplit('/').next().unwrap_or(name);
    let (stem, end) = last.rsplit_once('.').unwrap_or((last, ""));
    ENDS.contains(&end) || NAMES.contains(&stem) || last == ".justfile" || last == "package.json"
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
    asked: Asked,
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

impl Named {
    fn add(&mut self, file: &str, text: &[u8]) {
        if is_binary(text) {
            return;
        }
        add(&mut self.variables, in_code(text));
        if is_a_script(file) || text.starts_with(b"#!") {
            add(&mut self.variables, in_scripts(text));
            add(&mut self.variables, variables::in_scripts(text));
        }
        if variables::is_in_percent_signs(file) {
            add(&mut self.variables, variables::in_percent_signs(text));
        }
        if programs::may_start_programs(file) {
            let found = programs::programs_in(file, text);
            add(&mut self.programs, found.into_iter());
            self.asked.add(&repository::asked_in(file, text));
        }
        if file.rsplit('/').next() == Some("binding.gyp") {
            let needed = programs::to_build_an_addon();
            add(&mut self.programs, needed.into_iter());
        }
    }

    fn is_empty(&self) -> bool {
        self.variables.is_empty() && self.programs.is_empty() && self.asked.is_empty()
    }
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
        named.add(file, &text);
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
    counts_in_files: bool,
}

static SET: LazyLock<Vec<Variable>> = LazyLock::new(|| {
    let mut set: Vec<_> = std::env::vars_os()
        .filter_map(|(name, value)| Some((name.into_string().ok()?, value)))
        .filter(|(name, _)| variables::counts(name) != Counts::Never)
        .map(|(name, value)| Variable {
            is_read_by_tools: READ_BY_TOOLS.iter().any(|read| is_the_same(read, &name))
                || variables::is_read_by_tools(&name),
            counts_in_files: variables::counts(&name) == Counts::WhereItIsNamed,
            name,
            value,
        })
        .collect();
    set.sort_unstable_by(|left, right| left.name.cmp(&right.name));
    set
});

fn add_variables(all: &mut Vec<u8>, node: &Node, named: &[Arc<Named>], tools: &programs::Tools) {
    const CI: &str = "CI";
    let (has_java, has_node) = (tools.contains_key("java"), tools.contains_key("node"));
    let run = node.spec.run.as_deref().into_iter();
    let in_the_task: Vec<&str> = run
        .chain(node.spec.env.values().map(String::as_str))
        .flat_map(|text| {
            let text = text.as_bytes();
            let in_a_script = in_scripts(text).chain(variables::in_scripts(text));
            in_a_script.chain(in_code(text))
        })
        .collect();
    let starts: Names = named
        .iter()
        .flat_map(|named| &named.variables)
        .filter(|name| name.len() > 2 && name.ends_with('_'))
        .cloned()
        .collect();
    for variable in SET.iter() {
        let name = variable.name.as_str();
        if node.spec.env.contains_key(name) {
            continue;
        }
        let is_in_the_task = in_the_task.iter().any(|named| is_the_same(named, name));
        let is_in_a_file = variable.counts_in_files
            && named.iter().any(|named| {
                let variables = &named.variables;
                variables.contains(name)
                    || starts.iter().any(|start| name.starts_with(start.as_str()))
                    || cfg!(windows) && variables.iter().any(|named| is_the_same(named, name))
            });
        let is_read_by_a_tool = variable.is_read_by_tools && (has_java || name != JAVA_HOME)
            || has_node && is_the_same(name, CI);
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

const fn shell_of(node: &Node) -> &'static str {
    match node.spec.shell {
        None | Some(Shell::Sh) => "sh",
        Some(Shell::Bash) => "bash",
        Some(Shell::Pwsh) => "pwsh",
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

pub(super) fn fingerprint(
    cache: &Cache,
    loaded: &Loaded,
    node: &Node,
    read: &[(&Path, &Content)],
) -> String {
    let called = read
        .first()
        .map_or_default(|(_, content)| called::of(node, &loaded.root, content));
    let of_called = called.iter().map(|called| {
        let mut named = Named::default();
        named.add(&called.name, &called.text);
        Arc::new(named)
    });
    let named: Vec<Arc<Named>> = read
        .iter()
        .map(|(dir, content)| known_names(cache, dir, content))
        .chain(of_called)
        .filter(|named| !named.is_empty())
        .collect();
    let mut programs = programs_of(node, &named);
    _ = programs.insert(shell_of(node).to_owned());
    let mut tools = programs::tools(&loaded.around, programs.clone());
    if tools.contains_key("node") {
        add_scripts_of_packages(&mut programs, node, &loaded.root);
        tools = programs::tools(&loaded.around, programs.clone());
    }
    let mut all = Vec::new();
    for part in [std::env::consts::OS, std::env::consts::ARCH] {
        all.extend(part.as_bytes());
        all.push(0);
    }
    add_variables(&mut all, node, &named, &tools);
    for called in &called {
        called.add_to(&mut all);
    }
    let run = node.spec.run.as_deref().unwrap_or_default();
    let mut asked = repository::asked_in_the_command(run);
    for named in &named {
        asked.add(&named.asked);
    }
    all.extend(repository::state(&node.dir, &asked));
    chosen::add_settings(&loaded.around, node, &tools, &mut all);
    chosen::add_programs_of_the_task(&loaded.around, node, &programs, &mut all);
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

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use super::cache::Cache;
use super::graph::Node;
use super::step;

const PROGRAMS: [&str; 34] = [
    "bun", "bundle", "c++", "cargo", "cc", "clang", "clang++", "cmake", "composer", "dart", "deno",
    "dotnet", "elixir", "flutter", "g++", "gcc", "go", "gradle", "java", "javac", "make", "mvn",
    "node", "npm", "php", "pnpm", "python", "python3", "ruby", "rustc", "swift", "uv", "yarn",
    "zig",
];

const CHOSEN_AT_HOME: [&str; 6] = [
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
    "JAVA_HOME",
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

fn names_in(dir: &Path, files: &[String]) -> BTreeSet<String> {
    const LOOK: usize = 8192;
    let mut names = BTreeSet::new();
    let mut add = |name: &str| {
        if !names.contains(name) {
            _ = names.insert(name.to_owned());
        }
    };
    for file in files {
        let Ok(text) = rasp_write::read(&dir.join(file)) else {
            continue;
        };
        let start = text.get(..LOOK).unwrap_or(&text);
        if memchr::memchr(0, start).is_some() {
            continue;
        }
        in_code(&text).for_each(&mut add);
        if is_a_script(file) || text.starts_with(b"#!") {
            in_scripts(&text).for_each(&mut add);
        }
    }
    names
}

type Names = Arc<BTreeSet<String>>;

fn known_names(cache: &Cache, dir: &Path, hash: &str, files: &[String]) -> Names {
    static KNOWN: Mutex<BTreeMap<String, Names>> = Mutex::new(BTreeMap::new());
    if files.is_empty() {
        return Names::default();
    }
    let known = || KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(names) = known().get(hash) {
        return Arc::clone(names);
    }
    let names = Arc::new(cache.names(hash).unwrap_or_else(|| {
        let names = names_in(dir, files);
        cache.keep_names(hash, &names);
        names
    }));
    drop(known().insert(hash.to_owned(), Arc::clone(&names)));
    names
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
    value: String,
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
            value: crate::output::hex(value.as_encoded_bytes()),
            is_read_by_tools: READ_BY_TOOLS.iter().any(|read| is_the_same(read, &name)),
            name,
        })
        .collect();
    set.sort_unstable_by(|left, right| left.name.cmp(&right.name));
    set
});

pub(super) fn variables(cache: &Cache, node: &Node, hash: &str, files: &[String]) -> Vec<String> {
    let names = known_names(cache, &node.dir, hash, files);
    let run = node.spec.run.as_deref().unwrap_or_default();
    let in_run: Vec<&str> = in_scripts(run.as_bytes()).collect();
    SET.iter()
        .filter(|variable| {
            let name = variable.name.as_str();
            let is_named = in_run.iter().any(|named| is_the_same(named, name))
                || names.contains(name)
                || cfg!(windows) && names.iter().any(|named| is_the_same(named, name));
            (variable.is_read_by_tools || is_named) && !node.spec.env.contains_key(name)
        })
        .map(|Variable { name, value, .. }| format!("{name}={value}"))
        .collect()
}

static FOLDERS: LazyLock<Vec<PathBuf>> = LazyLock::new(|| {
    let mut folders = Vec::new();
    let path = std::env::var_os("PATH").unwrap_or_default();
    for folder in std::env::split_paths(&path) {
        if !folders.contains(&folder) && folder.is_dir() {
            folders.push(folder);
        }
    }
    folders
});

fn find(name: &str) -> Option<PathBuf> {
    let mut path = OsString::new();
    FOLDERS.iter().find_map(|folder| {
        path.clear();
        path.push(folder);
        path.push(std::path::MAIN_SEPARATOR_STR);
        path.push(name);
        path.push(std::env::consts::EXE_SUFFIX);
        Path::new(&path).is_file().then(|| PathBuf::from(&path))
    })
}

fn on_path(name: &str) -> Option<String> {
    static KNOWN: Mutex<BTreeMap<String, Option<String>>> = Mutex::new(BTreeMap::new());
    let known = || KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(found) = known().get(name) {
        return found.clone();
    }
    let found =
        find(name).and_then(|path| Some(format!("{} {}", path.display(), step::stamp(&path)?)));
    drop(known().insert(name.to_owned(), found.clone()));
    found
}

fn packages_of_python() -> Option<Vec<String>> {
    let home = std::env::var_os("VIRTUAL_ENV")
        .map(PathBuf::from)
        .or_else(|| {
            let bin = find("python")?;
            let home = bin.parent()?.parent()?.to_path_buf();
            home.join("pyvenv.cfg").is_file().then_some(home)
        })?;
    let mut places = vec![home.join("Lib/site-packages")];
    let versions = rasp_write::list(&home.join("lib")).unwrap_or_default();
    let versions = versions.into_iter().map(|version| version.path());
    places.extend(versions.map(|version| version.join("site-packages")));
    let mut found: Vec<String> = places
        .iter()
        .flat_map(|place| rasp_write::list(place).unwrap_or_default())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".dist-info") || name.ends_with(".egg-link"))
        .collect();
    found.sort_unstable();
    Some(found)
}

static INSTALLED: Mutex<Option<String>> = Mutex::new(None);

pub(super) fn forget() {
    *INSTALLED.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

fn installed() -> String {
    let mut known = INSTALLED.lock().unwrap_or_else(PoisonError::into_inner);
    known
        .get_or_insert_with(|| {
            let home = std::env::home_dir();
            let chosen = home
                .iter()
                .flat_map(|home| CHOSEN_AT_HOME.map(|name| home.join(name)))
                .filter_map(|path| step::stamp(&path));
            let found = PROGRAMS.into_iter().filter_map(on_path);
            let packages = packages_of_python().into_iter().flatten();
            let all = found.chain(chosen).chain(step::of_rustup()).chain(packages);
            all.collect::<Vec<_>>().join("\n")
        })
        .clone()
}

pub(super) fn programs(node: &Node) -> Vec<String> {
    let run = node.spec.run.as_deref().unwrap_or_default();
    let words = run.split(|sign: char| !sign.is_alphanumeric() && !"_-+.".contains(sign));
    let named: BTreeSet<&str> = words
        .filter(|word| word.starts_with(char::is_alphabetic) && !PROGRAMS.contains(word))
        .collect();
    let named = named.into_iter().filter_map(on_path);
    std::iter::once(installed()).chain(named).collect()
}

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{MAIN_SEPARATOR_STR, Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::UNIX_EPOCH;

use twox_hash::XxHash3_128;

use super::cache::{Cache, Content};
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

fn names_in(dir: &Path, files: &[String]) -> BTreeSet<String> {
    const LOOK: usize = 8192;
    let mut names = BTreeSet::new();
    let mut add = |name: &str| {
        if !names.contains(name) {
            _ = names.insert(name.to_owned());
        }
    };
    let mut path = OsString::new();
    for file in files {
        set(&mut path, dir, file);
        let Ok(text) = rasp_write::read(Path::new(&path)) else {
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

fn is_seen(path: &Path, seen: &mut Vec<u8>) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    let changed = meta.modified().ok();
    let changed = changed.and_then(|at| at.duration_since(UNIX_EPOCH).ok());
    seen.extend(path.as_os_str().as_encoded_bytes());
    seen.push(0);
    seen.extend(meta.len().to_le_bytes());
    seen.extend(changed.unwrap_or_default().as_nanos().to_le_bytes());
    #[cfg(unix)]
    seen.extend(std::os::unix::fs::MetadataExt::ino(&meta).to_le_bytes());
    true
}

struct Machine {
    folders: Vec<PathBuf>,
    installed: Vec<u8>,
    named: BTreeMap<String, Vec<u8>>,
}

static MACHINE: Mutex<Option<Machine>> = Mutex::new(None);

pub(super) fn forget() {
    *MACHINE.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

fn find(folders: &[PathBuf], name: &str, seen: &mut Vec<u8>) -> Option<PathBuf> {
    let name = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let mut path = OsString::new();
    folders.iter().find_map(|folder| {
        set(&mut path, folder, &name);
        is_seen(Path::new(&path), seen).then(|| PathBuf::from(&path))
    })
}

fn packages_of_python(python: Option<&Path>) -> Option<Vec<String>> {
    let home = std::env::var_os("VIRTUAL_ENV")
        .map(PathBuf::from)
        .or_else(|| {
            let home = python?.parent()?.parent()?;
            home.join("pyvenv.cfg")
                .is_file()
                .then(|| home.to_path_buf())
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

impl Machine {
    fn look() -> Self {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let mut known = BTreeSet::new();
        let folders: Vec<PathBuf> = std::env::split_paths(&path)
            .filter(|folder| known.insert(folder.clone().into_os_string()) && folder.is_dir())
            .collect();
        let mut seen = Vec::new();
        let mut python = None;
        for name in PROGRAMS {
            let found = find(&folders, name, &mut seen);
            if name == "python" {
                python = found;
            }
        }
        if let Some(home) = std::env::home_dir() {
            for name in CHOSEN_AT_HOME {
                _ = is_seen(&home.join(name), &mut seen);
            }
        }
        for path in step::of_rustup() {
            _ = is_seen(&path, &mut seen);
        }
        for name in packages_of_python(python.as_deref()).unwrap_or_default() {
            seen.extend(name.as_bytes());
            seen.push(0);
        }
        Self {
            folders,
            installed: digest(&seen),
            named: BTreeMap::new(),
        }
    }

    fn named(&mut self, name: &str) -> &[u8] {
        if !self.named.contains_key(name) {
            let mut seen = Vec::new();
            drop(find(&self.folders, name, &mut seen));
            drop(self.named.insert(name.to_owned(), seen));
        }
        self.named.get(name).map_or(&[], Vec::as_slice)
    }
}

fn digest(bytes: &[u8]) -> Vec<u8> {
    XxHash3_128::oneshot(bytes).to_le_bytes().to_vec()
}

fn add_variables(all: &mut Vec<u8>, node: &Node, names: &[Names]) {
    let run = node.spec.run.as_deref().unwrap_or_default();
    let in_run: Vec<&str> = in_scripts(run.as_bytes()).collect();
    for variable in SET.iter() {
        let name = variable.name.as_str();
        let is_named = in_run.iter().any(|named| is_the_same(named, name))
            || names.iter().any(|names| {
                names.contains(name)
                    || cfg!(windows) && names.iter().any(|named| is_the_same(named, name))
            });
        if (variable.is_read_by_tools || is_named) && !node.spec.env.contains_key(name) {
            all.extend(name.as_bytes());
            all.push(b'=');
            all.extend(variable.value.as_encoded_bytes());
            all.push(0);
        }
    }
}

fn add_programs(all: &mut Vec<u8>, node: &Node) {
    let run = node.spec.run.as_deref().unwrap_or_default();
    let words = run.split(|sign: char| !sign.is_alphanumeric() && !"_-+.".contains(sign));
    let named: BTreeSet<&str> = words
        .filter(|word| word.starts_with(char::is_alphabetic) && !PROGRAMS.contains(word))
        .collect();
    let mut known = MACHINE.lock().unwrap_or_else(PoisonError::into_inner);
    let machine = known.get_or_insert_with(Machine::look);
    all.extend(&machine.installed);
    for name in named {
        all.extend(machine.named(name));
    }
    drop(known);
}

pub(super) fn fingerprint(cache: &Cache, node: &Node, read: &[(&Path, &Content)]) -> String {
    let names: Vec<Names> = read
        .iter()
        .map(|(dir, content)| known_names(cache, dir, &content.hash, &content.files))
        .filter(|names| !names.is_empty())
        .collect();
    let mut all = Vec::new();
    add_variables(&mut all, node, &names);
    add_programs(&mut all, node);
    format!("{:032x}", XxHash3_128::oneshot(&all))
}

#[cfg(test)]
mod tests;

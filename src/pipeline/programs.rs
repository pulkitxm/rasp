use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use rayon::prelude::*;

use super::around::Around;
use super::machine::{JAVA_HOME, set};

pub(super) type Names = BTreeSet<String>;
type Tools = BTreeMap<String, Arc<Tool>>;

const PROGRAMS: [&str; 49] = [
    "bun",
    "bundle",
    "bunx",
    "c++",
    "cargo",
    "cc",
    "clang",
    "clang++",
    "cmake",
    "composer",
    "corepack",
    "dart",
    "deno",
    "dotnet",
    "elixir",
    "flutter",
    "g++",
    "gcc",
    "gem",
    "go",
    "gradle",
    "java",
    "javac",
    "make",
    "mix",
    "mvn",
    "node",
    "npm",
    "npx",
    "php",
    "phpunit",
    "pip",
    "pip3",
    "pnpm",
    "pnpx",
    "poetry",
    "pytest",
    "python",
    "python3",
    "rake",
    "ruby",
    "rustc",
    "swift",
    "swiftc",
    "uv",
    "uvx",
    "xcodebuild",
    "yarn",
    "zig",
];

const STARTS: [(&str, &[&str]); 33] = [
    ("bun", &["node"]),
    ("bundle", &["ruby"]),
    ("bunx", &["bun"]),
    ("cargo", &["cc", "rustc"]),
    ("cmake", &["c++", "cc", "make"]),
    ("composer", &["php"]),
    ("corepack", &["node"]),
    ("elixir", &["erl"]),
    ("flutter", &["dart"]),
    ("gem", &["ruby"]),
    ("go", &["cc"]),
    ("gradle", &["java", "javac"]),
    ("javac", &["java"]),
    ("make", &["c++", "cc"]),
    ("mix", &["elixir"]),
    ("mvn", &["java", "javac"]),
    ("npm", &["node"]),
    ("npx", &["npm"]),
    ("phpunit", &["php"]),
    ("pip", &["python"]),
    ("pip3", &["python3"]),
    ("pnpm", &["node"]),
    ("pnpx", &["pnpm"]),
    ("poetry", &["python", "python3"]),
    ("pytest", &["python", "python3"]),
    ("python3", &["python"]),
    ("rake", &["ruby"]),
    ("rubocop", &["ruby"]),
    ("rustc", &["cc"]),
    ("swiftc", &["swift"]),
    ("uv", &["python", "python3"]),
    ("uvx", &["uv"]),
    ("yarn", &["node"]),
];

const LIBRARIES: [(&str, &[&str]); 5] = [
    ("clang", &["libLLVM", "libclang-cpp"]),
    ("node", &["libnode"]),
    ("python", &["libpython", "python3"]),
    (
        "ruby",
        &["libruby", "msvcrt-ruby", "ucrt-ruby", "x64-ucrt-ruby"],
    ),
    ("rustc", &["librustc_driver", "rustc_driver"]),
];

const AT_THE_TOP: [&str; 6] = [
    "Python",
    "VERSION",
    "lib/elixir/ebin/elixir.app",
    "package.json",
    "release",
    "version",
];

const NO_SCRIPTS: [&str; 20] = [
    "adoc",
    "css",
    "csv",
    "editorconfig",
    "gitattributes",
    "gitignore",
    "json",
    "less",
    "lock",
    "markdown",
    "md",
    "mdx",
    "raspignore",
    "rst",
    "scss",
    "snap",
    "sum",
    "svg",
    "tsv",
    "txt",
];
const WITH_SCRIPTS: [&str; 3] = ["composer.json", "deno.json", "package.json"];
const TEXTS: [&str; 16] = [
    ".env",
    ".rasp.toml",
    "AUTHORS",
    "CHANGELOG",
    "CODEOWNERS",
    "CONTRIBUTORS",
    "COPYING",
    "LICENCE",
    "LICENSE",
    "NOTICE",
    "README",
    "UNLICENSE",
    "bun.lockb",
    "pnpm-lock.yaml",
    "pnpm-workspace.yaml",
    "rasp.toml",
];
const SCRIPTS: [&str; 15] = [
    "bash",
    "bat",
    "cmd",
    "dockerfile",
    "fish",
    "just",
    "ksh",
    "mk",
    "nu",
    "package.json",
    "ps1",
    "sh",
    "yaml",
    "yml",
    "zsh",
];

pub(super) fn may_start_programs(name: &str) -> bool {
    let last = name.rsplit('/').next().unwrap_or(name);
    let end = last.rsplit_once('.').map_or("", |(_, end)| end);
    let is_a_text = TEXTS.contains(&last) || TEXTS.iter().any(|text| last.starts_with(text));
    WITH_SCRIPTS.contains(&last) || !(is_a_text || NO_SCRIPTS.contains(&end))
}

fn is_a_script(name: &str) -> bool {
    let last = name.rsplit('/').next().unwrap_or(name);
    let end = last.rsplit_once('.').map_or("", |(_, end)| end);
    end.is_empty() || SCRIPTS.contains(&end) || WITH_SCRIPTS.contains(&last)
}

const fn is_in_a_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'+')
}

fn is_a_comment(line: &[u8], is_script: bool) -> bool {
    line.starts_with(b"// ") || line.starts_with(b"* ") || is_script && line.starts_with(b"# ")
}

fn starts_a_string(before: &[u8]) -> bool {
    let is_quote = |byte: &u8| matches!(byte, b'"' | b'\'' | b'`');
    let is_in_a_path = |byte: u8| byte.is_ascii_alphanumeric() || b"/._-".contains(&byte);
    let Some(at) = before.iter().rposition(is_quote) else {
        return false;
    };
    let path = before.get(at + 1..).unwrap_or_default();
    path.is_empty()
        || path.starts_with(b"/")
            && path.ends_with(b"/")
            && path.iter().all(|byte| is_in_a_path(*byte))
}

fn starts_a_command(before: &[u8], after: &[u8]) -> bool {
    let has_an_argument = matches!(
        after,
        [b' ', next, ..] if next.is_ascii_alphanumeric() || b"./-$\"'".contains(next)
    );
    let before = before.trim_ascii();
    has_an_argument
        && (before.is_empty()
            || ["&&", "||", "|", ";", "$(", "sudo"]
                .iter()
                .any(|sign| before.ends_with(sign.as_bytes())))
}

fn named_in(line: &[u8], is_script: bool) -> impl Iterator<Item = &'static str> {
    let mut end = 0;
    std::iter::from_fn(move || {
        loop {
            let left = line.get(end..)?;
            let start = end + left.iter().position(|byte| is_in_a_word(*byte))?;
            let word = line.get(start..)?;
            let length = word.iter().position(|byte| !is_in_a_word(*byte));
            let (word, after) = word.split_at_checked(length.unwrap_or(word.len()))?;
            end = start + word.len();
            let at = PROGRAMS.binary_search_by(|program| program.as_bytes().cmp(word));
            let Some(program) = at.ok().and_then(|at| PROGRAMS.get(at)) else {
                continue;
            };
            let before = line.get(..start)?;
            if is_script || starts_a_string(before) || starts_a_command(before, after) {
                return Some(*program);
            }
        }
    })
}

pub(super) fn programs_in<'a>(
    name: &str,
    text: &'a [u8],
) -> impl Iterator<Item = &'static str> + use<'a> {
    let is_script = is_a_script(name);
    text.split(|byte| *byte == b'\n')
        .map(<[u8]>::trim_ascii)
        .filter(move |line| !is_a_comment(line, is_script))
        .flat_map(move |line| {
            let starts_programs = line.starts_with(b"#!") || line.starts_with(b"//go:generate ");
            named_in(line, is_script || starts_programs)
        })
}

pub(super) const fn to_build_an_addon() -> [&'static str; 6] {
    ["c++", "cc", "g++", "make", "python", "python3"]
}

#[derive(Debug, Default)]
pub(super) struct Tool {
    pub(super) seen: Vec<u8>,
    starts: Names,
}

#[derive(Debug)]
struct Known {
    folders: Arc<[PathBuf]>,
    tools: Tools,
}

static KNOWN: Mutex<Option<Known>> = Mutex::new(None);

pub(super) fn forget() {
    *KNOWN.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

fn with_known<T>(look: impl FnOnce(&mut Known) -> T) -> T {
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    look(known.get_or_insert_with(|| {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let mut seen = BTreeSet::new();
        let folders = std::env::split_paths(&path)
            .filter(|folder| seen.insert(folder.clone().into_os_string()) && folder.is_dir())
            .collect();
        Known {
            folders,
            tools: Tools::new(),
        }
    }))
}

pub(super) fn tools(around: &Around, mut next: Names) -> Tools {
    let mut all = Tools::new();
    while !next.is_empty() {
        let found = look_up(around, &next);
        next = found
            .values()
            .flat_map(|tool| &tool.starts)
            .filter(|name| !found.contains_key(*name) && !all.contains_key(*name))
            .cloned()
            .collect();
        all.extend(found);
    }
    around.keep_tools();
    all
}

fn look_up(around: &Around, names: &Names) -> Tools {
    let (folders, mut found) = with_known(|known| {
        let tools = names
            .iter()
            .filter_map(|name| Some((name.clone(), Arc::clone(known.tools.get(name)?))));
        (Arc::clone(&known.folders), tools.collect::<Tools>())
    });
    let unknown: Vec<&String> = names
        .iter()
        .filter(|name| !found.contains_key(*name))
        .collect();
    if unknown.is_empty() {
        return found;
    }
    let look = |name: &&String| {
        let tool = Tool::find(around, &folders, name);
        ((*name).clone(), Arc::new(tool))
    };
    let new: Tools = if rasp_write::has_workers() {
        unknown.par_iter().map(look).collect()
    } else {
        unknown.iter().map(look).collect()
    };
    with_known(|known| known.tools.extend(new.clone()));
    found.extend(new);
    found
}

fn on_path(folders: &[PathBuf], name: &str) -> Option<PathBuf> {
    let endings: &[&str] = if cfg!(windows) {
        &[".exe", "", ".cmd", ".bat"]
    } else {
        &[""]
    };
    let mut path = OsString::new();
    folders.iter().find_map(|folder| {
        endings.iter().find_map(|end| {
            set(&mut path, folder, &format!("{name}{end}"));
            let path = Path::new(&path);
            path.is_file().then(|| path.to_path_buf())
        })
    })
}

fn listed(folder: &Path) -> Vec<PathBuf> {
    let entries = rasp_write::list(folder).unwrap_or_default();
    let mut paths: Vec<PathBuf> = entries.into_iter().map(|entry| entry.path()).collect();
    paths.sort_unstable();
    paths
}

fn name_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

pub(super) fn add_file(around: &Around, seen: &mut Vec<u8>, path: &Path) {
    seen.extend(name_of(path).as_bytes());
    seen.push(0);
    match around.digest_of_a_tool(path) {
        Ok(digest) => seen.extend(digest.as_bytes()),
        Err(_) => add_length(seen, path),
    }
    seen.push(0);
}

fn add_length(seen: &mut Vec<u8>, path: &Path) {
    seen.push(b'?');
    seen.extend(
        std::fs::metadata(path)
            .map_or(0, |meta| meta.len())
            .to_le_bytes(),
    );
}

fn starts_of_a_script(path: &Path) -> std::io::Result<Names> {
    const LOOK: u64 = 8192;
    const MOST: u64 = 1 << 20;
    let mut file = std::fs::File::open(path)?;
    let mut text = Vec::new();
    _ = file.by_ref().take(LOOK).read_to_end(&mut text)?;
    if memchr::memchr(0, &text).is_some() {
        return Ok(Names::new());
    }
    _ = file.take(MOST).read_to_end(&mut text)?;
    let found = programs_in("", &text);
    Ok(found.map(ToOwned::to_owned).collect())
}

impl Tool {
    fn find(around: &Around, folders: &[PathBuf], name: &str) -> Self {
        let path = on_path(folders, name);
        let mut tool = Self::default();
        if name == "python" {
            for package in packages_of_python(path.as_deref()).unwrap_or_default() {
                tool.seen.extend(package.as_bytes());
                tool.seen.push(0);
            }
        }
        let Some(path) = path else {
            return tool;
        };
        let real = dunce::canonicalize(&path).unwrap_or_else(|_| path.clone());
        tool.seen.extend(name.as_bytes());
        tool.seen.push(0);
        let starts = STARTS.iter().filter(|(starter, _)| *starter == name);
        let started = starts.flat_map(|(_, started)| started.iter());
        tool.starts.extend(started.map(|name| (*name).to_owned()));
        if path.parent().is_some_and(|dir| dir.ends_with("Scripts")) {
            _ = tool.starts.insert("python".to_owned());
        }
        if let Ok(starts) = starts_of_a_script(&real) {
            tool.starts.extend(starts);
            add_file(around, &mut tool.seen, &real);
        } else {
            add_length(&mut tool.seen, &real);
        }
        for file in files_of_the_version(name, &path, &real) {
            add_file(around, &mut tool.seen, &file);
        }
        for version in installed_versions(name, &path, &real) {
            tool.seen.extend(version.as_bytes());
            tool.seen.push(0);
        }
        tool
    }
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
    let versions = listed(&home.join("lib"));
    places.extend(versions.iter().map(|version| version.join("site-packages")));
    let mut found: Vec<String> = places
        .iter()
        .flat_map(|place| listed(place))
        .map(|entry| name_of(&entry))
        .filter(|name| name.ends_with(".dist-info") || name.ends_with(".egg-link"))
        .collect();
    found.sort_unstable();
    Some(found)
}

fn root_of_shims(path: &Path) -> Option<&Path> {
    let folder = path.parent().filter(|folder| folder.ends_with("shims"))?;
    folder.parent()
}

fn installed_versions(name: &str, path: &Path, real: &Path) -> Names {
    let folder = real.parent().unwrap_or(real);
    let top = folder.parent().unwrap_or(folder);
    let mut folders = Vec::new();
    match name {
        "dotnet" => {
            folders.push(folder.join("sdk"));
            folders.extend(listed(&folder.join("shared")));
        }
        "gradle" | "mvn" => folders.push(top.join("lib")),
        "uv" => folders
            .extend(std::env::home_dir().map(|home| home.join(".local/share/uv").join("python"))),
        _ => {}
    }
    if let Some(root) = root_of_shims(path) {
        folders.push(root.join("versions"));
        folders.extend(listed(&root.join("installs")));
    }
    let listed = folders.iter().flat_map(|folder| listed(folder));
    let mut names: Names = listed.map(|version| name_of(&version)).collect();
    if name_of(real) == "snap" {
        let chosen = Path::new("/snap").join(name).join("current");
        names.extend(chosen.canonicalize().ok().map(|chosen| name_of(&chosen)));
    }
    names
}

fn of_rustup() -> Vec<PathBuf> {
    let home = std::env::var_os("RUSTUP_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(std::env::home_dir()?.join(".rustup")));
    home.map_or_default(|home| {
        let mut files = vec![home.join("settings.toml")];
        files.extend(listed(&home.join("update-hashes")));
        files
    })
}

fn of_java(path: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    if let Some(home) = std::env::var_os(JAVA_HOME).map(PathBuf::from) {
        let java = format!("java{}", std::env::consts::EXE_SUFFIX);
        files.extend([home.join("release"), home.join("bin").join(java)]);
    }
    if cfg!(target_os = "macos") && path.starts_with("/usr/bin") {
        let machines = listed(Path::new("/Library/Java/JavaVirtualMachines"));
        files.extend(
            machines
                .iter()
                .map(|machine| machine.join("Contents/Home/release")),
        );
    }
    files
}

fn of_xcode(name: &str, path: &Path) -> Vec<PathBuf> {
    let is_chosen_by_xcode = cfg!(target_os = "macos")
        && path.parent() == Some(Path::new("/usr/bin"))
        && (PROGRAMS.contains(&name) || matches!(name, "git" | "xcrun"));
    if !is_chosen_by_xcode {
        return Vec::new();
    }
    let chosen = std::env::var_os("DEVELOPER_DIR")
        .map(PathBuf::from)
        .or_else(|| Path::new("/var/db/xcode_select_link").canonicalize().ok())
        .unwrap_or_else(|| PathBuf::from("/Library/Developer/CommandLineTools"));
    let version = chosen.with_file_name("version.plist");
    if version.is_file() {
        return vec![version];
    }
    vec![chosen.join("usr/bin").join(name)]
}

fn libraries(name: &str, folder: &Path, top: &Path) -> Vec<PathBuf> {
    let Some((_, starts)) = LIBRARIES.iter().find(|(tool, _)| name.starts_with(tool)) else {
        return Vec::new();
    };
    let lib = top.join("lib");
    let of_the_system = lib.join(format!("{}-linux-gnu", std::env::consts::ARCH));
    let places = [folder.to_path_buf(), lib, of_the_system, top.join("lib64")];
    let is_wanted = |path: &PathBuf| {
        let name = name_of(path);
        starts.iter().any(|start| name.starts_with(start))
            && [".so", ".dylib", ".dll"]
                .iter()
                .any(|kind| name.contains(kind))
    };
    places
        .iter()
        .flat_map(|place| listed(place))
        .filter(is_wanted)
        .collect()
}

fn files_of_the_version(name: &str, path: &Path, real: &Path) -> Vec<PathBuf> {
    let folder = real.parent().unwrap_or(real);
    let top = folder.parent().unwrap_or(folder);
    let mut files: Vec<PathBuf> = AT_THE_TOP.iter().map(|name| top.join(name)).collect();
    files.push(folder.join("node_modules").join(name).join("package.json"));
    files.push(top.join("lib").join(name).join(format!("{name}.nuspec")));
    if let Some(root) = root_of_shims(path) {
        let app = root.join("apps").join(name);
        files.push(app.join("current").join("manifest.json"));
    }
    match name {
        "cargo" | "rustc" => files.extend(of_rustup()),
        "dart" | "flutter" => files.extend(
            ["flutter.version.json", "dart-sdk/version"]
                .map(|name| folder.join("cache").join(name)),
        ),
        "erl" => files.extend(
            listed(&top.join("releases"))
                .iter()
                .map(|release| release.join("OTP_VERSION")),
        ),
        "java" | "javac" => files.extend(of_java(path)),
        _ => {}
    }
    files.extend(of_xcode(name, path));
    files.extend(libraries(name, folder, top));
    files.retain(|file| file.is_file());
    files
}

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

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

const WORD: u8 = 1;
const FIRST: u8 = 2;
const CLASSES: [u8; 256] = classes();

const fn starts_a_program(byte: u8) -> bool {
    let mut programs: &[&str] = &PROGRAMS;
    while let [program, others @ ..] = programs {
        if let [first, ..] = program.as_bytes()
            && *first == byte
        {
            return true;
        }
        programs = others;
    }
    false
}

const fn classes() -> [u8; 256] {
    let mut classes = [0; 256];
    let mut rest: &mut [u8] = &mut classes;
    let mut byte = 0_u8;
    while let Some((class, others)) = rest.split_first_mut() {
        if is_in_a_word(byte) {
            *class |= WORD;
        }
        if starts_a_program(byte) {
            *class |= FIRST;
        }
        rest = others;
        byte = byte.wrapping_add(1);
    }
    classes
}

fn is_a_comment(line: &[u8], is_script: bool) -> bool {
    line.starts_with(b"// ") || line.starts_with(b"* ") || is_script && line.starts_with(b"# ")
}

fn starts_a_string(before: &[u8]) -> bool {
    const LONGEST_PATH: usize = 256;
    let is_in_a_path = |byte: &u8| byte.is_ascii_alphanumeric() || b"/._-".contains(byte);
    let hidden = before.len().saturating_sub(LONGEST_PATH);
    let before = before.get(hidden..).unwrap_or_default();
    let quote = before.iter().rposition(|byte| !is_in_a_path(byte));
    let Some((quote, path)) = quote.and_then(|at| before.get(at..)?.split_first()) else {
        return hidden > 0;
    };
    matches!(quote, b'"' | b'\'' | b'`')
        && (path.is_empty() || path.starts_with(b"/") && path.ends_with(b"/"))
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

struct Line<'a> {
    text: &'a [u8],
    end: usize,
    is_a_comment: bool,
    counts_whole: bool,
}

impl<'a> Line<'a> {
    fn around(text: &'a [u8], at: usize, is_script: bool) -> Self {
        let (before, after) = text.split_at_checked(at).unwrap_or((text, &[]));
        let start = memchr::memrchr(b'\n', before).map_or(0, |end| end + 1);
        let end = memchr::memchr(b'\n', after).map_or(text.len(), |length| at + length);
        let line = text.get(start..end).unwrap_or_default().trim_ascii_start();
        Self {
            text: line,
            end,
            is_a_comment: is_a_comment(line, is_script),
            counts_whole: is_script
                || line.starts_with(b"#!")
                || line.starts_with(b"//go:generate "),
        }
    }

    fn starts(&self, program: &str, at: usize) -> bool {
        let split = || {
            let at = self.text.len().checked_sub(self.end.checked_sub(at)?)?;
            let (before, rest) = self.text.split_at_checked(at)?;
            Some((before, rest.get(program.len()..)?))
        };
        split().is_some_and(|(before, after)| {
            !self.is_a_comment
                && (self.counts_whole || starts_a_string(before) || starts_a_command(before, after))
        })
    }
}

const SECONDS: [u32; 256] = seconds();

const fn seconds_after(byte: u8) -> u32 {
    let mut seconds = 0;
    let mut programs: &[&str] = &PROGRAMS;
    while let [program, others @ ..] = programs {
        if let [first, second, ..] = program.as_bytes()
            && *first == byte
        {
            seconds |= 1 << (*second & 31);
        }
        programs = others;
    }
    seconds
}

const fn seconds() -> [u32; 256] {
    let mut all = [0; 256];
    let mut rest: &mut [u32] = &mut all;
    let mut byte = 0_u8;
    while let Some((seconds, others)) = rest.split_first_mut() {
        *seconds = seconds_after(byte);
        rest = others;
        byte = byte.wrapping_add(1);
    }
    all
}

fn may_be_a_program(word: &[u8]) -> bool {
    let [first, second, ..] = word else {
        return false;
    };
    let seconds = SECONDS.get(usize::from(*first)).copied();
    seconds.unwrap_or_default() >> (*second & 31) & 1 == 1
}

fn program_at(text: &[u8], at: usize) -> Option<&'static str> {
    const LONGEST: usize = 10;
    let rest = text.get(at..).filter(|rest| may_be_a_program(rest))?;
    let word = rest.iter().take(LONGEST + 1);
    let length = word.take_while(|byte| is_in_a_word(**byte)).count();
    let word = rest.get(..length)?;
    let program = PROGRAMS.binary_search_by(|program| program.as_bytes().cmp(word));
    PROGRAMS.get(program.ok()?).copied()
}

struct Search<'a> {
    text: &'a [u8],
    is_script: bool,
    line: Option<Line<'a>>,
    found: BTreeSet<&'static str>,
}

impl Search<'_> {
    #[inline(never)]
    fn look(&mut self, at: usize) {
        let program = program_at(self.text, at);
        let Some(program) = program.filter(|program| !self.found.contains(program)) else {
            return;
        };
        let line = self.line.take().filter(|line| at < line.end);
        let line = line.unwrap_or_else(|| Line::around(self.text, at, self.is_script));
        if self.line.insert(line).starts(program, at) {
            _ = self.found.insert(program);
        }
    }
}

pub(super) fn programs_in(name: &str, text: &[u8]) -> BTreeSet<&'static str> {
    let mut search = Search {
        text,
        is_script: is_a_script(name),
        line: None,
        found: BTreeSet::new(),
    };
    let mut before = 0;
    for (at, byte) in text.iter().enumerate() {
        let class = CLASSES.get(usize::from(*byte)).copied().unwrap_or_default();
        if class & FIRST != 0 && before & WORD == 0 {
            search.look(at);
        }
        before = class;
    }
    search.found
}

pub(super) const fn to_build_an_addon() -> [&'static str; 6] {
    ["c++", "cc", "g++", "make", "python", "python3"]
}

#[derive(Debug, Default)]
pub(super) struct Tool {
    pub(super) seen: Vec<u8>,
    starts: Names,
}

type Found = Arc<OnceLock<Arc<Tool>>>;

#[derive(Debug)]
struct Known {
    folders: Arc<[PathBuf]>,
    tools: BTreeMap<String, Found>,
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
            tools: BTreeMap::new(),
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
    let (folders, places) = with_known(|known| {
        let places = names.iter().map(|name| {
            let place = known.tools.entry(name.clone()).or_default();
            (name.clone(), Arc::clone(place))
        });
        let places: Vec<(String, Found)> = places.collect();
        (Arc::clone(&known.folders), places)
    });
    let look = |(name, place): (String, Found)| {
        let tool = place.get_or_init(|| Arc::new(Tool::find(around, &folders, &name)));
        (name, Arc::clone(tool))
    };
    let is_known = places.iter().all(|(_, place)| place.get().is_some());
    if !is_known && rasp_write::has_workers() {
        places.into_par_iter().map(look).collect()
    } else {
        places.into_iter().map(look).collect()
    }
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
    Ok(found.into_iter().map(ToOwned::to_owned).collect())
}

impl Tool {
    fn find(around: &Around, folders: &[PathBuf], name: &str) -> Self {
        let path = on_path(folders, name);
        let mut tool = Self::default();
        for package in packages(name, path.as_deref()) {
            tool.seen.extend(package.as_bytes());
            tool.seen.push(0);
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

fn homes_of(path: &Path) -> Vec<PathBuf> {
    let real = dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let above = |path: &Path| {
        path.ancestors()
            .skip(1)
            .take(2)
            .map(Path::to_path_buf)
            .collect()
    };
    [path, &real]
        .into_iter()
        .flat_map::<Vec<_>, _>(above)
        .collect()
}

fn variable(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from)
}

fn places_of_python(homes: &[PathBuf]) -> Vec<PathBuf> {
    let versions = homes.iter().flat_map(|home| listed(&home.join("lib")));
    let versions = versions.filter(|version| name_of(version).starts_with("python"));
    let in_versions = versions
        .flat_map(|version| ["site-packages", "dist-packages"].map(|name| version.join(name)));
    let on_windows = homes.iter().map(|home| home.join("Lib/site-packages"));
    in_versions.chain(on_windows).collect()
}

fn places_of_ruby(homes: &[PathBuf]) -> Vec<PathBuf> {
    let folders = ["lib/ruby/gems", "lib/gems", ".gem/ruby", "share/gem/ruby"];
    let versions = homes
        .iter()
        .flat_map(|home| folders.map(|folder| home.join(folder)))
        .flat_map(|folder| listed(&folder));
    let chosen = std::env::var_os("GEM_PATH");
    let chosen = chosen.iter().flat_map(std::env::split_paths);
    versions
        .chain(variable("GEM_HOME"))
        .chain(chosen)
        .map(|folder| folder.join("specifications"))
        .collect()
}

fn packages(name: &str, path: Option<&Path>) -> Names {
    let mut homes: Vec<PathBuf> = path.map_or_default(homes_of);
    let has_an_environment = homes.iter().any(|home| home.join("pyvenv.cfg").is_file());
    let of_the_user = std::env::home_dir();
    let places = match name {
        "python" | "python3" => {
            homes.extend(variable("VIRTUAL_ENV"));
            homes.push(PathBuf::from("/usr/local"));
            homes.extend(of_the_user.map(|home| home.join(".local")));
            let of_windows =
                variable("APPDATA").map_or_default(|home| listed(&home.join("Python")));
            let mut places = places_of_python(&homes);
            places.extend(
                of_windows
                    .iter()
                    .map(|version| version.join("site-packages")),
            );
            places
        }
        "ruby" => {
            homes.extend(["/opt/homebrew", "/usr/local", "/var"].map(PathBuf::from));
            homes.extend(of_the_user.iter().map(|home| home.join(".local")));
            homes.extend(of_the_user);
            places_of_ruby(&homes)
        }
        _ if has_an_environment => places_of_python(&homes),
        _ => return Names::new(),
    };
    let found = places.iter().flat_map(|place| listed(place));
    found
        .map(|entry| name_of(&entry))
        .filter(|name| {
            [".dist-info", ".egg-info", ".egg-link", ".gemspec"]
                .iter()
                .any(|end| name.ends_with(end))
        })
        .collect()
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

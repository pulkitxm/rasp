use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use rayon::prelude::*;

use super::around::Around;
use super::machine::{JAVA_HOME, set};
use super::started::Started;
use crate::browsers;

pub(super) type Names = BTreeSet<String>;
type Tools = BTreeMap<String, Arc<Tool>>;

const PROGRAMS: [&str; 72] = [
    "basedpyright",
    "bun",
    "bundle",
    "bunx",
    "c++",
    "cargo",
    "cc",
    "chrome",
    "chromedriver",
    "chromium",
    "clang",
    "clang++",
    "cmake",
    "composer",
    "convert",
    "corepack",
    "dart",
    "deno",
    "docker",
    "dotnet",
    "elixir",
    "ffmpeg",
    "ffprobe",
    "firefox",
    "flutter",
    "g++",
    "gcc",
    "geckodriver",
    "gem",
    "go",
    "gradle",
    "java",
    "javac",
    "jq",
    "karma",
    "kotlinc",
    "lhci",
    "magick",
    "make",
    "mix",
    "msedge",
    "mvn",
    "mypy",
    "node",
    "npm",
    "npx",
    "openssl",
    "pg_dump",
    "php",
    "phpunit",
    "pip",
    "pip3",
    "pnpm",
    "pnpx",
    "poetry",
    "psql",
    "pyrefly",
    "pyright",
    "pytest",
    "python",
    "python3",
    "rake",
    "ruby",
    "rustc",
    "sqlite3",
    "swift",
    "swiftc",
    "uv",
    "uvx",
    "xcodebuild",
    "yarn",
    "zig",
];

pub(super) const BROWSERS: &str = "installed browsers";

const NAMED_IN_CODE: [(&str, &[&str]); 34] = [
    ("browserstack", &[BROWSERS]),
    ("capybara", &[BROWSERS]),
    ("chrome-launcher", &[BROWSERS]),
    ("chrome_bin", &[BROWSERS]),
    ("chrome_path", &[BROWSERS]),
    ("chromedp", &[BROWSERS]),
    ("chromeheadless", &[BROWSERS]),
    ("chromiumoxide", &[BROWSERS]),
    ("cuprite", &[BROWSERS]),
    ("cypress", &[BROWSERS]),
    ("fantoccini", &[BROWSERS]),
    ("ffmpeg-python", FFMPEG),
    ("ffmpeg_path", FFMPEG),
    ("fluent-ffmpeg", FFMPEG),
    ("go-rod", &[BROWSERS]),
    ("google chrome", &[BROWSERS]),
    ("google-chrome", &[BROWSERS]),
    ("graphicsmagick", MAGICK),
    ("headless_chrome", &[BROWSERS]),
    ("imagemagick", MAGICK),
    ("import ffmpeg", FFMPEG),
    ("lighthouse", &[BROWSERS]),
    ("microsoft-edge", &[BROWSERS]),
    ("mini_magick", MAGICK),
    ("minimagick", MAGICK),
    ("moviepy", FFMPEG),
    ("nightwatch", &[BROWSERS]),
    ("playwright", &[BROWSERS]),
    ("puppeteer", &[BROWSERS]),
    ("pydub", FFMPEG),
    ("selenium", &[BROWSERS]),
    ("streamio-ffmpeg", FFMPEG),
    ("testcafe", &[BROWSERS]),
    ("webdriver", &[BROWSERS]),
];
const FFMPEG: &[&str] = &["ffmpeg", "ffprobe"];
const MAGICK: &[&str] = &["convert", "magick"];

const STARTS: [(&str, &[&str]); 52] = [
    ("basedpyright", &["python", "python3"]),
    ("bun", &["node"]),
    ("bundle", &["ruby"]),
    ("bunx", &["bun"]),
    ("cargo", &["cc", "rustc"]),
    ("chrome", &[BROWSERS]),
    ("chromedriver", &[BROWSERS]),
    ("chromium", &[BROWSERS]),
    ("cmake", &["c++", "cc", "make"]),
    ("composer", &["php"]),
    ("corepack", &["node"]),
    ("elixir", &["erl"]),
    ("firefox", &[BROWSERS]),
    ("flutter", &["dart"]),
    ("geckodriver", &[BROWSERS]),
    ("gem", &["ruby"]),
    ("go", &["cc"]),
    ("gradle", &["java", "javac"]),
    ("hatch", &["python", "python3"]),
    ("javac", &["java"]),
    ("karma", &[BROWSERS]),
    ("kotlinc", &["java"]),
    ("lhci", &[BROWSERS]),
    ("make", &["c++", "cc"]),
    ("mix", &["elixir"]),
    ("msedge", &[BROWSERS]),
    ("mvn", &["java", "javac"]),
    ("mypy", &["python", "python3"]),
    ("nox", &["python", "python3"]),
    ("npm", &["node"]),
    ("npx", &["npm"]),
    ("pdm", &["python", "python3"]),
    ("phpunit", &["php"]),
    ("pip", &["python"]),
    ("pip3", &["python3"]),
    ("pipenv", &["python", "python3"]),
    ("pnpm", &["node"]),
    ("pnpx", &["pnpm"]),
    ("poetry", &["python", "python3"]),
    ("pyrefly", &["python", "python3"]),
    ("pyright", &["python", "python3"]),
    ("pytest", &["python", "python3"]),
    ("python3", &["python"]),
    ("rake", &["ruby"]),
    ("rubocop", &["ruby"]),
    ("rustc", &["cc"]),
    ("swiftc", &["swift"]),
    ("tox", &["python", "python3"]),
    ("ty", &["python", "python3"]),
    ("uv", &["python", "python3"]),
    ("uvx", &["uv"]),
    ("yarn", &["node"]),
];

const OF_FFMPEG: &[&str] = &["libav", "libpostproc", "libsw"];
const OF_IMAGEMAGICK: &[&str] = &["libMagick"];

const LIBRARIES: [(&str, &[&str]); 13] = [
    ("clang", &["libLLVM", "libclang-cpp"]),
    ("convert", OF_IMAGEMAGICK),
    ("ffmpeg", OF_FFMPEG),
    ("ffprobe", OF_FFMPEG),
    ("magick", OF_IMAGEMAGICK),
    ("node", &["libnode"]),
    ("openssl", &["libcrypto", "libssl"]),
    ("pg_dump", &["libpq"]),
    ("psql", &["libpq"]),
    ("python", &["libpython", "python3"]),
    (
        "ruby",
        &["libruby", "msvcrt-ruby", "ucrt-ruby", "x64-ucrt-ruby"],
    ),
    ("rustc", &["librustc_driver", "rustc_driver"]),
    ("sqlite3", &["libsqlite3"]),
];

const AT_THE_TOP: [&str; 7] = [
    "Python",
    "VERSION",
    "build.txt",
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

fn is_prose(program: &str, before: &[u8], after: &[u8]) -> bool {
    let Some(after) = after.strip_prefix(b" ") else {
        return false;
    };
    match program {
        "convert" => {
            let quote = before.last().filter(|byte| b"\"'`".contains(byte));
            let end = quote.and_then(|quote| after.iter().position(|byte| byte == quote));
            end.and_then(|end| after.get(..end)).is_some_and(|words| {
                !words.is_empty() && !words.iter().any(|byte| b".:$%-/\\~*@{\"'`".contains(byte))
            })
        }
        "chrome" | "chromium" | "firefox" => {
            after.starts_with(b"version")
                || after.starts_with(b"major")
                || matches!(after, [b'0'..=b'9' | b'<' | b'>' | b'=', ..])
        }
        _ => false,
    }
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
                && !is_prose(program, before, after)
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

const LONGEST: usize = longest();

const fn longest() -> usize {
    let mut longest = 0;
    let mut programs: &[&str] = &PROGRAMS;
    while let [program, others @ ..] = programs {
        if program.len() > longest {
            longest = program.len();
        }
        programs = others;
    }
    longest
}

fn program_at(text: &[u8], at: usize) -> Option<&'static str> {
    let rest = text.get(at..)?;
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
        if class & FIRST != 0 && before & WORD == 0 && text.get(at..).is_some_and(may_be_a_program)
        {
            search.look(at);
        }
        before = class;
    }
    if search.is_script && memchr::memmem::find(text, OF_COMPOSER).is_some() {
        _ = search.found.insert("php");
    }
    add_named_in_code(name, text, search.is_script, &mut search.found);
    search.found
}

const OF_COMPOSER: &[u8] = b"vendor/bin/";
const STEP: usize = 3;

const fn three_letters(text: &[u8]) -> usize {
    if let [first, second, third, ..] = text {
        ((*first & 31) as usize) << 10 | ((*second & 31) as usize) << 5 | (*third & 31) as usize
    } else {
        0
    }
}

const fn letters_of_names(starts: usize) -> [u32; 1024] {
    let mut all = [0; 1024];
    let mut words: &[(&str, &[&str])] = &NAMED_IN_CODE;
    while let [(word, _), others @ ..] = words {
        let mut word = word.as_bytes();
        let mut steps = 0;
        while let [_, rest @ ..] = word
            && steps < starts
        {
            let letters = three_letters(word);
            let (_, from_here) = all.split_at_mut(letters >> 5);
            if let Some((bits, _)) = from_here.split_first_mut() {
                *bits |= 1 << (letters & 31);
            }
            word = rest;
            steps += 1;
        }
        words = others;
    }
    all
}

static LETTERS_OF_NAMES: [u32; 1024] = letters_of_names(STEP);
static FIRST_LETTERS_OF_NAMES: [u32; 1024] = letters_of_names(1);

fn has(letters: &[u32; 1024], text: &[u8]) -> bool {
    let wanted = three_letters(text);
    let bits = letters.get(wanted >> 5).copied().unwrap_or_default();
    bits >> (wanted & 31) & 1 == 1
}

fn named_at(text: &[u8]) -> Option<&'static [&'static str]> {
    if !has(&FIRST_LETTERS_OF_NAMES, text) {
        return None;
    }
    let is_here = |word: &str| {
        text.get(..word.len())
            .is_some_and(|text| text.eq_ignore_ascii_case(word.as_bytes()))
    };
    let mut words = NAMED_IN_CODE.iter();
    let (_, started) = words.find(|(word, _)| is_here(word))?;
    Some(started)
}

fn names_in_code(text: &[u8]) -> Vec<(usize, &'static [&'static str])> {
    let mut found = Vec::new();
    let (pieces, _) = text.as_chunks::<STEP>();
    for (piece, letters) in pieces.iter().enumerate() {
        if has(&LETTERS_OF_NAMES, letters) {
            add_names_near(text, piece * STEP, &mut found);
        }
    }
    found
}

#[inline(never)]
fn add_names_near(text: &[u8], end: usize, found: &mut Vec<(usize, &'static [&'static str])>) {
    let starts = end.saturating_sub(STEP - 1)..=end;
    found.extend(starts.filter_map(|at| Some((at, named_at(text.get(at..)?)?))));
}

fn add_named_in_code(name: &str, text: &[u8], is_script: bool, found: &mut BTreeSet<&'static str>) {
    let lists_packages = WITH_SCRIPTS.iter().any(|file| name.ends_with(file));
    let mut comment = 0;
    for (at, started) in names_in_code(text) {
        let is_known = started.iter().all(|program| found.contains(program));
        let is_a_key = || lists_packages && text.get(at..).is_some_and(is_a_key);
        if at < comment || is_known || is_a_key() {
            continue;
        }
        let line = Line::around(text, at, is_script);
        if line.is_a_comment {
            comment = line.end;
        } else {
            found.extend(started);
        }
    }
}

fn is_a_key(after: &[u8]) -> bool {
    let is_a_sign = |byte: &u8| matches!(byte, b'"' | b'\n');
    let end = after.iter().position(is_a_sign);
    let after = end.and_then(|end| after.get(end..)?.strip_prefix(b"\""));
    after.is_some_and(|after| after.trim_ascii_start().starts_with(b":"))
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
    super::environments::forget();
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

const AS_A_SHELL_LOOKS: &[&str] = if cfg!(windows) { &[".exe", ""] } else { &[""] };
const AS_WINDOWS_LOOKS: &[&str] = &[".exe", ".cmd", ".bat"];

fn on_path(folders: &[PathBuf], name: &str) -> Vec<PathBuf> {
    let mut path = OsString::new();
    let mut first = |endings: &[&str]| {
        folders.iter().find_map(|folder| {
            endings.iter().find_map(|end| {
                set(&mut path, folder, &format!("{name}{end}"));
                let path = Path::new(&path);
                path.is_file().then(|| path.to_path_buf())
            })
        })
    };
    let mut found: Vec<PathBuf> = first(AS_A_SHELL_LOOKS).into_iter().collect();
    if cfg!(windows) {
        found.extend(first(AS_WINDOWS_LOOKS));
        found.dedup();
    }
    found
}

pub(super) fn listed(folder: &Path) -> Vec<PathBuf> {
    let entries = rasp_write::list(folder).unwrap_or_default();
    let mut paths: Vec<PathBuf> = entries.into_iter().map(|entry| entry.path()).collect();
    paths.sort_unstable();
    paths
}

pub(super) fn name_of(path: &Path) -> String {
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

pub(super) fn add_length(seen: &mut Vec<u8>, path: &Path) {
    seen.push(b'?');
    seen.extend(
        std::fs::metadata(path)
            .map_or(0, |meta| meta.len())
            .to_le_bytes(),
    );
}

impl Tool {
    fn browsers(around: &Around, folders: &[PathBuf]) -> Self {
        let named = browsers::names().flat_map(|name| on_path(folders, name));
        let mut tool = Self::default();
        let mut seen = BTreeSet::new();
        for path in named.chain(browsers::places()) {
            let mut started = Started::default();
            started.add(around, &path);
            _ = seen.insert(started.seen);
            tool.starts.extend(started.starts);
        }
        _ = tool.starts.remove(BROWSERS);
        tool.seen = seen.into_iter().flatten().collect();
        tool
    }

    fn find(around: &Around, folders: &[PathBuf], name: &str) -> Self {
        if name == BROWSERS {
            return Self::browsers(around, folders);
        }
        let paths = on_path(folders, name);
        let path = paths.first();
        let mut tool = Self::default();
        for package in packages(name, path.map(PathBuf::as_path)) {
            tool.seen.extend(package.as_bytes());
            tool.seen.push(0);
        }
        let Some(path) = path else {
            return tool;
        };
        let real = dunce::canonicalize(path).unwrap_or_else(|_| path.clone());
        tool.seen.extend(name.as_bytes());
        tool.seen.push(0);
        let starts = STARTS.iter().filter(|(starter, _)| *starter == name);
        let started = starts.flat_map(|(_, started)| started.iter());
        tool.starts.extend(started.map(|name| (*name).to_owned()));
        if path.parent().is_some_and(|dir| dir.ends_with("Scripts")) {
            _ = tool.starts.insert("python".to_owned());
        }
        let mut started = Started::default();
        for path in &paths {
            started.add(around, path);
        }
        tool.seen.extend(started.seen);
        tool.starts.extend(started.starts);
        for file in files_of_the_version(name, path, &real) {
            add_file(around, &mut tool.seen, &file);
        }
        for version in installed_versions(name, path, &real) {
            tool.seen.extend(version.as_bytes());
            tool.seen.push(0);
        }
        tool
    }
}

pub(super) fn homes_of(path: &Path) -> Vec<PathBuf> {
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

pub(super) fn variable(name: &str) -> Option<PathBuf> {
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

pub(super) fn starts_python(names: &Names) -> bool {
    let is_python = |name: &str| matches!(name, "python" | "python3");
    names.iter().any(|name| {
        let started = STARTS.iter().filter(|(starter, _)| starter == name);
        is_python(name)
            || started
                .flat_map(|(_, started)| *started)
                .any(|name| is_python(name))
    })
}

pub(super) fn packages_in(homes: &[PathBuf]) -> Names {
    installed(&places_of_python(homes))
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
    installed(&places)
}

fn installed(places: &[PathBuf]) -> Names {
    let found = places.iter().flat_map(|place| listed(place));
    found
        .filter_map(|entry| {
            let name = name_of(&entry);
            let is_wanted = [".dist-info", ".egg-info", ".egg-link", ".gemspec"]
                .iter()
                .any(|end| name.ends_with(end));
            is_wanted.then(|| match contents_of_a_build(&entry) {
                Some(contents) => format!("{name} {contents}"),
                None => name,
            })
        })
        .collect()
}

fn contents_of_a_build(about: &Path) -> Option<String> {
    let is_of_an_index =
        about.extension()? != "dist-info" || !about.join("direct_url.json").is_file();
    if is_of_an_index {
        return None;
    }
    let record = rasp_write::read_to_string(&about.join("RECORD")).ok()?;
    let inside = name_of(about);
    let is_of_the_package = |line: &&str| {
        !line.starts_with(inside.as_str())
            && !line.starts_with("..")
            && !line.starts_with("__editable__")
            && !line.contains(".pth,")
            && !line.contains("__pycache__")
    };
    let mut lines: Vec<&str> = record.lines().filter(is_of_the_package).collect();
    lines.sort_unstable();
    Some(format!(
        "{:032x}",
        crate::cache::content(lines.join("\n").as_bytes())
    ))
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

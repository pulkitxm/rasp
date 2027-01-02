use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};
use std::sync::{LazyLock, Mutex, OnceLock, PoisonError};

use anyhow::Result;
use rayon::prelude::*;
use regex::Regex;

use super::cfamily::is_include_fragment;
use super::tidy_commands::Folders;
use crate::cache::Later;

const INCLUDERS: usize = 8;

pub(super) fn compile(pattern: &str) -> Regex {
    #[expect(clippy::expect_used, reason = "every pattern is a literal")]
    Regex::new(pattern).expect("the pattern is valid")
}

pub(super) fn cleaned(path: &Path) -> PathBuf {
    let mut clean = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => _ = clean.pop(),
            Component::CurDir => {}
            part => clean.push(part),
        }
    }
    clean
}

pub(super) fn unescaped(printed: &str) -> String {
    without_escapes(printed, &['\\', '"'])
}

pub(super) fn unescaped_argument(printed: &str) -> String {
    without_escapes(printed, &['\\', '"', '$'])
}

fn without_escapes(printed: &str, known: &[char]) -> String {
    let mut chars = printed.chars().peekable();
    let mut path = String::with_capacity(printed.len());
    while let Some(c) = chars.next() {
        let escaped = chars.next_if(|next| c == '\\' && known.contains(next));
        path.push(escaped.unwrap_or(c));
    }
    path
}

pub(super) fn opened(path: &Path) -> PathBuf {
    let mut folder = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                if cfg!(unix)
                    && folder.is_symlink()
                    && let Ok(real) = dunce::canonicalize(&folder)
                {
                    folder = real;
                }
                _ = folder.pop();
            }
            Component::CurDir => {}
            part => folder.push(part),
        }
    }
    folder
}

pub(super) fn unknown_to_clang(rel: &str) -> Option<&'static str> {
    match rel.rsplit_once('.')?.1 {
        "inl" | "ipp" | "h++" => Some("c++-header"),
        "cuh" => Some("cuda"),
        _ => None,
    }
}

pub(super) fn utf16_sources<'text>(
    folders: &'text Folders,
    printed: &'text str,
) -> impl Iterator<Item = PathBuf> {
    static UTF16: LazyLock<Regex> =
        LazyLock::new(|| compile(r"UTF-16 \([LB]E\) byte order mark detected in '([^\n]+)'"));
    UTF16
        .captures_iter(printed)
        .filter_map(|caught| Some(folders.find(caught.get(1)?.as_str())))
}

fn utf16(bytes: &[u8]) -> Option<String> {
    let (read, rest): (fn([u8; 2]) -> u16, _) = match bytes {
        [0xFF, 0xFE, rest @ ..] => (u16::from_le_bytes, rest),
        [0xFE, 0xFF, rest @ ..] => (u16::from_be_bytes, rest),
        _ => return None,
    };
    let (units, odd) = rest.as_chunks::<2>();
    if !odd.is_empty() {
        return None;
    }
    let units: Vec<u16> = units.iter().map(|unit| read(*unit)).collect();
    String::from_utf16(&units).ok()
}

#[derive(Default)]
struct Shown {
    dir: Option<tempfile::TempDir>,
    copies: BTreeMap<PathBuf, PathBuf>,
    overlay: Option<PathBuf>,
}

#[derive(Default)]
pub(super) struct Utf8Views(Mutex<Shown>);

impl Utf8Views {
    pub(super) fn overlay(&self) -> Option<PathBuf> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .overlay
            .clone()
    }

    pub(super) fn add(&self, path: &Path) -> Result<bool> {
        let mut shown = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if shown.copies.contains_key(path) {
            return Ok(true);
        }
        let Some(bytes) = rasp_write::own_file(path) else {
            return Ok(false);
        };
        let Some(text) = utf16(&bytes) else {
            return Ok(false);
        };
        let folder = match &shown.dir {
            Some(dir) => dir.path().to_path_buf(),
            None => shown
                .dir
                .insert(crate::crash::folder()?)
                .path()
                .to_path_buf(),
        };
        let number = shown.copies.len();
        let copy = folder.join(format!("{number}.txt"));
        std::fs::write(&copy, text.as_bytes())?;
        drop(shown.copies.insert(path.to_path_buf(), copy));
        let roots: Vec<serde_json::Value> = shown
            .copies
            .iter()
            .map(|(path, copy)| {
                serde_json::json!({
                    "type": "file",
                    "name": dunce::simplified(path).to_string_lossy(),
                    "external-contents": copy.to_string_lossy(),
                })
            })
            .collect();
        let overlay = folder.join(format!("{number}.json"));
        let described = serde_json::json!({
            "version": 0,
            "use-external-names": false,
            "roots": roots,
        });
        std::fs::write(&overlay, described.to_string())?;
        shown.overlay = Some(overlay);
        drop(shown);
        Ok(true)
    }
}

static OBJECTIVE_C: LazyLock<Regex> = LazyLock::new(|| {
    compile(r"(?m)^[ \t]*(?:@(?:interface|protocol|class|import)\b|#[ \t]*import\b)")
});

static COMMENT_OR_STRING: LazyLock<Regex> =
    LazyLock::new(|| compile(r#"(?s)"(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*'|/\*.*?\*/|//[^\n]*"#));

static CPP_ONLY: LazyLock<Regex> = LazyLock::new(|| {
    compile(
        r#"^\s*(?:namespace(?:\s+\w|\s*\{|\s*$)|template\s*<|class\s+\w|using\s+\w|(?:public|private|protected)\s*:|extern\s+"C"|virtual\s+[\w~]|explicit\s+\w)|\bstd::|\benum\s+(?:class|struct)\b"#,
    )
});

static CPP_LIBRARY: LazyLock<Regex> = LazyLock::new(|| compile(r"^include\s*<[a-z_]+>"));

fn without_comments(text: &str) -> Cow<'_, str> {
    COMMENT_OR_STRING.replace_all(text, |found: &regex::Captures<'_>| match &found[0] {
        "\"C\"" => "\"C\"",
        comment if comment.starts_with('/') => " ",
        _ => "\"\"",
    })
}

fn names_cpp(text: &str) -> bool {
    text.contains("__cplusplus") || text.contains("c_plusplus")
}

pub(super) fn is_all_seen_by_c(header: &Path) -> bool {
    twin(header) != Some(Twin::Cpp) && !names_cpp(&text_of(header))
}

fn text_of(header: &Path) -> String {
    let bytes = rasp_write::own_file(header).unwrap_or_default();
    utf16(&bytes).unwrap_or_else(|| String::from_utf8_lossy(&bytes).into_owned())
}

fn reads_as_cpp(text: &str) -> bool {
    let code = without_comments(text.trim_start_matches('\u{feff}'));
    let mut conditions = Vec::new();
    for line in code.lines() {
        let directive = line
            .trim_start()
            .strip_prefix('#')
            .map_or("", str::trim_start);
        if directive.starts_with("if") {
            let is_about_cpp = names_cpp(directive);
            conditions.push((is_about_cpp, is_about_cpp));
        } else if directive.starts_with("el") {
            if let Some((all, branch)) = conditions.last_mut() {
                *branch = *all || names_cpp(directive);
            }
        } else if directive.starts_with("endif") {
            _ = conditions.pop();
        } else if !conditions.iter().any(|(_, branch)| *branch) {
            let cpp_only = if line.trim_start().starts_with('#') {
                CPP_LIBRARY.is_match(directive)
            } else {
                CPP_ONLY.is_match(line)
            };
            if cpp_only {
                return true;
            }
        }
    }
    false
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) enum Twin {
    C,
    Cpp,
}

pub(super) fn twin(header: &Path) -> Option<Twin> {
    if header.extension().is_none_or(|ext| ext != "h") {
        return None;
    }
    let has = |extensions: &[&str]| {
        let mut extensions = extensions.iter();
        extensions.any(|ext| rasp_write::is_file(&header.with_extension(ext)))
    };
    if has(&["c"]) {
        Some(Twin::C)
    } else {
        has(&["cc", "cpp", "cxx", "c++"]).then_some(Twin::Cpp)
    }
}

pub(super) fn starts_as_cpp(header: &Path) -> bool {
    if header.extension().is_none_or(|ext| ext != "h") {
        return false;
    }
    let text = text_of(header);
    !OBJECTIVE_C.is_match(&text)
        && match twin(header) {
            Some(Twin::C) => false,
            Some(Twin::Cpp) => true,
            None => reads_as_cpp(&text),
        }
}

pub(super) fn other_languages(header: &Path) -> (&'static [&'static str], bool) {
    static CPP: LazyLock<Regex> = LazyLock::new(|| {
        compile(
            r"(?m)^[ \t]*(?:(?:class|namespace|template|using|public|private|protected)\b|#[ \t]*include[ \t]*<[a-z_]+>)|\bstd::",
        )
    });
    if header.extension().is_none_or(|ext| ext != "h") {
        return (&[], false);
    }
    let text = text_of(header);
    if OBJECTIVE_C.is_match(&text) {
        (&["objective-c-header", "objective-c++-header"], true)
    } else {
        (&["c++-header"], CPP.is_match(&text))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) enum Cpp {
    Never,
    WhenLikely,
    WhenClean,
    WhenBetter,
}

#[derive(Default)]
pub(super) struct Includers {
    files: OnceLock<Vec<PathBuf>>,
    graph: OnceLock<Graph>,
    tree: OnceLock<String>,
}

struct Include {
    name: String,
    header: PathBuf,
    folder: Option<String>,
}

struct Graph {
    cpp: bool,
    only_in_c: BTreeSet<String>,
    includers: BTreeMap<String, BTreeSet<String>>,
    includes: HashMap<PathBuf, Vec<Include>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) struct Reach {
    pub(super) names: BTreeSet<String>,
    pub(super) folders: Vec<String>,
}

const FOLDERS: usize = 64;

pub(super) fn is_header(rel: &str) -> bool {
    unknown_to_clang(rel).is_some()
        || rel
            .rsplit_once('.')
            .is_some_and(|(_, ext)| matches!(ext, "h" | "hh" | "hpp" | "hxx" | "H"))
}

impl Includers {
    pub(super) fn of(&self, root: &Path, part: &str) -> Vec<String> {
        let index = &self.graph(root).includers;
        let mut seen = BTreeSet::from([part]);
        let mut queue = VecDeque::from([part]);
        let mut sources = Vec::new();
        let mut headers = Vec::new();
        while let Some(part) = queue.pop_front() {
            for source in index.get(part).into_iter().flatten() {
                if sources.len() == INCLUDERS {
                    return sources;
                }
                if !seen.insert(source) {
                    continue;
                }
                if is_header(source) {
                    queue.push_back(source);
                    if unknown_to_clang(source).is_none() {
                        headers.push(source.clone());
                    }
                } else {
                    sources.push(source.clone());
                }
            }
        }
        if sources.is_empty() {
            headers.truncate(INCLUDERS);
            return headers;
        }
        sources
    }

    fn graph(&self, root: &Path) -> &Graph {
        self.graph.get_or_init(|| {
            _ = self.tree(root);
            graph(root, self.files(root))
        })
    }

    pub(super) fn cpp(&self, root: &Path, header: &str) -> Cpp {
        let graph = self.graph(root);
        match (graph.cpp, graph.only_in_c.contains(header)) {
            (false, true) => Cpp::Never,
            (false, false) => Cpp::WhenLikely,
            (true, true) => Cpp::WhenClean,
            (true, false) => Cpp::WhenBetter,
        }
    }

    pub(super) fn tree(&self, root: &Path) -> &str {
        self.tree.get_or_init(|| tree(self.files(root)))
    }

    fn files(&self, root: &Path) -> &[PathBuf] {
        self.files
            .get_or_init(|| super::every_file(&[root.to_path_buf()]))
    }

    pub(super) fn held(root: &Path, later: &mut Later) -> bool {
        let files: Vec<PathBuf> = super::walk(&[root.to_path_buf()]).collect();
        let folders: BTreeSet<&Path> = files
            .iter()
            .filter_map(|file| file.parent())
            .filter(|folder| folder.starts_with(root))
            .collect();
        folders
            .into_iter()
            .all(|folder| later.holds_the_same_names(folder))
            && files
                .iter()
                .filter(|file| may_include(file))
                .all(|file| later.held(file))
    }

    pub(super) fn reach(&self, root: &Path, rel: &str) -> Reach {
        let includes = &self.graph(root).includes;
        let start = root.join(rel);
        let mut seen = BTreeSet::from([start.as_path()]);
        let mut queue = VecDeque::from([start.as_path()]);
        let mut reach = Reach::default();
        while let Some(file) = queue.pop_front() {
            for include in includes.get(file).into_iter().flatten() {
                if let Some(folder) = &include.folder {
                    let known = reach.folders.contains(folder);
                    if !known && reach.folders.len() == FOLDERS {
                        continue;
                    }
                    if !known {
                        reach.folders.push(folder.clone());
                    }
                    _ = reach.names.insert(include.name.clone());
                }
                if seen.insert(&include.header) {
                    queue.push_back(&include.header);
                }
            }
        }
        reach
    }

    pub(super) fn fragments(&self, root: &Path, rel: &str) -> BTreeSet<String> {
        let includes = &self.graph(root).includes;
        let mut seen = BTreeSet::new();
        let mut queue = vec![root.join(rel)];
        while let Some(file) = queue.pop() {
            for include in includes.get(&file).into_iter().flatten() {
                let header = crate::engine::relative(root, &include.header);
                if is_include_fragment(&header) && seen.insert(header) {
                    queue.push(include.header.clone());
                }
            }
        }
        seen
    }

    pub(super) fn language(&self, root: &Path, part: &str) -> Option<&'static str> {
        match unknown_to_clang(part)? {
            "c++-header" if self.graph(root).only_in_c.contains(part) => Some("c-header"),
            language => Some(language),
        }
    }
}

pub(super) fn is_a_system_header(header: &Path) -> bool {
    static PRAGMA: LazyLock<Regex> = LazyLock::new(|| {
        compile(r"(?m)^[ \t]*#[ \t]*pragma[ \t]+(?:GCC|clang)[ \t]+system_header\b")
    });
    let bytes = rasp_write::own_file(header).unwrap_or_default();
    PRAGMA.is_match(&String::from_utf8_lossy(&bytes))
}

fn is_objective_c(file: &Path) -> bool {
    file.extension().is_some_and(|ext| ext == "m")
}

fn may_include(file: &Path) -> bool {
    is_objective_c(file) || super::cfamily::is_c_family(&file.to_string_lossy())
}

fn from_root(root: &Path, folder: &Path) -> String {
    let rel = crate::engine::relative(root, folder);
    if rel.is_empty() { ".".to_owned() } else { rel }
}

fn tree(files: &[PathBuf]) -> String {
    let states: Vec<String> = files
        .par_iter()
        .map(|file| {
            let state = may_include(file)
                .then(|| rasp_write::metadata(file).ok())
                .flatten()
                .map(|meta| (meta.len(), meta.modified().ok()));
            format!("{}{state:?}", file.display())
        })
        .collect();
    let mut hasher = twox_hash::XxHash3_128::new();
    for state in states {
        hasher.write(state.as_bytes());
        hasher.write(&[0]);
    }
    format!("{:x}", hasher.finish_128())
}

fn beside(first: &Path, second: &Path) -> usize {
    first
        .components()
        .zip(second.components())
        .take_while(|(one, other)| one == other)
        .count()
}

fn nearest<'a>(from: &Path, headers: &[&'a PathBuf]) -> Option<&'a PathBuf> {
    let closest = headers.iter().map(|header| beside(from, header)).max()?;
    let mut near = headers
        .iter()
        .filter(|header| beside(from, header) == closest);
    let header = near.next()?;
    near.next().is_none().then_some(*header)
}

const NAMESAKES: usize = 64;

type Read<'a> = (&'a PathBuf, BTreeSet<&'a PathBuf>, Vec<Include>);

fn reached<'a>(read: &[Read<'a>], starts: impl Fn(&Path) -> bool) -> BTreeSet<&'a PathBuf> {
    let included: HashMap<&PathBuf, &BTreeSet<&PathBuf>> = read
        .iter()
        .map(|(source, headers, _)| (*source, headers))
        .collect();
    let mut queue: Vec<&PathBuf> = read
        .iter()
        .map(|(source, _, _)| *source)
        .filter(|source| starts(source))
        .collect();
    let mut seen = BTreeSet::new();
    while let Some(file) = queue.pop() {
        for header in included.get(file).into_iter().copied().flatten() {
            if seen.insert(*header) {
                queue.push(header);
            }
        }
    }
    seen
}

fn graph(root: &Path, files: &[PathBuf]) -> Graph {
    static INCLUDE: LazyLock<Regex> = LazyLock::new(|| {
        compile(r#"(?m)^\x{FEFF}?[ \t]*#[ \t]*(?:include|import)[ \t]*(?:"([^"\n]+)"|<([^>\n]+)>)"#)
    });
    let mut named: HashMap<&OsStr, Vec<&PathBuf>> = HashMap::new();
    for file in files {
        if let Some(name) = file.file_name() {
            named.entry(name).or_default().push(file);
        }
    }
    let read: Vec<Read<'_>> = files
        .par_iter()
        .filter(|file| may_include(file))
        .map(|source| {
            let (Some(bytes), Some(folder)) = (rasp_write::own_file(source), source.parent())
            else {
                return (source, BTreeSet::new(), Vec::new());
            };
            let text = utf16(&bytes).map_or_else(|| String::from_utf8_lossy(&bytes), Cow::Owned);
            let mut headers = BTreeSet::new();
            let mut includes = Vec::new();
            for caught in INCLUDE.captures_iter(&text) {
                let quoted = caught.get(1);
                let Some(name) = quoted.or_else(|| caught.get(2)) else {
                    continue;
                };
                let name = name.as_str();
                let near = cleaned(&folder.join(name));
                let ending = cleaned(Path::new(name));
                let candidates = ending
                    .file_name()
                    .and_then(|name| named.get(name))
                    .map_or(&[][..], Vec::as_slice);
                let here = candidates.iter().find(|header| ***header == near);
                let found: Vec<&PathBuf> = here.map_or_else(
                    || {
                        candidates
                            .iter()
                            .copied()
                            .filter(|header| header.ends_with(&ending))
                            .collect()
                    },
                    |here| vec![*here],
                );
                let nearest = nearest(source, &found);
                if found.len() > NAMESAKES {
                    headers.extend(nearest);
                } else {
                    headers.extend(found.iter().copied());
                }
                let Some(header) = nearest else {
                    continue;
                };
                let direct = here.is_some() && quoted.is_some();
                if !direct && name.split(['/', '\\']).any(|part| part == "..") {
                    continue;
                }
                let above = header.ancestors().nth(ending.components().count());
                includes.push(Include {
                    name: name.to_owned(),
                    header: header.clone(),
                    folder: above
                        .filter(|_| !direct)
                        .map(|above| from_root(root, above)),
                });
            }
            headers.retain(|header| super::cfamily::is_c_family(&header.to_string_lossy()));
            (source, headers, includes)
        })
        .collect();
    let named = |file: &Path, name: &str| file.extension().is_some_and(|ext| ext == name);
    let elsewhere = reached(&read, |file| {
        !named(file, "c")
            && !is_objective_c(file)
            && !named(file, "h")
            && unknown_to_clang(&file.to_string_lossy()).is_none()
    });
    let only_in_c = reached(&read, |file| named(file, "c") || is_objective_c(file))
        .difference(&elsewhere)
        .map(|header| crate::engine::relative(root, header))
        .collect();
    let mut graph = Graph {
        only_in_c,
        cpp: files.iter().any(|file| {
            super::cfamily::is_c_family(&file.to_string_lossy())
                && file.extension().is_some_and(|ext| ext != "c" && ext != "h")
        }),
        includers: BTreeMap::new(),
        includes: HashMap::new(),
    };
    for (source, headers, includes) in read {
        if is_objective_c(source) {
            continue;
        }
        for header in headers {
            _ = graph
                .includers
                .entry(crate::engine::relative(root, header))
                .or_default()
                .insert(crate::engine::relative(root, source));
        }
        if !includes.is_empty() {
            drop(graph.includes.insert(source.clone(), includes));
        }
    }
    graph
}

#[cfg(test)]
mod tests {
    use super::reads_as_cpp;

    #[test]
    fn headers_are_read_as_cpp_only_when_c_cannot_be() {
        for text in [
            "namespace demo {\n}\n",
            "#include <vector>\nint size(void);\n",
            "template <typename T> T twice(T v);\n",
            "struct Point {\npublic:\n  int x;\n};\n",
            "int size(const std::string &s);\n",
            "\u{feff}namespace demo {}\n",
            "#define ANY \"*/*\"\nnamespace demo {}\n",
            "#define BEGIN_CLASS_MAP(x)\nnamespace demo {}\n",
            "enum class Color { Red };\n",
            "struct Size {\n  explicit Size(int width);\n};\n",
            "#if defined(_MSC_VER)\nint a;\n#elif __cplusplus >= 201703L\n#include <string_view>\n#else\n#include <string>\n#endif\n",
            "#ifdef IMPORT\n#define API\n#else\nextern \"C\" int start(int argc);\n#endif\n",
            "struct Shape {\n  virtual ~Shape();\n};\n",
            "#ifdef __cplusplus\nextern \"C\" {\n#endif\nint size(void);\n#ifdef __cplusplus\n}\n#endif\nnamespace demo {}\n",
        ] {
            assert!(reads_as_cpp(text), "{text}");
        }
        for text in [
            "#include <stdint.h>\nint size(void);\n",
            "static const char *const kind = \"std::string\";\n",
            "\u{feff}#ifdef __cplusplus\nextern \"C\" {\n#endif\nint size(void);\n",
            "#ifdef __cplusplus\nextern \"C\" {\n#endif\nint size(void);\n",
            "#define ANY \"*/*\"\n#ifdef __cplusplus\nextern \"C\" {\n#endif\n/* a */\nint size(void);\n",
            "#if defined(c_plusplus) || defined(cplusplus)\nextern \"C\" {\n#endif\nint size(void);\n",
            "struct opts {\n  int explicit;\n  int virtual;\n  int namespace;\n};\n",
            "#error virtual memory is required\n#define nullptr ((void *)0)\nint size(void);\n",
            "/*\nclass of service, see std::string\n*/\nint size(void);\n",
            "#if defined(__cplusplus)\n#if __cplusplus > 201100L\nnamespace demo {\n#endif\n#endif\n",
            "#ifndef A_H\n#if defined(_WIN32)\nint a;\n#elif defined(__cplusplus)\n#include <thread>\n#endif\n#endif\n",
            "#if __STDC_VERSION__ >= 202311L\nconstexpr int one = 1;\nstatic int *const none = nullptr;\n#endif\n",
        ] {
            assert!(!reads_as_cpp(text), "{text}");
        }
    }
}

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, OnceLock, PoisonError};

use regex::Regex;

use super::Unusable;
use super::lint_cache::Linted;
use super::tidy_sources::{cleaned, compile, unescaped_argument};

pub(super) const DATABASE: &str = "compile_commands.json";

pub(super) const FLAGS: &str = "compile_flags.txt";

const NOT_COMMANDS: &str = "it is not a list of compile commands";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Flags {
    Listed,
    Alone,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub(super) enum Refusal {
    Unreadable(String),
    Unlisted,
    Gone(String),
}

impl Refusal {
    pub(super) fn read(stderr: &str) -> Option<Self> {
        static GONE: LazyLock<Regex> =
            LazyLock::new(|| compile(r#"LLVM ERROR: Cannot chdir into "([^\n]*)"!"#));
        static UNLISTED: LazyLock<Regex> =
            LazyLock::new(|| compile(r"(?m)^Skipping .+\. Compile command not found\.\r?$"));
        if stderr.contains("Error while trying to load a compilation database") {
            let detail = stderr
                .lines()
                .find_map(|line| line.strip_prefix("json-compilation-database: "))
                .unwrap_or(NOT_COMMANDS);
            return Some(Self::Unreadable(
                detail.trim().trim_end_matches('.').to_owned(),
            ));
        }
        if let Some(folder) = GONE.captures(stderr).and_then(|caught| caught.get(1)) {
            return Some(Self::Gone(folder.as_str().to_owned()));
        }
        UNLISTED.is_match(stderr).then_some(Self::Unlisted)
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unreadable(detail) => write!(f, "cannot be read ({detail})"),
            Self::Unlisted => write!(f, "has no command that fits"),
            Self::Gone(folder) => write!(f, "names the folder {folder}, which does not exist here"),
        }
    }
}

#[derive(Default)]
struct Refused {
    files: BTreeSet<String>,
    unchecked: BTreeSet<String>,
}

#[derive(Default)]
pub(super) struct Database {
    dir: Option<PathBuf>,
    unreadable: OnceLock<Refusal>,
    listed: OnceLock<Option<Listed>>,
    refused: Mutex<BTreeMap<Refusal, Refused>>,
}

impl Database {
    pub(super) fn new(dir: Option<PathBuf>) -> Self {
        let database = Self {
            dir,
            ..Self::default()
        };
        if let Some(dir) = &database.dir
            && !is_a_list(&dir.join(DATABASE))
        {
            let refusal = Refusal::Unreadable(NOT_COMMANDS.to_owned());
            drop(database.unreadable.set(refusal));
        }
        database
    }

    pub(super) fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    pub(super) fn lists(&self, root: &Path, rel: &str) -> bool {
        let Some(dir) = &self.dir else {
            return false;
        };
        let listed = self.listed.get_or_init(|| listed(&dir.join(DATABASE)));
        let Some(listed) = listed else {
            return true;
        };
        let path = root.join(rel);
        let target = std::fs::canonicalize(&path).ok();
        path.file_name()
            .and_then(|name| listed.get(name))
            .into_iter()
            .flatten()
            .any(|entry| {
                dunce::simplified(entry) == dunce::simplified(&path)
                    || (target.is_some() && std::fs::canonicalize(entry).ok() == target)
            })
    }

    pub(super) fn unreadable(&self) -> Option<Refusal> {
        self.unreadable.get().cloned()
    }

    pub(super) fn refuse(&self, rel: &str, refusal: Refusal, unchecked: bool) {
        if matches!(refusal, Refusal::Unreadable(_)) {
            drop(self.unreadable.set(refusal.clone()));
        }
        let mut all = self.refused.lock().unwrap_or_else(PoisonError::into_inner);
        let refused = all.entry(refusal).or_default();
        _ = refused.files.insert(rel.to_owned());
        if unchecked {
            _ = refused.unchecked.insert(rel.to_owned());
        }
        drop(all);
    }

    pub(super) fn report(self, root: &Path, tool: &'static str, linted: &mut Linted) {
        let Some(dir) = self.dir else {
            return;
        };
        let path = crate::engine::relative(root, &cleaned(&root.join(dir).join(DATABASE)));
        let refused = self
            .refused
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner);
        let mut kinds: Vec<(Refusal, Refused)> = Vec::new();
        for (refusal, next) in refused {
            match kinds.last_mut() {
                Some((kind, all))
                    if std::mem::discriminant(kind) == std::mem::discriminant(&refusal) =>
                {
                    all.files.extend(next.files);
                    all.unchecked.extend(next.unchecked);
                }
                _ => kinds.push((refusal, next)),
            }
        }
        for (refusal, all) in kinds {
            let files = crate::style::plural(all.files.len(), "file");
            let reason = format!("it {refusal}, so {files} had to be read without a command");
            let path = path.clone();
            let unchecked = all.unchecked.len();
            let fatal = unchecked > 0;
            let reason = if fatal {
                format!("{reason}, and {unchecked} of them could not be checked")
            } else {
                reason
            };
            linted.unusable.push(Unusable {
                tool,
                path,
                reason,
                fatal,
            });
        }
    }
}

fn read(database: &Path) -> Option<String> {
    let bytes = std::fs::read(database).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn first<T: serde::de::DeserializeOwned>(text: &str) -> Option<Vec<T>> {
    serde_json::Deserializer::from_str(text)
        .into_iter()
        .next()?
        .ok()
}

fn is_a_list(database: &Path) -> bool {
    read(database).is_some_and(|text| {
        first::<serde::de::IgnoredAny>(&text).is_some()
            || serde_yaml_ng::from_str::<Vec<BTreeMap<String, serde_yaml_ng::Value>>>(&text).is_ok()
    })
}

#[derive(serde::Deserialize)]
struct Entry {
    directory: PathBuf,
    file: PathBuf,
}

type Listed = HashMap<OsString, Vec<PathBuf>>;

fn listed(database: &Path) -> Option<Listed> {
    let text = read(database)?;
    let entries: Vec<Entry> = first(&text).or_else(|| serde_yaml_ng::from_str(&text).ok())?;
    let mut listed = Listed::new();
    for entry in entries {
        let path = cleaned(&entry.directory.join(&entry.file));
        if let Some(name) = path.file_name() {
            listed.entry(name.to_owned()).or_default().push(path);
        }
    }
    Some(listed)
}

fn is_passed_on(flag: &str, stderr: &str) -> bool {
    let escaped = flag
        .replace('\\', r"\\")
        .replace('"', "\\\"")
        .replace('$', "\\$");
    let quoted = format!("\"{escaped}\"");
    stderr
        .lines()
        .any(|line| line.contains("\"-cc1\"") && line.contains(&quoted))
}

pub(super) struct Given(String);

impl Given {
    pub(super) fn read(
        root: &Path,
        files: &[PathBuf],
        database: Option<&Path>,
        flags: &[String],
    ) -> Self {
        let folders: BTreeSet<&Path> = files
            .iter()
            .filter_map(|file| file.parent())
            .flat_map(|folder| {
                folder
                    .ancestors()
                    .take_while(|above| above.starts_with(root))
            })
            .chain(root.ancestors())
            .collect();
        let configs = folders
            .iter()
            .flat_map(|folder| [".clang-tidy", "_clang-tidy"].map(|name| folder.join(name)));
        let database = database.map(|dir| dir.join(DATABASE));
        let texts = configs
            .chain(database)
            .filter_map(|file| std::fs::read(file).ok())
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
        let own = std::iter::once(format!(" {}", flags.join(" ")));
        Self(texts.chain(own).collect::<Vec<String>>().join("\n"))
    }

    fn has(&self, flags: &[&str]) -> bool {
        flags.iter().any(|flag| self.0.contains(flag))
    }

    pub(super) fn reads_other_files(&self) -> bool {
        self.has(&["\"@", "'@", " @", "--config", "-ivfsoverlay", "-fmodules"])
    }

    pub(super) fn includes_headers(&self) -> bool {
        self.has(&["-include", "-imacros", "/FI", "-FI"])
    }

    pub(super) fn renames_folders(&self) -> bool {
        self.has(&["-compilation-dir"]) && !self.passes_folders()
    }

    pub(super) fn passes(&self, flag: &str, stderr: &str) -> bool {
        static STANDARD: LazyLock<Regex> = LazyLock::new(|| compile(r#"-Xclang["',\s]+-std="#));
        (!flag.starts_with("-std=") || STANDARD.is_match(&self.0)) && is_passed_on(flag, stderr)
    }

    pub(super) fn passes_folders(&self) -> bool {
        static PASSED: LazyLock<Regex> =
            LazyLock::new(|| compile(r#"-Xclang["',\s]+-f(?:file|debug)-compilation-dir="#));
        PASSED.is_match(&self.0)
    }
}

pub(super) fn flags_file(root: &Path) -> Vec<String> {
    std::fs::read_to_string(root.join(FLAGS)).map_or_default(|text| {
        text.lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
            .collect()
    })
}

pub(super) fn unknown_flags(printed: &str) -> impl Iterator<Item = String> {
    static UNKNOWN: LazyLock<Regex> = LazyLock::new(|| {
        compile(
            r"(?m)^error: (?:(?:unknown argument:?|unknown warning option|optimization flag|argument unused during compilation:) '([^'\n]+)'|invalid argument '(-std=[^'\n]+)' not allowed with)",
        )
    });
    UNKNOWN.captures_iter(printed).filter_map(|caught| {
        let flag = caught.get(1).or_else(|| caught.get(2))?;
        Some(flag.as_str().to_owned())
    })
}

pub(super) fn system_folders(stderr: &str) -> impl Iterator<Item = String> {
    static SYSTEM: LazyLock<Regex> = LazyLock::new(|| {
        compile(r#""-(?:[a-z-]*isystem|idirafter|iwithsysroot)" "((?:[^"\\]|\\.)*)""#)
    });
    SYSTEM
        .captures_iter(stderr)
        .filter_map(|caught| Some(unescaped_argument(caught.get(1)?.as_str())))
}

pub(super) struct Folders {
    root: PathBuf,
    run_in: Vec<PathBuf>,
    relative: BTreeSet<String>,
}

impl Folders {
    pub(super) fn read(root: &Path, stderr: &str) -> Self {
        static COMPILATION_DIR: LazyLock<Regex> =
            LazyLock::new(|| compile(r#""-fdebug-compilation-dir=((?:[^"\\]|\\.)*)""#));
        let mut run_in: Vec<PathBuf> = Vec::new();
        let mut relative = BTreeSet::new();
        for caught in COMPILATION_DIR.captures_iter(stderr) {
            let shown = unescaped_argument(caught.get(1).map_or("", |dir| dir.as_str()));
            let folder = PathBuf::from(&shown);
            if !folder.is_absolute() {
                _ = relative.insert(shown);
            } else if !run_in.contains(&folder) {
                run_in.push(folder);
            }
        }
        Self {
            root: root.to_path_buf(),
            run_in,
            relative,
        }
    }

    pub(super) fn renamed(&self, any: bool) -> impl Iterator<Item = String> {
        let whole = self.run_in.iter().filter(move |_| any);
        self.relative
            .iter()
            .cloned()
            .chain(whole.map(|folder| folder.to_string_lossy().into_owned()))
            .flat_map(|folder| {
                ["file", "debug"].map(|kind| format!("-f{kind}-compilation-dir={folder}"))
            })
    }

    pub(super) fn known(&self) -> &[PathBuf] {
        if self.relative.is_empty() {
            &self.run_in
        } else {
            &[]
        }
    }

    pub(super) fn each(&self, printed: &str) -> impl Iterator<Item = PathBuf> {
        self.run_in.iter().map(move |folder| folder.join(printed))
    }

    pub(super) fn find(&self, printed: &str) -> PathBuf {
        let path = self
            .run_in
            .iter()
            .map(|folder| folder.join(printed))
            .find(|path| path.is_file())
            .unwrap_or_else(|| self.root.join(printed));
        let short = cleaned(&path);
        let real = |path: &Path| std::fs::canonicalize(path).ok();
        if short == path || real(&short) == real(&path) {
            return self.inside(short);
        }
        self.inside(dunce::canonicalize(&path).unwrap_or(short))
    }

    fn inside(&self, path: PathBuf) -> PathBuf {
        let root = dunce::simplified(&self.root);
        if let Ok(rest) = dunce::simplified(&path).strip_prefix(root) {
            return self.root.join(rest);
        }
        let real = |path: &Path| dunce::canonicalize(path).ok();
        real(&path)
            .zip(real(root))
            .and_then(|(path, base)| Some(self.root.join(path.strip_prefix(base).ok()?)))
            .unwrap_or(path)
    }
}

#[cfg(test)]
mod tests {
    use super::{Folders, Refusal, unknown_flags};

    #[test]
    fn a_refused_database_is_told_from_other_output() {
        let read = |text: &str| Refusal::read(text);
        let load = "Error while trying to load a compilation database:\r\nCould not auto-detect\r\njson-compilation-database: Expected array.\r\nRunning without flags.\r\n";
        assert_eq!(
            read(load),
            Some(Refusal::Unreadable("Expected array".to_owned()))
        );
        assert_eq!(
            read("Skipping /a b/c.c. Compile command not found.\r\n"),
            Some(Refusal::Unlisted)
        );
        assert_eq!(
            read("LLVM ERROR: Cannot chdir into \"/gone/a \"b\"\"!\nStack dump:\n"),
            Some(Refusal::Gone("/gone/a \"b\"".to_owned()))
        );
        assert_eq!(read("Error while processing /a/c.c.\n"), None);
    }

    #[test]
    fn both_ways_to_name_an_unknown_flag_are_read() {
        let printed = "error: unknown argument: '-fa' [clang-diagnostic-error]\na.c:1:1: error: unknown argument: '-no'\nerror: unknown argument '-fb'; did you mean '-fc'? [clang-diagnostic-error]\n";
        assert_eq!(unknown_flags(printed).collect::<Vec<_>>(), ["-fa", "-fb"]);
        let errors = "error: unknown warning option '-Wa'; did you mean '-Wb'? [clang-diagnostic-unknown-warning-option]\nerror: optimization flag '-fc' is not supported [clang-diagnostic-ignored-optimization-argument]\nerror: invalid argument '-std=c++17' not allowed with 'C' [clang-diagnostic-error]\nerror: invalid argument '-fno-rtti' not allowed with '-fsanitize=vptr' [clang-diagnostic-error]\n";
        assert_eq!(
            unknown_flags(errors).collect::<Vec<_>>(),
            ["-Wa", "-fc", "-std=c++17"]
        );
    }

    #[test]
    fn printed_paths_are_looked_up_in_every_folder_a_command_ran_in() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        for folder in ["src", "build", "other build"] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        std::fs::write(root.join("src/a.c"), "").unwrap();
        std::fs::write(root.join("other build/made.c"), "").unwrap();
        let shown = |folder: &str| {
            let path = root.join(folder).to_string_lossy().replace('\\', r"\\");
            format!("\"-cc1\" \"-fdebug-compilation-dir={path}\" \"-x\" \"c\"\n")
        };
        let folders = Folders::read(&root, &(shown("build") + &shown("other build")));
        assert_eq!(folders.find("../src/a.c"), root.join("src/a.c"));
        assert_eq!(folders.find("made.c"), root.join("other build/made.c"));
        assert_eq!(folders.find("src/gone.c"), root.join("src/gone.c"));
        assert_eq!(folders.known().len(), 2);
    }
}

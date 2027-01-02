use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use rayon::prelude::*;

use super::tree::{Delta, is_exclude};
use crate::tools::Linter;
use crate::workspaces::Workspace;
use crate::workspaces::far::Users;
use crate::{oxlint, python, tools};

const LOCKFILES: [&str; 7] = [
    "package.json",
    "package-lock.json",
    "npm-shrinkwrap.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "bun.lock",
    "bun.lockb",
];

const CONFIG_FORMATS: [&str; 9] = [
    "json", "jsonc", "json5", "toml", "yaml", "yml", "xml", "cfg", "conf",
];

const SCRIPT_CONFIG_FORMATS: [&str; 7] = ["js", "cjs", "mjs", "ts", "cts", "mts", "json"];

const CROSS_FILE_SETTINGS: [&str; 8] = [
    "import",
    "typeAware",
    "type-aware",
    "type_aware",
    "typeCheck",
    "type_check",
    "jsPlugins",
    "js_plugins",
];

const LYCHEE_MANIFESTS: [&str; 3] = ["package.json", "pyproject.toml", "Cargo.toml"];

const MOST_ROUNDS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Language {
    Python,
    Script,
    Other(Linter),
}

fn language(path: &Path) -> Option<Language> {
    if let Some(linter) = tools::linter(path) {
        return Some(Language::Other(linter));
    }
    if python::is_python(path) {
        return Some(Language::Python);
    }
    oxlint::is_lintable(path).then_some(Language::Script)
}

const fn is_built_in(language: Language) -> bool {
    match language {
        Language::Python | Language::Script => true,
        Language::Other(linter) => is_compiled_in(linter),
    }
}

const fn answers_at_once(language: Language) -> bool {
    is_built_in(language)
        || matches!(
            language,
            Language::Other(
                Linter::Shellcheck
                    | Linter::Scripts
                    | Linter::Hadolint
                    | Linter::Mago
                    | Linter::Java
            )
        )
}

#[cfg(feature = "sql")]
const fn is_compiled_in(linter: Linter) -> bool {
    matches!(linter, Linter::Sqruff | Linter::Ktlint)
}

#[cfg(not(feature = "sql"))]
const fn is_compiled_in(linter: Linter) -> bool {
    matches!(linter, Linter::Ktlint)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Governs {
    Everything,
    Lints,
    Only(Language),
    Shell,
    Jvm,
}

impl Governs {
    fn holds(self, language: Language) -> bool {
        match self {
            Self::Everything | Self::Lints => true,
            Self::Only(only) => only == language,
            Self::Shell => matches!(
                language,
                Language::Other(Linter::Shellcheck | Linter::Scripts | Linter::Actionlint)
            ),
            Self::Jvm => matches!(language, Language::Other(Linter::Java | Linter::Ktlint)),
        }
    }
}

fn governs(path: &Path) -> Option<Governs> {
    let name = path.file_name()?.to_str()?;
    let other = |linter: Linter| Some(Governs::Only(Language::Other(linter)));
    let yaml = |stem: &str| {
        name.strip_prefix(stem)
            .is_some_and(|rest| matches!(rest, ".yml" | ".yaml"))
    };
    let xml = |stem: &str| {
        name.contains(stem) && path.extension().is_some_and(|extension| extension == "xml")
    };
    if super::is_rasp_config(name) {
        return Some(Governs::Everything);
    }
    match name {
        ".editorconfig" => return Some(Governs::Lints),
        "pyproject.toml" | "ruff.toml" | ".ruff.toml" | "setup.cfg" => {
            return Some(Governs::Only(Language::Python));
        }
        "package.json" | "turbo.json" | "turbo.jsonc" | ".eslintignore" => {
            return Some(Governs::Only(Language::Script));
        }
        "go.mod" | "go.sum" | "go.work" | "go.work.sum" => return other(Linter::Govet),
        "Cargo.toml"
        | "Cargo.lock"
        | "clippy.toml"
        | ".clippy.toml"
        | "rust-toolchain"
        | "rust-toolchain.toml" => return other(Linter::Clippy),
        "pubspec.yaml" | "pubspec.lock" | "analysis_options.yaml" => return other(Linter::Dart),
        ".shellcheckrc" | "shellcheckrc" => return Some(Governs::Shell),
        ".npmrc" | "pnpm-workspace.yaml" => return other(Linter::Scripts),
        "action.yml" | "action.yaml" => return other(Linter::Actionlint),
        "Gemfile" | "Gemfile.lock" | "gems.rb" | "gems.locked" | ".ruby-version"
        | ".tool-versions" | "mise.toml" | ".mise.toml" => return other(Linter::Rubocop),
        "config.yml" if path.ends_with(".config/rubocop/config.yml") => {
            return other(Linter::Rubocop);
        }
        "config.toml" | "config" if path.parent().is_some_and(|dir| dir.ends_with(".cargo")) => {
            return other(Linter::Clippy);
        }
        "composer.json" => return other(Linter::Mago),
        ".swift-format" | ".swift-format-ignore" => return other(Linter::Swiftlint),
        ".clang-tidy" | "compile_commands.json" | "compile_flags.txt" | "CMakeLists.txt" => {
            return other(Linter::ClangTidy);
        }
        "pom.xml"
        | "build.gradle"
        | "build.gradle.kts"
        | "settings.gradle"
        | "settings.gradle.kts" => return Some(Governs::Jvm),
        ".tflint.hcl" | ".tflint.json" | ".terraform.lock.hcl" => return other(Linter::Tflint),
        "lychee.toml" | ".lycheeignore" => return other(Linter::Lychee),
        #[cfg(feature = "sql")]
        ".sqruff" | ".sqlfluff" | ".sqlfluffignore" | ".sqruffignore" => {
            return other(Linter::Sqruff);
        }
        _ => {}
    }
    if name.starts_with(".oxlintrc")
        || name.starts_with(".eslintrc")
        || name.starts_with("oxlint.config.")
        || (path
            .extension()
            .is_some_and(|extension| extension == "json")
            && (name.starts_with("tsconfig") || name.starts_with("jsconfig")))
    {
        return Some(Governs::Only(Language::Script));
    }
    if name.starts_with(".rubocop")
        || matches!(name, ".standard.yml" | ".standard_todo.yml")
        || name.ends_with(".gemspec")
    {
        return other(Linter::Rubocop);
    }
    if name.starts_with("mago.") {
        return other(Linter::Mago);
    }
    if yaml(".hadolint") {
        return other(Linter::Hadolint);
    }
    if yaml("actionlint") {
        return other(Linter::Actionlint);
    }
    if yaml(".swiftlint") {
        return other(Linter::Swiftlint);
    }
    if name.starts_with("buf.") {
        return other(Linter::Buf);
    }
    (xml("checkstyle") || xml("pmd") || xml("ruleset") || xml("suppressions"))
        .then_some(Governs::Only(Language::Other(Linter::Java)))
}

pub(super) fn is_config(path: &Path) -> bool {
    governs(path).is_some()
}

fn extension_in(path: &Path, list: &[&str]) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| list.contains(&extension))
}

fn is_gradle(path: &Path) -> bool {
    let name = path.file_name().and_then(|name| name.to_str());
    name.is_some_and(|name| name.ends_with(".gradle") || name.ends_with(".gradle.kts"))
}

fn may_be_included(path: &Path) -> bool {
    extension_in(path, &CONFIG_FORMATS) || extension_in(path, &SCRIPT_CONFIG_FORMATS)
}

fn names(path: &Path) -> Vec<String> {
    let mut names = Vec::new();
    names.extend(
        path.file_name()
            .map(|name| name.to_string_lossy().into_owned()),
    );
    if extension_in(path, &SCRIPT_CONFIG_FORMATS) {
        names.extend(
            path.file_stem()
                .map(|name| name.to_string_lossy().into_owned()),
        );
    }
    names
}

fn mentioning<'a>(files: &[&'a PathBuf], names: &[String]) -> Vec<&'a PathBuf> {
    if names.is_empty() {
        return Vec::new();
    }
    let Ok(search) = aho_corasick::AhoCorasick::new(names) else {
        return files.to_vec();
    };
    files
        .par_iter()
        .copied()
        .filter(|file| rasp_write::read(file).is_ok_and(|bytes| search.is_match(&bytes)))
        .collect()
}

fn import_names(path: &Path) -> Vec<String> {
    let of = |path: &Path| Some(path.file_stem()?.to_string_lossy().into_owned());
    let ended = |name: &str| ["'", "\"", "`", ".", "/index"].map(|end| format!("/{name}{end}"));
    let Some(stem) = of(path) else {
        return Vec::new();
    };
    let stem = stem.strip_suffix(".d").unwrap_or(&stem);
    let folder = path.parent().filter(|_| stem == "index").and_then(of);
    let mut names = ended(stem).to_vec();
    names.extend(folder.iter().flat_map(|folder| ended(folder)));
    names
}

fn mentioning_in_turn(files: &[&PathBuf], start: &BTreeSet<PathBuf>) -> BTreeSet<PathBuf> {
    in_turn(files, start, names)
}

fn in_turn(
    files: &[&PathBuf],
    start: &BTreeSet<PathBuf>,
    names_of: impl Fn(&Path) -> Vec<String>,
) -> BTreeSet<PathBuf> {
    let mut found: BTreeSet<PathBuf> = BTreeSet::new();
    let mut names: Vec<String> = start.iter().flat_map(|path| names_of(path)).collect();
    for _ in 0..MOST_ROUNDS {
        let left: Vec<&PathBuf> = files
            .iter()
            .copied()
            .filter(|file| !found.contains(*file))
            .collect();
        let new = mentioning(&left, &names);
        if new.is_empty() {
            return found;
        }
        names = new.iter().flat_map(|path| names_of(path)).collect();
        found.extend(new.into_iter().cloned());
    }
    files.iter().copied().cloned().collect()
}

fn sourced_names(script: &Path) -> String {
    let text = rasp_write::read(script).unwrap_or_default();
    String::from_utf8_lossy(&text)
        .lines()
        .filter(|line| line.contains("source") || line.contains(". "))
        .flat_map(|line| [line, "\n"])
        .collect()
}

pub(super) fn with_sourced<'a>(
    chosen: BTreeSet<PathBuf>,
    files: impl Iterator<Item = &'a PathBuf>,
) -> BTreeSet<PathBuf> {
    let is_shell = |file: &Path| language(file) == Some(Language::Other(Linter::Shellcheck));
    let mut left: Vec<PathBuf> = chosen
        .iter()
        .filter(|file| is_shell(file))
        .cloned()
        .collect();
    if left.is_empty() {
        return chosen;
    }
    let scripts: Vec<(&PathBuf, String)> = files
        .filter(|file| is_shell(file))
        .filter_map(|file| Some((file, file.file_name()?.to_str()?.to_owned())))
        .collect();
    let mut all = chosen;
    while let Some(script) = left.pop() {
        let names = sourced_names(&script);
        for (file, name) in &scripts {
            if names.contains(name.as_str()) && all.insert((*file).clone()) {
                left.push((*file).clone());
            }
        }
    }
    all
}

fn reach(root: &Path, config: &Path) -> PathBuf {
    let Some(folder) = config.parent() else {
        return root.to_path_buf();
    };
    let Ok(inside) = folder.strip_prefix(root) else {
        return root.to_path_buf();
    };
    let shared = inside.components().any(|part| {
        let part = part.as_os_str();
        part.as_encoded_bytes().starts_with(b".") || part == "config"
    });
    if shared {
        root.to_path_buf()
    } else {
        folder.to_path_buf()
    }
}

const fn manifest_of(language: Language) -> &'static [&'static str] {
    match language {
        Language::Python => &["pyproject.toml", "ruff.toml", ".ruff.toml", "setup.cfg"],
        Language::Other(Linter::Clippy) => &["Cargo.toml"],
        Language::Other(Linter::Govet) => &["go.work", "go.mod"],
        Language::Other(Linter::Dart) => &["pubspec.yaml"],
        _ => &[],
    }
}

fn unit(root: &Path, language: Language, path: &Path) -> PathBuf {
    let manifests = manifest_of(language);
    path.ancestors()
        .skip(1)
        .take_while(|folder| folder.starts_with(root))
        .filter(|folder| manifests.iter().any(|name| folder.join(name).is_file()))
        .last()
        .unwrap_or(root)
        .to_path_buf()
}

pub(super) fn makes_a_lockfile(files: &BTreeSet<PathBuf>) -> bool {
    files
        .iter()
        .filter(|file| language(file) == Some(Language::Other(Linter::Clippy)))
        .any(|file| {
            !file
                .ancestors()
                .skip(1)
                .any(|folder| folder.join("Cargo.lock").is_file())
        })
}

pub(super) fn with_lockfiles(
    files: &BTreeSet<PathBuf>,
    changed: &Delta,
    is_watched: impl Fn(&Path) -> bool,
) -> BTreeSet<PathBuf> {
    let is_lock = |path: &&PathBuf| {
        path.file_name()
            .is_some_and(|name| LOCKFILES.iter().any(|lock| name == *lock))
    };
    let folders: BTreeSet<&Path> = files
        .iter()
        .chain(&changed.removed)
        .filter(is_lock)
        .filter_map(|path| path.parent())
        .collect();
    let siblings = folders
        .into_iter()
        .flat_map(|folder| LOCKFILES.iter().map(move |lock| folder.join(lock)))
        .filter(|path| is_watched(path) && path.is_file());
    files.iter().cloned().chain(siblings).collect()
}

pub(super) fn is_script(path: &Path) -> bool {
    language(path) == Some(Language::Script)
}

pub(super) fn is_linted(path: &Path) -> bool {
    language(path).is_some()
}

pub(super) fn is_made_by_a_linter(path: &Path) -> bool {
    path.file_name().is_some_and(|name| name == "Cargo.lock")
}

pub(super) fn is_fixed_at_once(file: &Path) -> bool {
    language(file).is_some_and(is_built_in)
}

pub(super) fn fixed_later(files: &BTreeSet<PathBuf>) -> BTreeSet<PathBuf> {
    files
        .iter()
        .filter(|file| language(file).is_some_and(|language| !is_built_in(language)))
        .cloned()
        .collect()
}

pub(super) fn linted_at_once(files: &BTreeSet<PathBuf>) -> BTreeSet<PathBuf> {
    files
        .iter()
        .filter(|file| language(file).is_some_and(answers_at_once))
        .cloned()
        .collect()
}

pub(super) fn linted_later(files: &BTreeSet<PathBuf>) -> BTreeSet<PathBuf> {
    files
        .iter()
        .filter(|file| language(file).is_some_and(|language| !answers_at_once(language)))
        .cloned()
        .collect()
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Dependents {
    pub(super) check: BTreeSet<PathBuf>,
    pub(super) lint: BTreeSet<PathBuf>,
    pub(super) also: BTreeSet<PathBuf>,
}

struct Search<'a> {
    root: &'a Path,
    files: &'a [PathBuf],
    languages: Vec<(&'a PathBuf, Language)>,
    found: Dependents,
}

pub(super) fn dependents(root: &Path, files: &[PathBuf], delta: &Delta) -> Dependents {
    let languages = files
        .par_iter()
        .filter_map(|file| language(file).map(|language| (file, language)))
        .collect();
    let mut search = Search {
        root,
        files,
        languages,
        found: Dependents::default(),
    };
    for config in search.configs(delta) {
        search.follow_config(&config);
    }
    search.follow_lists(delta);
    search.follow_sources(delta);
    #[cfg(feature = "sql")]
    search.follow_sql(delta);
    search.follow_links(delta);
    search.cover_manifests();
    search.found
}

impl Search<'_> {
    fn add(&mut self, wanted: impl Fn(&Path, Language) -> bool) {
        for (file, language) in &self.languages {
            if wanted(file, *language) {
                _ = self.found.lint.insert((*file).clone());
            }
        }
    }

    fn of(&self, linter: Linter) -> Vec<&PathBuf> {
        self.languages
            .iter()
            .filter(|(_, language)| *language == Language::Other(linter))
            .map(|(file, _)| *file)
            .collect()
    }

    fn configs(&self, delta: &Delta) -> BTreeSet<PathBuf> {
        let mut found: BTreeSet<PathBuf> = delta
            .every()
            .filter(|path| is_config(path))
            .cloned()
            .collect();
        let included: BTreeSet<PathBuf> = delta
            .every()
            .filter(|path| !is_config(path) && may_be_included(path))
            .cloned()
            .collect();
        found.extend(self.jvm_configs(delta));
        if included.is_empty() {
            return found;
        }
        let named_json: BTreeSet<PathBuf> = included
            .iter()
            .filter(|path| extension_in(path, &CONFIG_FORMATS))
            .cloned()
            .collect();
        let known: Vec<&PathBuf> = self
            .files
            .iter()
            .filter(|file| is_config(file) && file.file_name().is_some_and(|n| n != "package.json"))
            .collect();
        let of_oxlint: Vec<&PathBuf> = self
            .files
            .iter()
            .filter(|file| file.to_string_lossy().contains("oxlint"))
            .collect();
        for (files, start) in [(known, named_json), (of_oxlint, included)] {
            found.extend(mentioning_in_turn(&files, &start));
        }
        found
    }

    fn jvm_configs(&self, delta: &Delta) -> BTreeSet<PathBuf> {
        let is_jvm = |(_, language): &(&PathBuf, Language)| Governs::Jvm.holds(*language);
        if !self.languages.iter().any(is_jvm) {
            return BTreeSet::new();
        }
        let start: BTreeSet<PathBuf> = delta
            .every()
            .filter(|path| !is_config(path) && (is_gradle(path) || language(path).is_none()))
            .cloned()
            .collect();
        if start.is_empty() {
            return start;
        }
        let of_java = Governs::Only(Language::Other(Linter::Java));
        let is_known = |file: &&PathBuf| {
            is_gradle(file) || governs(file).is_some_and(|it| it == Governs::Jvm || it == of_java)
        };
        let known: Vec<&PathBuf> = self.files.iter().filter(is_known).collect();
        in_turn(&known, &start, |path| {
            let name = path.file_name().map(|name| name.to_string_lossy());
            let name = name.unwrap_or_default().into_owned();
            let plugin = name.strip_suffix(".kts").unwrap_or(&name);
            let plugin = plugin.strip_suffix(".gradle").map(str::to_owned);
            plugin.into_iter().chain([name]).collect()
        })
    }

    fn follow_config(&mut self, config: &Path) {
        let Some(governs) = governs(config) else {
            return;
        };
        let reach = reach(self.root, config);
        if governs == Governs::Everything {
            let inside = self.files.iter().filter(|file| file.starts_with(&reach));
            self.found.check.extend(inside.cloned());
        }
        let folder = match governs {
            Governs::Only(language) => {
                let whole = unit(self.root, language, config);
                if language == Language::Other(Linter::Actionlint) {
                    self.root.to_path_buf()
                } else if manifest_of(language).is_empty() || !reach.starts_with(&whole) {
                    reach
                } else {
                    whole
                }
            }
            _ => reach,
        };
        self.add(|file, language| governs.holds(language) && file.starts_with(&folder));
        if config.parent() == Some(self.root)
            && config
                .file_name()
                .is_some_and(|name| LYCHEE_MANIFESTS.iter().any(|manifest| name == *manifest))
        {
            self.add(|_, language| language == Language::Other(Linter::Lychee));
        }
    }

    fn follow_lists(&mut self, delta: &Delta) {
        let names_files = |path: &PathBuf| {
            let name = path.file_name().unwrap_or_default();
            crate::keep::speaks_of_others(name.as_encoded_bytes())
        };
        if delta.every().any(names_files) {
            self.found.check.extend(self.files.iter().cloned());
            self.add(|_, _| true);
        }
    }

    fn follow_sources(&mut self, delta: &Delta) {
        let shape_changed = |path: &PathBuf| delta.may_have_come_or_gone(path);
        let mut units: BTreeSet<(PathBuf, usize)> = BTreeSet::new();
        let mut scripts = Vec::new();
        let whole = [
            Language::Python,
            Language::Other(Linter::Clippy),
            Language::Other(Linter::Govet),
            Language::Other(Linter::Dart),
            Language::Other(Linter::Buf),
            Language::Other(Linter::Tflint),
            Language::Other(Linter::Actionlint),
        ];
        let mut included = [
            (Linter::Shellcheck, BTreeSet::new()),
            (Linter::ClangTidy, BTreeSet::new()),
        ];
        for path in delta.every() {
            let Some(language) = language(path) else {
                continue;
            };
            if language == Language::Script {
                scripts.push(path.clone());
            }
            if let Some(at) = whole.iter().position(|known| *known == language)
                && (language != Language::Python || shape_changed(path))
            {
                _ = units.insert((unit(self.root, language, path), at));
            }
            for (linter, changed) in &mut included {
                if language == Language::Other(*linter) {
                    _ = changed.insert(path.clone());
                }
            }
        }
        for (at, language) in whole.iter().enumerate() {
            let found = self.units_that_read(*language, delta).into_iter();
            units.extend(found.map(|unit| (unit, at)));
        }
        self.follow_manifests(&mut units, &whole);
        for (folder, at) in units {
            if let Some(wanted) = whole.get(at) {
                self.add(|file, language| language == *wanted && file.starts_with(&folder));
            }
        }
        for (linter, changed) in included {
            if !changed.is_empty() {
                let found = mentioning_in_turn(&self.of(linter), &changed);
                self.found.lint.extend(found);
            }
        }
        if !scripts.is_empty() && self.looks_across_files() {
            self.follow_scripts(&scripts);
        }
    }

    fn units_that_read(&self, reader: Language, delta: &Delta) -> Vec<PathBuf> {
        let is_assembly = |path: &Path| extension_in(path, &["s", "S"]);
        let mut found = Vec::new();
        if !matches!(reader, Language::Other(Linter::Govet | Linter::Clippy)) {
            return found;
        }
        for path in delta.every() {
            if language(path) == Some(reader) {
                continue;
            }
            let folder = unit(self.root, reader, path);
            let own = self
                .languages
                .iter()
                .filter(|(_, language)| *language == reader);
            let own = own.filter(|(file, _)| file.starts_with(&folder));
            let own: Vec<&PathBuf> = own.map(|(file, _)| *file).collect();
            let reads = match reader {
                Language::Other(Linter::Govet) => !own.is_empty() && is_assembly(path),
                Language::Other(Linter::Clippy) => {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    !mentioning(&own, &[format!("{name}\"")]).is_empty()
                }
                _ => false,
            };
            if reads {
                found.push(folder);
            }
        }
        found
    }

    #[cfg(feature = "sql")]
    fn follow_sql(&mut self, delta: &Delta) {
        let sql = Language::Other(Linter::Sqruff);
        if delta
            .every()
            .any(|path| tools::may_choose_sql_dialect(path))
        {
            self.add(|_, language| language == sql);
            return;
        }
        let around: BTreeSet<&Path> = delta
            .every()
            .filter(|path| language(path) == Some(sql))
            .filter_map(|path| path.parent()?.parent())
            .collect();
        self.add(|file, language| {
            language == sql && around.iter().any(|folder| file.starts_with(folder))
        });
    }

    fn follow_manifests(&self, units: &mut BTreeSet<(PathBuf, usize)>, whole: &[Language]) {
        for (at, language) in whole.iter().enumerate() {
            let is_module = matches!(
                language,
                Language::Other(Linter::Clippy | Linter::Govet | Linter::Dart)
            );
            let mut left: Vec<PathBuf> = units
                .iter()
                .filter(|(_, known)| is_module && *known == at)
                .map(|(folder, _)| folder.clone())
                .collect();
            if left.is_empty() {
                continue;
            }
            let manifests: Vec<(PathBuf, String)> = self
                .files
                .iter()
                .filter(|file| {
                    file.file_name().is_some_and(|name| {
                        manifest_of(*language).iter().any(|known| name == *known)
                    })
                })
                .filter_map(|file| {
                    let text = rasp_write::read_to_string(file).ok()?;
                    Some((unit(self.root, *language, file), text))
                })
                .collect();
            while let Some(folder) = left.pop() {
                let Some(name) = folder.file_name().map(|name| name.to_string_lossy()) else {
                    continue;
                };
                for (user, text) in &manifests {
                    if text.contains(&format!("/{name}")) && units.insert((user.clone(), at)) {
                        left.push(user.clone());
                    }
                }
            }
        }
    }

    fn looks_across_files(&self) -> bool {
        let configs: Vec<&PathBuf> = self
            .files
            .iter()
            .filter(|file| {
                file.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.contains("oxlint"))
                    || crate::lint_javascript::read(file).is_some()
            })
            .collect();
        let settings: Vec<String> = CROSS_FILE_SETTINGS
            .iter()
            .chain(&["extends"])
            .map(|setting| (*setting).to_owned())
            .collect();
        !mentioning(&configs, &settings).is_empty()
    }

    fn follow_scripts(&mut self, scripts: &[PathBuf]) {
        let everything = || vec![self.root.to_path_buf()];
        let mut folders = affected_packages(self.root, scripts).unwrap_or_else(everything);
        let elsewhere: Vec<&PathBuf> = self
            .files
            .iter()
            .filter(|file| is_script(file))
            .filter(|file| !folders.iter().any(|folder| file.starts_with(folder)))
            .collect();
        let changed: BTreeSet<PathBuf> = scripts.iter().cloned().collect();
        let importing: Vec<PathBuf> = in_turn(&elsewhere, &changed, import_names)
            .into_iter()
            .collect();
        if !importing.is_empty() {
            folders.extend(affected_packages(self.root, &importing).unwrap_or_else(everything));
        }
        self.add(|file, language| {
            language == Language::Script && folders.iter().any(|folder| file.starts_with(folder))
        });
    }

    fn follow_links(&mut self, delta: &Delta) {
        let pages = self.of(Linter::Lychee);
        if pages.is_empty() {
            return;
        }
        let mut names = Vec::new();
        for path in delta.every().filter(|path| !is_exclude(path)) {
            let is_page = language(path) == Some(Language::Other(Linter::Lychee));
            let may_be_new = delta.may_have_come_or_gone(path);
            if !may_be_new && !is_page {
                continue;
            }
            names.extend(path.file_name().map(|n| n.to_string_lossy().into_owned()));
            if may_be_new {
                names.extend(
                    path.ancestors()
                        .skip(1)
                        .take_while(|folder| *folder != self.root)
                        .filter_map(|folder| folder.file_name())
                        .map(|name| name.to_string_lossy().into_owned()),
                );
            }
        }
        names.sort_unstable();
        names.dedup();
        let linking: Vec<PathBuf> = mentioning(&pages, &names).into_iter().cloned().collect();
        self.found.lint.extend(linking);
    }

    fn cover_manifests(&mut self) {
        if self
            .found
            .lint
            .iter()
            .any(|file| file.extension().is_some_and(|extension| extension == "rs"))
        {
            let manifests = self.files.iter().filter(|file| {
                file.file_name()
                    .is_some_and(|name| name == "Cargo.toml" || name == "Cargo.lock")
            });
            self.found.also.extend(manifests.cloned());
        }
    }
}

fn affected_packages(root: &Path, changed: &[PathBuf]) -> Option<Vec<PathBuf>> {
    let workspace = Workspace::load(root).ok()?;
    let real = crate::canonical::Canonical::default()
        .path(&workspace.root)
        .ok()?;
    let far = Users::of(&workspace);
    let mut direct = BTreeSet::new();
    for path in changed {
        let owner = workspace.owner_of(&crate::engine::relative(&real, path));
        let mut touched = far.of_file(path, owner);
        touched.extend(owner);
        if touched.is_empty() {
            return None;
        }
        direct.extend(touched);
    }
    let packages: Vec<PathBuf> = workspace
        .with_dependents(&direct)
        .into_iter()
        .filter_map(|at| workspace.packages.get(at))
        .map(|package| {
            if package.path == "." {
                real.clone()
            } else {
                real.join(&package.path)
            }
        })
        .collect();
    (!packages.is_empty()).then_some(packages)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Project {
        _dir: tempfile::TempDir,
        root: PathBuf,
        files: Vec<PathBuf>,
    }

    fn project(files: &[(&str, &str)]) -> Project {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let files = files
            .iter()
            .map(|(name, text)| {
                let path = root.join(name);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(&path, text).unwrap();
                path
            })
            .collect();
        Project {
            _dir: dir,
            root,
            files,
        }
    }

    impl Project {
        fn after(&self, changed: &[&str], removed: &[&str]) -> Dependents {
            let paths = |names: &[&str]| names.iter().map(|name| self.root.join(name)).collect();
            let delta = Delta {
                changed: paths(changed),
                created: BTreeSet::new(),
                removed: paths(removed),
                ..Delta::default()
            };
            dependents(&self.root, &self.files, &delta)
        }

        fn shown(&self, files: &BTreeSet<PathBuf>) -> Vec<String> {
            files
                .iter()
                .map(|file| crate::engine::relative(&self.root, file))
                .collect()
        }

        fn lint(&self, changed: &[&str], removed: &[&str]) -> Vec<String> {
            self.shown(&self.after(changed, removed).lint)
        }
    }

    #[test]
    fn a_file_that_a_jvm_config_names_reaches_what_it_governs() {
        let project = project(&[
            ("checkstyle.xml", "<property value=\"etc/h.txt\"/>"),
            ("build.gradle", "plugins { id 'own-java' }\n"),
            (
                "buildSrc/own-java.gradle",
                "apply from: 'gradle/lint.gradle'\n",
            ),
            ("gradle/lint.gradle", "checkstyle {}\n"),
            ("etc/h.txt", "// a\n"),
            ("etc/other.txt", "// a\n"),
            ("app/A.java", ""),
            ("app/a.kt", ""),
        ]);
        assert_eq!(project.lint(&["etc/h.txt"], &[]), ["app/A.java"]);
        assert_eq!(project.lint(&[], &["etc/h.txt"]), ["app/A.java"]);
        assert_eq!(project.lint(&["etc/other.txt"], &[]), Vec::<String>::new());
        for script in ["gradle/lint.gradle", "buildSrc/own-java.gradle"] {
            assert_eq!(project.lint(&[script], &[]), ["app/A.java", "app/a.kt"]);
        }
    }

    #[test]
    fn a_manifest_that_may_hold_lychee_settings_reaches_the_links() {
        let project = project(&[
            ("package.json", "{}"),
            ("web/package.json", "{}"),
            ("pyproject.toml", ""),
            ("Cargo.toml", ""),
            ("docs/a.md", ""),
            ("web/a.js", ""),
        ]);
        assert_eq!(
            project.lint(&["package.json"], &[]),
            ["docs/a.md", "web/a.js"]
        );
        assert_eq!(project.lint(&["web/package.json"], &[]), ["web/a.js"]);
        for manifest in ["pyproject.toml", "Cargo.toml"] {
            assert_eq!(project.lint(&[manifest], &[]), ["docs/a.md"]);
            assert_eq!(project.lint(&[], &[manifest]), ["docs/a.md"]);
        }
    }

    #[test]
    fn a_build_file_reaches_java_and_kotlin() {
        let project = project(&[
            ("app/build.gradle.kts", ""),
            ("app/A.java", ""),
            ("app/a.kt", ""),
            ("app/a.sh", ""),
            ("b.kt", ""),
        ]);
        let found = project.lint(&["app/build.gradle.kts"], &[]);
        assert_eq!(found, ["app/A.java", "app/a.kt", "app/build.gradle.kts"]);
        let files = project.files.iter().cloned().collect();
        let shown = |files| project.shown(&files);
        let kotlin = ["app/a.kt", "app/build.gradle.kts", "b.kt"];
        assert_eq!(shown(fixed_later(&files)), ["app/A.java", "app/a.sh"]);
        assert_eq!(shown(linted_later(&files)), Vec::<String>::new());
        assert!(
            kotlin
                .iter()
                .all(|name| is_fixed_at_once(&project.root.join(name)))
        );
    }

    #[test]
    #[cfg(feature = "js")]
    fn a_turbo_json_reaches_the_scripts_below_it() {
        let project = project(&[
            ("turbo.json", "{}"),
            ("a.js", ""),
            ("a.py", ""),
            ("apps/till/turbo.jsonc", "{}"),
            ("apps/till/b.ts", ""),
        ]);
        assert_eq!(
            project.lint(&["turbo.json"], &[]),
            ["a.js", "apps/till/b.ts"]
        );
        assert_eq!(
            project.lint(&["apps/till/turbo.jsonc"], &[]),
            ["apps/till/b.ts"]
        );
    }

    #[test]
    #[cfg(feature = "python")]
    fn a_nested_config_reaches_only_its_own_folder_and_language() {
        let project = project(&[
            ("api/ruff.toml", ""),
            ("api/a.py", ""),
            ("api/a.js", ""),
            ("web/b.py", ""),
        ]);
        assert_eq!(project.lint(&["api/ruff.toml"], &[]), ["api/a.py"]);
        assert_eq!(project.lint(&["api/a.py"], &[]), [""; 0]);
    }

    #[test]
    #[cfg(feature = "js")]
    fn the_settings_that_name_the_shell_of_packages_are_followed() {
        let scripts = r#"{"scripts":{"a":"ls $x"}}"#;
        let project = project(&[("web/package.json", scripts), ("web/a.md", "")]);
        for name in [".npmrc", "pnpm-workspace.yaml"] {
            assert_eq!(project.lint(&[name], &[]), ["web/package.json"], "{name}");
        }
    }

    #[test]
    fn a_file_that_the_compiler_reads_lints_its_crate_or_module() {
        let project = project(&[
            ("go/go.mod", "module a\n"),
            ("go/a.go", "package a\n"),
            ("go/a_amd64.s", ""),
            ("rust/Cargo.toml", "[package]\n"),
            (
                "rust/src/lib.rs",
                "const A: &str = include_str!(\"a.txt\");\n",
            ),
            ("rust/src/a.txt", ""),
            ("rust/src/b.txt", ""),
        ]);
        assert_eq!(project.lint(&["go/a_amd64.s"], &[]), ["go/a.go"]);
        let linted = project.lint(&["rust/src/a.txt"], &[]);
        assert!(linted.contains(&"rust/src/lib.rs".to_owned()), "{linted:?}");
        assert_eq!(project.lint(&["rust/src/b.txt"], &[]), [""; 0]);
    }

    #[test]
    fn every_config_of_tflint_is_followed() {
        let project = project(&[
            ("infra/main.tf", ""),
            ("infra/a.md", ""),
            ("other/main.tf", ""),
        ]);
        for name in [".tflint.hcl", ".tflint.json"] {
            let config = format!("infra/{name}");
            let linted = project.lint(&[&config], &[]);
            assert!(linted.contains(&"infra/main.tf".to_owned()), "{linted:?}");
            assert!(!linted.contains(&"infra/a.md".to_owned()), "{linted:?}");
        }
    }

    #[test]
    #[cfg(feature = "python")]
    fn a_file_that_a_config_extends_is_a_config() {
        let project = project(&[
            (
                "pyproject.toml",
                "[tool.ruff]\nextend = \"lint/base.toml\"\n",
            ),
            ("lint/base.toml", ""),
            ("lint/other.toml", ""),
            ("a.py", ""),
        ]);
        assert_eq!(project.lint(&["lint/base.toml"], &[]), ["a.py"]);
        assert_eq!(project.lint(&["lint/other.toml"], &[]), [""; 0]);
    }

    #[test]
    #[cfg(feature = "python")]
    fn rasp_toml_checks_every_file_again() {
        let project = project(&[("rasp.toml", ""), ("a.txt", ""), ("b/c.py", "")]);
        let found = project.after(&["rasp.toml"], &[]);
        assert_eq!(
            project.shown(&found.check),
            ["a.txt", "b/c.py", "rasp.toml"]
        );
        assert_eq!(project.shown(&found.lint), ["b/c.py"]);
    }

    #[test]
    #[cfg(feature = "js")]
    fn a_changed_module_checks_the_packages_that_use_it() {
        let project = project(&[
            ("package.json", r#"{"name":"r","workspaces":["p/*"]}"#),
            (".oxlintrc.json", r#"{"plugins":["import"]}"#),
            ("p/a/package.json", r#"{"name":"a"}"#),
            ("p/a/a.ts", ""),
            (
                "p/b/package.json",
                r#"{"name":"b","dependencies":{"a":"*"}}"#,
            ),
            ("p/b/b.ts", ""),
            ("p/c/package.json", r#"{"name":"c"}"#),
            ("p/c/c.ts", ""),
        ]);
        assert_eq!(project.lint(&["p/a/a.ts"], &[]), ["p/a/a.ts", "p/b/b.ts"]);
        assert_eq!(project.lint(&["p/c/c.ts"], &[]), ["p/c/c.ts"]);
    }

    #[test]
    #[cfg(feature = "js")]
    fn a_plugin_in_rasp_toml_checks_the_packages_that_use_a_module() {
        let project = project(&[
            ("package.json", r#"{"name":"r","workspaces":["p/*"]}"#),
            ("rasp.toml", "[lint.javascript]\nplugins = [\"import\"]\n"),
            ("p/a/package.json", r#"{"name":"a"}"#),
            ("p/a/a.ts", ""),
            (
                "p/b/package.json",
                r#"{"name":"b","dependencies":{"a":"*"}}"#,
            ),
            ("p/b/b.ts", ""),
        ]);
        assert_eq!(project.lint(&["p/a/a.ts"], &[]), ["p/a/a.ts", "p/b/b.ts"]);
    }

    #[test]
    #[cfg(feature = "js")]
    fn every_spelling_of_a_setting_that_reads_types_follows_the_modules() {
        for (config, text) in [
            (".oxlintrc.json", r#"{"options":{"typeAware":true}}"#),
            (".oxlintrc.json", r#"{"options":{"typeCheck":true}}"#),
            (".oxlintrc.json", r#"{"jsPlugins":["./own.js"]}"#),
            ("rasp.toml", "[lint.javascript]\ntype_aware = true\n"),
            ("rasp.toml", "[lint.javascript]\ntype_check = true\n"),
            (
                "rasp.toml",
                "[lint.javascript]\njs_plugins = [\"./own.js\"]\n",
            ),
        ] {
            let project = project(&[(config, text), ("a.ts", ""), ("b.ts", "")]);
            assert_eq!(project.lint(&["a.ts"], &[]), ["a.ts", "b.ts"], "{text}");
        }
        let project = project(&[("rasp.toml", ""), ("a.ts", ""), ("b.ts", "")]);
        assert_eq!(project.lint(&["a.ts"], &[]), [""; 0]);
    }

    #[test]
    #[cfg(feature = "js")]
    fn a_module_that_another_package_imports_by_its_path_is_followed() {
        let project = project(&[
            ("package.json", r#"{"name":"r","workspaces":["p/*"]}"#),
            (".oxlintrc.json", r#"{"plugins":["import"]}"#),
            ("p/a/package.json", r#"{"name":"a"}"#),
            ("p/a/a.js", "import { x } from '../b/shared';"),
            ("p/b/package.json", r#"{"name":"b"}"#),
            ("p/b/shared/index.js", ""),
            ("p/c/package.json", r#"{"name":"c"}"#),
            ("p/c/c.js", ""),
        ]);
        assert_eq!(
            project.lint(&["p/b/shared/index.js"], &[]),
            ["p/a/a.js", "p/b/shared/index.js"]
        );
    }

    #[test]
    fn a_crate_that_another_workspace_uses_is_checked_there_too() {
        let project = project(&[
            ("base/Cargo.toml", "[package]\nname = \"base\"\n"),
            ("base/src/lib.rs", ""),
            (
                "app/Cargo.toml",
                "[dependencies]\nbase = { path = \"../base\" }\n",
            ),
            ("app/src/main.rs", ""),
            ("other/Cargo.toml", ""),
            ("other/src/main.rs", ""),
        ]);
        assert_eq!(
            project.lint(&["base/src/lib.rs"], &[]),
            ["app/src/main.rs", "base/src/lib.rs"]
        );
    }

    #[test]
    fn a_header_reaches_the_sources_that_include_it_in_turn() {
        let project = project(&[
            ("a.h", ""),
            ("b.h", "#include \"a.h\"\n"),
            ("b.c", "#include \"b.h\"\n"),
            ("c.c", ""),
        ]);
        assert_eq!(project.lint(&["a.h"], &[]), ["b.c", "b.h"]);
    }

    #[test]
    fn a_script_is_linted_with_what_it_sources_in_turn() {
        let project = project(&[
            ("run.sh", ". ./lib.sh\n"),
            ("lib.sh", "source \"$dir/base.sh\"\n"),
            ("base.sh", ""),
            ("other.sh", "echo base.sh\n"),
        ]);
        let files: Vec<PathBuf> = ["base.sh", "lib.sh", "other.sh", "run.sh"]
            .iter()
            .map(|name| project.root.join(name))
            .collect();
        let with = |name: &str| {
            let chosen = BTreeSet::from([project.root.join(name)]);
            project.shown(&with_sourced(chosen, files.iter()))
        };
        assert_eq!(with("run.sh"), ["base.sh", "lib.sh", "run.sh"]);
        assert_eq!(with("other.sh"), ["other.sh"]);
    }

    #[test]
    fn a_crate_is_checked_as_a_whole() {
        let project = project(&[
            ("Cargo.toml", ""),
            ("src/a.rs", ""),
            ("src/b.rs", ""),
            ("other.py", ""),
        ]);
        let found = project.after(&["src/a.rs"], &[]);
        assert_eq!(project.shown(&found.lint), ["src/a.rs", "src/b.rs"]);
        assert_eq!(project.shown(&found.also), ["Cargo.toml"]);
    }

    #[test]
    fn pages_that_link_to_a_removed_file_are_checked_again() {
        let project = project(&[("a.md", "[b](docs/b.md)\n"), ("c.md", "nothing\n")]);
        assert_eq!(project.lint(&[], &["docs/b.md"]), ["a.md"]);
    }

    #[test]
    #[cfg(feature = "sql")]
    fn sql_is_checked_again_when_its_dialect_may_change() {
        let project = project(&[
            ("db/prisma/schema.prisma", ""),
            ("db/prisma/migrations/one/migration.sql", ""),
            ("db/prisma/migrations/two/migration.sql", ""),
            ("api/a.sql", ""),
            ("package.json", "{}"),
            ("notes.txt", ""),
        ]);
        let all = [
            "api/a.sql",
            "db/prisma/migrations/one/migration.sql",
            "db/prisma/migrations/two/migration.sql",
        ];
        assert_eq!(project.lint(&["db/prisma/schema.prisma"], &[]), all);
        assert_eq!(project.lint(&[], &["package.json"]), all);
        assert_eq!(project.lint(&["notes.txt"], &[]), [""; 0]);
        assert_eq!(
            project.lint(&["db/prisma/migrations/one/migration.sql"], &[]),
            all[1..]
        );
    }

    #[test]
    fn lockfiles_are_checked_with_their_siblings() {
        let project = project(&[
            ("package.json", "{}"),
            ("yarn.lock", ""),
            ("a.js", ""),
            ("web/yarn.lock", ""),
        ]);
        let changed = BTreeSet::from([project.root.join("yarn.lock")]);
        assert_eq!(
            project.shown(&with_lockfiles(&changed, &Delta::default(), |_| true)),
            ["package.json", "yarn.lock"]
        );
        let removed = Delta {
            removed: BTreeSet::from([project.root.join("bun.lock")]),
            ..Delta::default()
        };
        assert_eq!(
            project.shown(&with_lockfiles(&BTreeSet::new(), &removed, |path| !path
                .ends_with("yarn.lock"))),
            ["package.json"]
        );
    }
}

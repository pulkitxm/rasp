use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use crate::ast::Scanned;
use crate::config::{Cached, Place, Scope, Settings, cached};
use crate::ext::string_value;
use crate::options::{Features, Version};
use crate::project::normal;
use crate::scanner;
use crate::token::{TokenId, TokenKind};
use crate::{Error, Result};

const PRINT: &str = "print";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Answer {
    No,
    Unknown,
    Yes,
}

#[derive(Debug)]
struct Link {
    uri: String,
    shows_print: bool,
    has_prefix: bool,
}

#[derive(Debug)]
pub(super) enum Owner {
    Uri(String),
    Name,
}

#[derive(Debug, Default)]
pub(super) struct Unit {
    declares_print: bool,
    imports: Vec<Link>,
    exports: Vec<Link>,
    parts: Vec<String>,
    owner: Option<Owner>,
    private_types: HashMap<String, PrivateType>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum PrivateType {
    Class,
    Alias(Option<String>),
}

#[derive(Debug, Default)]
struct PrivateTypes {
    known: HashMap<String, PrivateType>,
    are_all_known: bool,
}

type Owners = HashMap<PathBuf, PathBuf>;

#[derive(Debug, Default)]
pub struct Libraries {
    units: Cached<Option<Arc<Unit>>>,
    owners: Cached<Arc<Owners>, (Scope, PathBuf)>,
    private_types: Cached<Arc<PrivateTypes>, (Scope, PathBuf)>,
    exporting: Mutex<HashMap<Scope, HashMap<PathBuf, Answer>>>,
    #[cfg(test)]
    reads: std::sync::atomic::AtomicUsize,
}

struct Reader<'a> {
    scanned: &'a Scanned,
    at: usize,
}

impl Reader<'_> {
    fn kind(&self, index: usize) -> TokenKind {
        self.scanned
            .tokens
            .get(index)
            .map_or(TokenKind::Eof, |token| token.kind)
    }

    fn text(&self, index: usize) -> &str {
        self.scanned
            .tokens
            .get(index)
            .and_then(|token| {
                self.scanned
                    .source
                    .get(token.offset as usize..token.end as usize)
            })
            .unwrap_or_default()
    }

    fn next(&mut self) {
        let group = self.scanned.groups.get(self.at).copied().flatten();
        self.at = group
            .map(TokenId::index)
            .filter(|&end| end > self.at)
            .unwrap_or(self.at)
            + 1;
    }

    fn string(&mut self) -> String {
        let mut value = String::new();
        while self.kind(self.at) == TokenKind::String {
            value.push_str(&string_value(self.text(self.at)));
            self.at += 1;
        }
        value
    }

    fn link(&mut self) -> Link {
        self.at += 1;
        let mut link = Link {
            uri: self.string(),
            shows_print: true,
            has_prefix: false,
        };
        let mut combinator = None;
        let mut names_print = false;
        loop {
            let kind = self.kind(self.at);
            let is_combinator = matches!(kind, TokenKind::KwShow | TokenKind::KwHide);
            let ends = matches!(kind, TokenKind::Semicolon | TokenKind::Eof);
            if is_combinator || ends {
                link.shows_print &= match combinator {
                    Some(TokenKind::KwShow) => names_print,
                    Some(_) => !names_print,
                    None => true,
                };
                combinator = Some(kind);
                names_print = false;
            }
            if ends {
                return link;
            }
            link.has_prefix |= kind == TokenKind::KwAs;
            names_print |= self.text(self.at) == PRINT;
            self.next();
        }
    }

    fn declares_print(&self) -> bool {
        use TokenKind as Kind;
        if self.text(self.at) != PRINT {
            return false;
        }
        let ends_name = matches!(
            self.kind(self.at + 1),
            Kind::OpenParen
                | Kind::OpenBrace
                | Kind::Lt
                | Kind::Eq
                | Kind::Semicolon
                | Kind::Comma
                | Kind::Arrow
                | Kind::KwExtends
                | Kind::KwImplements
                | Kind::KwWith
                | Kind::KwOn
        );
        let previous = match self.at.checked_sub(1) {
            Some(previous) => self.kind(previous),
            None => Kind::Semicolon,
        };
        let starts_name = matches!(
            previous,
            Kind::ScriptTag
                | Kind::Identifier
                | Kind::Gt
                | Kind::GtGt
                | Kind::GtGtGt
                | Kind::Question
                | Kind::CloseParen
                | Kind::CloseBrace
                | Kind::Semicolon
                | Kind::Comma
                | Kind::KwVoid
                | Kind::KwDynamic
                | Kind::KwVar
                | Kind::KwFinal
                | Kind::KwConst
                | Kind::KwLate
                | Kind::KwGet
                | Kind::KwClass
                | Kind::KwEnum
                | Kind::KwMixin
                | Kind::KwExtension
                | Kind::KwTypedef
                | Kind::KwExternal
                | Kind::KwFunction
        );
        ends_name && starts_name
    }

    fn alias(&mut self) -> Option<(String, PrivateType)> {
        use TokenKind as Kind;
        self.at += 1;
        let start = self.at;
        let mut name = None;
        let mut equals = None;
        loop {
            match self.kind(self.at) {
                Kind::Semicolon | Kind::Eof => break,
                Kind::Eq => equals = Some(self.at),
                Kind::Identifier => name = Some(self.at),
                _ => {}
            }
            self.next();
        }
        let named = equals.map_or(name, |_| Some(start))?;
        let named = self.text(named).to_owned();
        if !named.starts_with('_') {
            return None;
        }
        let last = match self.kind(self.at - 1) {
            Kind::Question => self.at - 2,
            _ => self.at - 1,
        };
        let is_type = matches!(self.kind(last), Kind::Identifier | Kind::Gt);
        let aliased = name.filter(|_| equals.is_some() && is_type);
        let aliased = aliased.map(|name| self.text(name).to_owned());
        Some((named, PrivateType::Alias(aliased)))
    }

    fn class(&self) -> Option<(String, PrivateType)> {
        let name = match self.kind(self.at) {
            TokenKind::KwClass | TokenKind::KwEnum | TokenKind::KwMixin => self.at + 1,
            TokenKind::KwExtension if self.text(self.at + 1) == "type" => {
                self.at + 2 + usize::from(self.kind(self.at + 2) == TokenKind::KwConst)
            }
            _ => return None,
        };
        let name = self.text(name);
        name.starts_with('_')
            .then(|| (name.to_owned(), PrivateType::Class))
    }

    fn unit(mut self) -> Unit {
        let mut unit = Unit::default();
        let mut in_value = false;
        loop {
            let next = self.kind(self.at + 1);
            match self.kind(self.at) {
                TokenKind::Eof => return unit,
                TokenKind::KwImport if next == TokenKind::String => unit.imports.push(self.link()),
                TokenKind::KwExport if next == TokenKind::String => unit.exports.push(self.link()),
                TokenKind::KwPart if next == TokenKind::String => {
                    self.at += 1;
                    unit.parts.push(self.string());
                }
                TokenKind::KwPart if next == TokenKind::KwOf => {
                    self.at += 2;
                    unit.owner = Some(if self.kind(self.at) == TokenKind::String {
                        Owner::Uri(self.string())
                    } else {
                        Owner::Name
                    });
                }
                TokenKind::KwTypedef if self.text(self.at + 1) != PRINT => {
                    unit.private_types.extend(self.alias());
                }
                kind => {
                    unit.private_types.extend(self.class());
                    unit.declares_print |= !in_value && self.declares_print();
                    in_value = match kind {
                        TokenKind::Eq | TokenKind::Arrow => true,
                        TokenKind::Semicolon | TokenKind::Comma => false,
                        _ => in_value,
                    };
                    self.next();
                }
            }
        }
    }
}

fn read(path: &Path) -> Option<Unit> {
    let source = std::fs::read_to_string(path).ok()?;
    let features = Features::new(Version::LATEST, &[]);
    let scanned = scanner::scan(&source, &features).ok()?;
    let reader = Reader {
        scanned: &scanned,
        at: 0,
    };
    Some(reader.unit())
}

impl Libraries {
    fn unit(&self, path: &Path) -> Option<Arc<Unit>> {
        cached(&self.units, path, || {
            #[cfg(test)]
            self.reads
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            read(path).map(Arc::new)
        })
    }

    pub(super) fn library_of(
        &self,
        path: &Path,
        owner: &Owner,
        settings: &Settings,
    ) -> Option<PathBuf> {
        if let Owner::Uri(uri) = owner {
            return match settings.place(uri, path) {
                Place::File(library) => Some(library),
                Place::Nowhere | Place::Unknown => None,
            };
        }
        let path = path.canonicalize().ok()?;
        for folder in path.ancestors().skip(1) {
            let key = (settings.scope().clone(), folder.to_path_buf());
            let owners = cached(&self.owners, &key, || {
                Arc::new(self.owners_in(folder, settings))
            });
            if let Some(library) = owners.get(&path) {
                return Some(library.clone());
            }
            if folder.join("pubspec.yaml").is_file() {
                return None;
            }
        }
        None
    }

    pub(super) fn private_type(
        &self,
        path: &Path,
        name: &str,
        settings: &Settings,
    ) -> Option<PrivateType> {
        let mut library = path.to_path_buf();
        let mut visited = HashSet::new();
        while visited.insert(library.clone())
            && let Some(owner) = &self.unit(&library)?.owner
        {
            library = self.library_of(&library, owner, settings)?;
        }
        let key = (settings.scope().clone(), library);
        let types = cached(&self.private_types, &key, || {
            Arc::new(self.private_types_of(&key.1, settings))
        });
        match types.known.get(name) {
            None if types.are_all_known => Some(PrivateType::Class),
            known => known.cloned(),
        }
    }

    fn private_types_of(&self, library: &Path, settings: &Settings) -> PrivateTypes {
        let mut types = PrivateTypes {
            known: HashMap::new(),
            are_all_known: true,
        };
        let mut visited = HashSet::new();
        let mut open = vec![library.to_path_buf()];
        while let Some(path) = open.pop() {
            if !visited.insert(path.clone()) {
                continue;
            }
            let Some(unit) = self.unit(&path) else {
                types.are_all_known = false;
                continue;
            };
            types.known.extend(unit.private_types.clone());
            for part in &unit.parts {
                match settings.place(part, &path) {
                    Place::File(part) => open.push(part),
                    Place::Nowhere | Place::Unknown => types.are_all_known = false,
                }
            }
        }
        types
    }

    fn owners_in(&self, folder: &Path, settings: &Settings) -> Owners {
        let mut owners = Owners::new();
        let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
        let mut files: Vec<PathBuf> = entries
            .map(|entry| entry.path())
            .filter(|file| {
                file.extension()
                    .is_some_and(|extension| extension == "dart")
            })
            .collect();
        files.sort();
        for file in files {
            let Some(unit) = self.unit(&file) else {
                continue;
            };
            for part in &unit.parts {
                if let Place::File(part) = settings.place(part, &file)
                    && let Ok(part) = part.canonicalize()
                {
                    _ = owners.entry(part).or_insert_with(|| file.clone());
                }
            }
        }
        owners
    }

    fn declares_print(&self, path: &Path, unit: &Unit, settings: &Settings) -> Answer {
        if unit.declares_print {
            return Answer::Yes;
        }
        unit.parts
            .iter()
            .map(|part| match settings.place(part, path) {
                Place::Nowhere => Answer::No,
                Place::Unknown => Answer::Unknown,
                Place::File(part) => match self.unit(&part) {
                    Some(part) if part.declares_print => Answer::Yes,
                    Some(_) => Answer::No,
                    None => Answer::Unknown,
                },
            })
            .max()
            .unwrap_or(Answer::No)
    }

    pub(super) fn imports_print(
        &self,
        path: &Path,
        settings: &Settings,
        deadline: Option<Instant>,
    ) -> Result<Answer> {
        let path =
            &std::path::absolute(path).map_or_else(|_| path.to_path_buf(), |path| normal(&path));
        let Some(unit) = self.unit(path) else {
            return Ok(Answer::Unknown);
        };
        let mut units = vec![(path.clone(), unit.clone())];
        let mut answer;
        if let Some(owner) = &unit.owner {
            let library = self.library_of(path, owner, settings);
            let Some((library, unit)) =
                library.and_then(|path| self.unit(&path).map(|unit| (path, unit)))
            else {
                return Ok(Answer::Unknown);
            };
            answer = self.declares_print(&library, &unit, settings);
            units.push((library, unit));
        } else {
            answer = self.declares_print(path, &unit, settings);
        }
        if answer == Answer::Yes {
            return Ok(answer);
        }
        for (path, unit) in &units {
            for import in unit.imports.iter().filter(|import| !import.has_prefix) {
                match self.answer(import, path, settings, deadline)? {
                    Answer::Yes => return Ok(Answer::Yes),
                    Answer::Unknown => answer = Answer::Unknown,
                    Answer::No => {}
                }
            }
        }
        Ok(answer)
    }

    fn answer(
        &self,
        link: &Link,
        from: &Path,
        settings: &Settings,
        deadline: Option<Instant>,
    ) -> Result<Answer> {
        if !link.shows_print {
            return Ok(Answer::No);
        }
        match settings.place(&link.uri, from) {
            Place::Nowhere => Ok(Answer::No),
            Place::Unknown => Ok(Answer::Unknown),
            Place::File(path) => self.exports_print(path, settings, deadline),
        }
    }

    fn own_answer(&self, path: &Path, settings: &Settings) -> (Answer, Vec<PathBuf>) {
        let Some(unit) = self.unit(path) else {
            return (Answer::Unknown, Vec::new());
        };
        let mut answer = self.declares_print(path, &unit, settings);
        if answer == Answer::Yes {
            return (answer, Vec::new());
        }
        let mut exported = Vec::new();
        for export in unit.exports.iter().filter(|export| export.shows_print) {
            match settings.place(&export.uri, path) {
                Place::Nowhere => {}
                Place::Unknown => answer = Answer::Unknown,
                Place::File(path) => exported.push(path),
            }
        }
        (answer, exported)
    }

    fn exports_print(
        &self,
        path: PathBuf,
        settings: &Settings,
        deadline: Option<Instant>,
    ) -> Result<Answer> {
        if let Some(known) = self.known(settings, &path) {
            return Ok(known);
        }
        let mut importers: HashMap<PathBuf, Vec<PathBuf>> = HashMap::new();
        let mut answers: HashMap<PathBuf, Answer> = HashMap::new();
        let mut open = vec![path.clone()];
        while let Some(path) = open.pop() {
            if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                return Err(Error::TimedOut);
            }
            if answers.contains_key(&path) {
                continue;
            }
            let (answer, exported) = match self.known(settings, &path) {
                Some(known) => (known, Vec::new()),
                None => self.own_answer(&path, settings),
            };
            for exported in exported {
                let known = importers.entry(exported.clone()).or_default();
                known.push(path.clone());
                open.push(exported);
            }
            _ = answers.insert(path, answer);
        }
        for answer in [Answer::Yes, Answer::Unknown] {
            let mut open: Vec<PathBuf> = answers
                .iter()
                .filter(|(_, found)| **found == answer)
                .map(|(path, _)| path.clone())
                .collect();
            while let Some(path) = open.pop() {
                for importer in importers.get(&path).into_iter().flatten() {
                    if let Some(known) = answers.get_mut(importer)
                        && *known < answer
                    {
                        *known = answer;
                        open.push(importer.clone());
                    }
                }
            }
        }
        let answer = answers.get(&path).copied().unwrap_or(Answer::Unknown);
        self.remember(settings, answers);
        Ok(answer)
    }

    fn known(&self, settings: &Settings, path: &Path) -> Option<Answer> {
        self.exporting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(settings.scope())?
            .get(path)
            .copied()
    }

    fn remember(&self, settings: &Settings, answers: HashMap<PathBuf, Answer>) {
        self.exporting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(settings.scope().clone())
            .or_default()
            .extend(answers);
    }

    pub fn exports_that_may_hold_print(&self, path: &Path) -> Option<Vec<String>> {
        let unit = self.unit(path).filter(|unit| !unit.declares_print)?;
        let exports = unit.exports.iter().filter(|export| export.shows_print);
        Some(exports.map(|export| export.uri.clone()).collect())
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use super::Libraries;
    use crate::config::ConfigCache;

    fn reads(rule: &str) -> usize {
        const FILES: usize = 30;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::write(
            root.join("pubspec.yaml"),
            "name: app\nenvironment:\n  sdk: ^3.8.0\n",
        )
        .unwrap();
        std::fs::write(
            root.join("analysis_options.yaml"),
            format!("linter:\n  rules:\n    - {rule}\n"),
        )
        .unwrap();
        let mut sources = Vec::new();
        for file in 0..FILES {
            let mut source = String::new();
            for other in (0..FILES).filter(|other| *other != file) {
                writeln!(source, "import 'a{other}.dart';\nexport 'a{other}.dart';").unwrap();
            }
            writeln!(source, "part 'part_{file}.dart';").unwrap();
            source.push_str("f() {\n  print(1);\n  print(2);\n}\n");
            sources.push((root.join(format!("a{file}.dart")), source));
            sources.push((
                root.join(format!("part_{file}.dart")),
                "part of app;\n\ng() {\n  print(1);\n}\n".to_owned(),
            ));
        }
        for (path, source) in &sources {
            std::fs::write(path, source).unwrap();
        }
        let cache = ConfigCache::default();
        let libraries = Libraries::default();
        for (path, source) in &sources {
            let settings = cache.settings(path).unwrap();
            let linted =
                crate::lint::lint(source, path, &settings.options, &settings, &libraries).unwrap();
            let print = rule == "avoid_print";
            assert_eq!(!linted.findings.is_empty(), print, "{}", path.display());
        }
        libraries.reads.into_inner()
    }

    fn write(root: &std::path::Path, files: &[(&str, &str)]) {
        for (name, text) in files {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
    }

    const RULE: &str = "linter: {rules: [avoid_print]}\n";
    const CALL: &str = "import '../all.dart';\n\nf() {\n  print(1);\n}\n";

    #[test]
    fn libraries_in_folders_that_export_each_other_are_read_once() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let others = |own: &str| {
            ["a", "b", "c", "d"]
                .iter()
                .filter(|other| **other != own)
                .map(|other| format!("export '../{other}/{other}.dart';\n"))
                .collect::<String>()
        };
        write(
            root,
            &[
                ("pubspec.yaml", "name: app\n"),
                ("analysis_options.yaml", RULE),
                ("all.dart", "export 'a/a.dart';\n"),
                ("a/a.dart", &others("a")),
                ("b/b.dart", &others("b")),
                ("c/c.dart", &others("c")),
                ("d/d.dart", &others("d")),
            ],
        );
        let cache = ConfigCache::default();
        let libraries = Libraries::default();
        for folder in 0..20 {
            let path = root.join(format!("in_{folder}/main.dart"));
            write(root, &[(&format!("in_{folder}/main.dart"), CALL)]);
            let settings = cache.settings(&path).unwrap();
            let linted =
                crate::lint::lint(CALL, &path, &settings.options, &settings, &libraries).unwrap();
            assert_eq!(linted.findings.len(), 1);
        }
        assert_eq!(libraries.reads.into_inner(), 25);
    }

    #[test]
    fn packages_with_different_versions_of_a_dependency_do_not_share_answers() {
        for order in [["a", "b"], ["b", "a"]] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            let config = |log: &str| {
                format!(
                    r#"{{"configVersion":2,"packages":[{{"name":"foo","rootUri":"../../foo","packageUri":"lib/"}},{{"name":"log","rootUri":"../../{log}","packageUri":"lib/"}}]}}"#
                )
            };
            let call = "import 'package:foo/foo.dart';\n\nf() {\n  print(1);\n}\n";
            write(
                root,
                &[
                    ("pubspec.yaml", "name: root\n"),
                    ("analysis_options.yaml", RULE),
                    ("a/pubspec.yaml", "name: a\n"),
                    ("a/.dart_tool/package_config.json", &config("log_1")),
                    ("a/a.dart", call),
                    ("b/pubspec.yaml", "name: b\n"),
                    ("b/.dart_tool/package_config.json", &config("log_2")),
                    ("b/b.dart", call),
                    ("foo/lib/foo.dart", "export 'package:log/log.dart';\n"),
                    ("log_1/lib/log.dart", "void log() {}\n"),
                    ("log_2/lib/log.dart", "void print(Object? o) {}\n"),
                ],
            );
            let cache = ConfigCache::default();
            let libraries = Libraries::default();
            for name in order {
                let path = root.join(format!("{name}/{name}.dart"));
                let settings = cache.settings(&path).unwrap();
                let linted =
                    crate::lint::lint(call, &path, &settings.options, &settings, &libraries)
                        .unwrap();
                assert_eq!(linted.findings.len(), usize::from(name == "a"), "{name}");
            }
        }
    }

    #[test]
    fn a_part_that_cannot_be_read_is_unknown() {
        let library = "part 'b.dart';\n\nclass C {\n  final _F f;\n  C(this.f);\n}\n\nf() {\n  print(1);\n}\n";
        let private = "library_private_types_in_public_api";
        for (part, findings, uncertain) in [
            (Some("part of 'a.dart';\nclass _F {}\n"), 3, vec![]),
            (Some("part of 'a.dart';\nenum _F { a }\n"), 3, vec![]),
            (
                Some("part of 'a.dart';\nextension type const _F(int a) {}\n"),
                3,
                vec![],
            ),
            (
                Some("part of 'a.dart';\ntypedef _F = void Function();\n"),
                2,
                vec![],
            ),
            (
                Some("part of 'a.dart';\nvar a = 'b;\n"),
                1,
                vec!["avoid_print", private],
            ),
            (None, 2, vec![private]),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let options = format!("linter: {{rules: [avoid_print, {private}]}}\n");
            write(dir.path(), &[("analysis_options.yaml", &options)]);
            if let Some(part) = part {
                write(dir.path(), &[("b.dart", part)]);
            }
            let path = dir.path().join("a.dart");
            write(dir.path(), &[("a.dart", library)]);
            let settings = ConfigCache::default().settings(&path).unwrap();
            let libraries = Libraries::default();
            let linted =
                crate::lint::lint(library, &path, &settings.options, &settings, &libraries)
                    .unwrap();
            assert_eq!(linted.findings.len(), findings, "{part:?}");
            assert_eq!(Vec::from_iter(linted.uncertain), uncertain, "{part:?}");
        }
    }

    #[test]
    fn a_rule_does_not_change_what_another_rule_finds() {
        for rules in [
            "avoid_print, library_private_types_in_public_api",
            "library_private_types_in_public_api",
        ] {
            let dir = tempfile::tempdir().unwrap();
            let options = format!("linter: {{rules: [{rules}]}}\n");
            let library =
                "part 'package:app/b.dart';\n\nclass C {\n  final _F f;\n  C(this.f);\n}\n";
            write(
                dir.path(),
                &[
                    ("pubspec.yaml", "name: app\n"),
                    ("analysis_options.yaml", &options),
                    ("lib/a.dart", library),
                    (
                        "lib/b.dart",
                        "part of 'a.dart';\ntypedef _F = void Function(int);\n",
                    ),
                ],
            );
            let path = dir.path().join("lib/a.dart");
            let settings = ConfigCache::default().settings(&path).unwrap();
            let libraries = Libraries::default();
            let linted =
                crate::lint::lint(library, &path, &settings.options, &settings, &libraries)
                    .unwrap();
            let lines: Vec<usize> = linted.findings.iter().map(|finding| finding.line).collect();
            assert_eq!(lines, [4], "{rules}");
        }
    }

    #[test]
    fn directives_name_files_the_way_dart_reads_them() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let part = "part 'package:app/a.g.dart';\n";
        write(
            root,
            &[
                ("pubspec.yaml", "name: app\n"),
                ("analysis_options.yaml", RULE),
                ("lib/a b.dart", "void print(Object? o) {}\n"),
                ("lib/a.dart", part),
                (
                    "lib/a.g.dart",
                    "part of 'a.dart';\nvoid print(Object? o) {}\n",
                ),
                ("lib/none.dart", "void log() {}\n"),
            ],
        );
        let cache = ConfigCache::default();
        let path = root.join("lib/main.dart");
        let settings = cache.settings(&path).unwrap();
        for (uri, findings) in [
            ("'a%20b.dart'", 0),
            ("'\\x61 b.dart'", 0),
            ("'\\u{61} b.dart'", 0),
            ("'\\u0061 b.dart'", 0),
            ("'\'\'\na b.dart'\'\'", 0),
            ("'gone/../a b.dart'", 0),
            ("'package:app/a%20b.dart'", 0),
            ("'a' r' b.dart'", 0),
            ("'a.dart'", 0),
            ("'none.dart'", 1),
        ] {
            let text = format!("import {uri};\n\nf() {{\n  print(1);\n}}\n");
            std::fs::write(&path, &text).unwrap();
            let libraries = Libraries::default();
            let linted =
                crate::lint::lint(&text, &path, &settings.options, &settings, &libraries).unwrap();
            assert_eq!(linted.findings.len(), findings, "{uri}");
        }
    }

    #[test]
    fn only_a_declaration_named_print_hides_the_one_of_dart() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.dart");
        for (text, declares) in [
            ("void go() async => await print(2);\n", false),
            ("var a = b > print(1), c = 2;\n", false),
            ("void log(m) => on ? print(m) : null;\n", false),
            ("set print(int a) {}\n", false),
            ("#!/usr/bin/env dart\nprint(Object? a) {}\n", true),
            ("extension print on int {}\n", true),
            ("enum print implements B { a }\n", true),
            ("library print;\n", false),
            ("import 'b.dart' as print;\n", false),
            ("class A {\n  void print() {}\n}\n", false),
            ("print(Object? a) {}\n", true),
            ("var a = 1, print = 2;\n", true),
            ("List<List<int>> print() => [];\n", true),
            ("int get print => 1;\n", true),
            ("class print extends B {}\n", true),
            ("external void print();\n", true),
            ("typedef print = int;\n", true),
        ] {
            std::fs::write(&path, text).unwrap();
            let unit = super::read(&path).unwrap();
            assert_eq!(unit.declares_print, declares, "{text}");
        }
    }

    #[test]
    fn a_run_reads_every_file_once_and_only_for_rules_that_are_on() {
        assert_eq!(reads("avoid_print"), 60);
        assert_eq!(reads("unnecessary_new"), 0);
    }
}

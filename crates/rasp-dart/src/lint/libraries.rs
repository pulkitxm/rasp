use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use crate::ast::Scanned;
use crate::config::{Cached, Place, Settings, cached};
use crate::ext::string_contents;
use crate::options::{Features, Version};
use crate::scanner;
use crate::token::{TokenId, TokenKind};
use crate::{Error, Result};

const PRINT: &str = "print";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Answer {
    No,
    Yes,
    Unknown,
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
}

type Owners = HashMap<PathBuf, PathBuf>;

#[derive(Debug, Default)]
pub struct Libraries {
    units: Cached<Option<Arc<Unit>>>,
    owners: Cached<Arc<Owners>>,
    exporting: Mutex<HashMap<(PathBuf, PathBuf), Answer>>,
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
            value.push_str(string_contents(self.text(self.at)));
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
        );
        let previous = match self.at.checked_sub(1) {
            Some(previous) => self.kind(previous),
            None => Kind::Semicolon,
        };
        let starts_name = previous.is_keyword()
            || matches!(
                previous,
                Kind::Identifier
                    | Kind::Gt
                    | Kind::GtGt
                    | Kind::GtGtGt
                    | Kind::Question
                    | Kind::CloseParen
                    | Kind::CloseBrace
                    | Kind::Semicolon
                    | Kind::Comma
            );
        ends_name && starts_name
    }

    fn unit(mut self) -> Unit {
        let mut unit = Unit::default();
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
                _ => {
                    unit.declares_print |= self.declares_print();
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

    pub(super) fn library_of(&self, path: &Path, owner: &Owner) -> Option<PathBuf> {
        let path = path.canonicalize().ok()?;
        if let Owner::Uri(uri) = owner {
            let library = path.parent()?.join(uri);
            return library.is_file().then_some(library);
        }
        for folder in path.ancestors().skip(1) {
            let owners = cached(&self.owners, folder, || Arc::new(self.owners_in(folder)));
            if let Some(library) = owners.get(&path) {
                return Some(library.clone());
            }
            if folder.join("pubspec.yaml").is_file() {
                return None;
            }
        }
        None
    }

    fn owners_in(&self, folder: &Path) -> Owners {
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
                if let Ok(part) = folder.join(part).canonicalize() {
                    _ = owners.entry(part).or_insert_with(|| file.clone());
                }
            }
        }
        owners
    }

    fn declares_print(&self, path: &Path, unit: &Unit) -> bool {
        unit.declares_print
            || unit.parts.iter().any(|part| {
                self.unit(&path.with_file_name("").join(part))
                    .is_some_and(|part| part.declares_print)
            })
    }

    pub(super) fn imports_print(
        &self,
        path: &Path,
        settings: &Settings,
        deadline: Option<Instant>,
    ) -> Result<Answer> {
        let Some(unit) = self.unit(path) else {
            return Ok(Answer::Unknown);
        };
        let mut units = vec![(path.to_path_buf(), unit.clone())];
        if let Some(owner) = &unit.owner {
            let library = self.library_of(path, owner);
            let Some((library, unit)) =
                library.and_then(|path| self.unit(&path).map(|unit| (path, unit)))
            else {
                return Ok(Answer::Unknown);
            };
            if self.declares_print(&library, &unit) {
                return Ok(Answer::Yes);
            }
            units.push((library, unit));
        } else if self.declares_print(path, &unit) {
            return Ok(Answer::Yes);
        }
        let mut answer = Answer::No;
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

    fn exports_print(
        &self,
        path: PathBuf,
        settings: &Settings,
        deadline: Option<Instant>,
    ) -> Result<Answer> {
        let mut visited = HashSet::new();
        let mut open = vec![path.clone()];
        let mut answer = Answer::No;
        while let Some(path) = open.pop() {
            if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                return Err(Error::TimedOut);
            }
            if !visited.insert(path.clone()) {
                continue;
            }
            match self.known(settings, &path) {
                Some(Answer::No) => continue,
                Some(Answer::Yes) => {
                    answer = Answer::Yes;
                    break;
                }
                Some(Answer::Unknown) => {
                    answer = Answer::Unknown;
                    continue;
                }
                None => {}
            }
            let Some(unit) = self.unit(&path) else {
                answer = Answer::Unknown;
                continue;
            };
            if self.declares_print(&path, &unit) {
                answer = Answer::Yes;
                break;
            }
            for export in unit.exports.iter().filter(|export| export.shows_print) {
                match settings.place(&export.uri, &path) {
                    Place::Nowhere => {}
                    Place::Unknown => answer = Answer::Unknown,
                    Place::File(path) => open.push(path),
                }
            }
        }
        if answer == Answer::No {
            for path in visited {
                self.remember(settings, path, Answer::No);
            }
        } else {
            self.remember(settings, path, answer);
        }
        Ok(answer)
    }

    fn known(&self, settings: &Settings, path: &Path) -> Option<Answer> {
        self.exporting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&(settings.scope().to_path_buf(), path.to_path_buf()))
            .copied()
    }

    fn remember(&self, settings: &Settings, path: PathBuf, answer: Answer) {
        _ = self
            .exporting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert((settings.scope().to_path_buf(), path), answer);
    }

    pub fn may_export_print(&self, path: &Path, settings: &Settings) -> bool {
        self.exports_print(path.to_path_buf(), settings, None) != Ok(Answer::No)
    }
}

#[cfg(test)]
#[expect(clippy::unwrap_used, reason = "a test stops at the first problem")]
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

    #[test]
    fn a_run_reads_every_file_once_and_only_for_rules_that_are_on() {
        assert_eq!(reads("avoid_print"), 60);
        assert_eq!(reads("unnecessary_new"), 0);
    }
}

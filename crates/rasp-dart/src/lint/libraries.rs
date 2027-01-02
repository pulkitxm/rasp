use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::Duration;

use rasp_write::watched_time;

use crate::ast::Scanned;
use crate::config::{Cached, FLUTTER, Place, Scope, Settings, cached};
use crate::ext::string_value;
use crate::options::{Features, Version};
use crate::project::plain;
use crate::scanner;
use crate::token::{TokenId, TokenKind};
use crate::{Error, Result};

pub(super) const INTERNAL: &str = "internal";
pub(super) const LOWER: &str = "a type in lower case";
pub(super) const PRINT: &str = "print";
const BYTE_ORDER_MARK: char = '\u{feff}';
const CORE: &str = "dart:core";
const META: &str = "package:meta/";
pub(super) const MOST_ALIASES: usize = 20;
pub(super) const META_LIBRARY: &str = "meta";
pub(super) const OBJECT_MEMBERS: [&str; 4] =
    ["hashCode", "noSuchMethod", "runtimeType", "toString"];

pub(super) static CORE_TYPES: LazyLock<HashMap<&str, HashSet<&str>>> = LazyLock::new(|| {
    include_str!("core_members.txt")
        .lines()
        .filter_map(|line| {
            let mut words = line.split(' ');
            let name = words.next()?;
            let members = words.flat_map(|word| {
                let method = word.strip_suffix(":void");
                method.into_iter().chain([word])
            });
            Some((name, members.collect()))
        })
        .collect()
});

fn tracked_value(name: &str) -> Option<&'static str> {
    [PRINT, INTERNAL, "deprecated", "override"]
        .into_iter()
        .chain(OBJECT_MEMBERS)
        .find(|known| *known == name)
}

pub(super) fn letter(name: &str) -> Option<&'static str> {
    const LETTERS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let at = LETTERS.find(name)?;
    LETTERS.get(at..=at).filter(|letter| *letter == name)
}

fn is_of_an_sdk(uri: &str) -> bool {
    let package = uri.strip_prefix("package:");
    let package = package.and_then(|path| path.split('/').next());
    uri.starts_with("dart:") || package.is_some_and(|name| FLUTTER.contains(&name))
}

fn tracked_type(name: &str) -> Option<&'static str> {
    CORE_TYPES
        .get_key_value(name)
        .map(|(name, _)| *name)
        .or_else(|| letter(name))
}

fn listed(names: &str, name: &str) -> Answer {
    if names.split(' ').any(|listed| listed == name) {
        Answer::Unknown
    } else {
        Answer::No
    }
}

fn lower(name: &str) -> Option<&'static str> {
    let is_lower = name.starts_with(|c: char| c.is_ascii_lowercase());
    (is_lower && !CORE_TYPES.contains_key(name)).then_some(LOWER)
}

pub(super) fn tracked(name: &str) -> Option<&'static str> {
    tracked_value(name).or_else(|| tracked_type(name))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Answer {
    No,
    Unknown,
    Yes,
}

#[derive(Debug)]
struct Link {
    uri: String,
    shown: Option<HashSet<&'static str>>,
    hidden: HashSet<&'static str>,
    combinators: Vec<(TokenKind, HashSet<String>)>,
    prefix: Option<String>,
}

impl Link {
    fn shows(&self, name: &str) -> bool {
        self.shown.as_ref().is_none_or(|shown| shown.contains(name))
            && !self.hidden.contains(name)
            && !(name == INTERNAL && self.uri.starts_with(META))
    }

    fn shows_type(&self, name: &str) -> bool {
        self.combinators
            .iter()
            .all(|(kind, names)| names.contains(name) == (*kind == TokenKind::KwShow))
    }
}

#[derive(Debug)]
pub(super) enum Owner {
    Uri(String),
    Name,
}

#[derive(Debug, Default)]
pub(super) struct Unit {
    declares: HashSet<&'static str>,
    imports: HashMap<String, Vec<Link>>,
    imports_core: bool,
    is_meta: bool,
    exports: Vec<Link>,
    parts: Vec<String>,
    owner: Option<Owner>,
    private_types: HashMap<String, PrivateType>,
    types: HashMap<String, Meaning>,
}

#[derive(Clone, Debug)]
struct Written {
    prefix: Option<String>,
    name: String,
}

#[derive(Clone, Debug)]
enum Meaning {
    Class,
    Alias(Written),
    CanBeNull,
}

type Declared = Option<(PathBuf, Meaning)>;

#[derive(Clone, Debug)]
struct Offered {
    declared: Declared,
    is_known: bool,
    is_from_an_sdk: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum PrivateType {
    Class,
    Alias(Option<String>),
    Argument,
}

#[derive(Debug, Default)]
struct Library {
    files: HashSet<PathBuf>,
    declares: HashSet<&'static str>,
    private_types: HashMap<String, PrivateType>,
    are_parts_there: bool,
    are_parts_read: bool,
}

#[derive(Debug)]
pub struct CoreNames {
    pub declared: BTreeSet<&'static str>,
    pub exported: Vec<(String, BTreeSet<&'static str>)>,
}

impl Library {
    fn declares(&self, name: &str) -> Answer {
        if self.declares.contains(name) {
            Answer::Yes
        } else if self.are_parts_read {
            Answer::No
        } else {
            Answer::Unknown
        }
    }
}

pub(super) struct Source<'a> {
    pub(super) path: &'a Path,
    pub(super) settings: &'a Settings,
    pub(super) deadline: Option<Duration>,
}

pub(super) type Prefixes = HashMap<String, HashSet<String>>;

type Owners = HashMap<PathBuf, PathBuf>;

type Answers = HashMap<PathBuf, Answer>;

#[derive(Debug, Default)]
pub struct Libraries {
    units: Cached<Option<Arc<Unit>>>,
    owners: Cached<Arc<Owners>, (Scope, PathBuf)>,
    libraries: Cached<Arc<Library>, (Scope, PathBuf)>,
    exporting: Mutex<HashMap<(Scope, &'static str), Answers>>,
    meanings: Cached<Declared, (Scope, PathBuf, Option<String>, String)>,
    offered: Cached<Offered, (Scope, PathBuf, String)>,
    #[cfg(test)]
    reads: std::sync::atomic::AtomicUsize,
}

impl Unit {
    fn declare(&mut self, name: &str, ty: PrivateType, meaning: Meaning) {
        _ = self.types.insert(name.to_owned(), meaning);
        self.declares.extend(tracked(name));
        self.declares.extend(lower(name));
        if name.starts_with('_') {
            _ = self.private_types.insert(name.to_owned(), ty);
        }
    }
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
            shown: None,
            hidden: HashSet::new(),
            combinators: Vec::new(),
            prefix: None,
        };
        let mut combinator = None;
        let mut names = HashSet::new();
        let mut written = HashSet::new();
        loop {
            let kind = self.kind(self.at);
            let is_combinator = matches!(kind, TokenKind::KwShow | TokenKind::KwHide);
            let ends = matches!(kind, TokenKind::Semicolon | TokenKind::Eof);
            if is_combinator || ends {
                let names = std::mem::take(&mut names);
                let written = std::mem::take(&mut written);
                link.combinators
                    .extend(combinator.map(|kind| (kind, written)));
                match combinator {
                    Some(TokenKind::KwShow) => {
                        link.shown = Some(match &link.shown {
                            Some(shown) => shown.intersection(&names).copied().collect(),
                            None => names,
                        });
                    }
                    Some(_) => link
                        .hidden
                        .extend(names.into_iter().filter(|name| *name != LOWER)),
                    None => {}
                }
                combinator = Some(kind);
            }
            if ends {
                return link;
            }
            if kind == TokenKind::KwAs {
                link.prefix = Some(self.text(self.at + 1).to_owned());
            }
            names.extend(tracked(self.text(self.at)));
            _ = written.insert(self.text(self.at).to_owned());
            if kind == TokenKind::Identifier {
                names.extend(lower(self.text(self.at)));
            }
            self.next();
        }
    }

    fn value(&self) -> Option<&'static str> {
        use TokenKind as Kind;
        let name = tracked_value(self.text(self.at))?;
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
                | Kind::KwAsync
                | Kind::KwSync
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
        (ends_name && starts_name).then_some(name)
    }

    fn meaning(&self, start: usize, equals: usize) -> Meaning {
        use TokenKind as Kind;
        if self.kind(self.at - 1) == Kind::Question {
            return Meaning::CanBeNull;
        }
        let has_prefix = self.kind(equals + 2) == Kind::Period;
        let named = equals + if has_prefix { 3 } else { 1 };
        let is_name = self.kind(named) == Kind::Identifier;
        let is_function = self.kind(self.at - 1) == Kind::CloseParen;
        let name = self.text(named);
        if !is_name || is_function {
            Meaning::Class
        } else if name == "FutureOr" || (start + 1..equals).any(|at| self.text(at) == name) {
            Meaning::CanBeNull
        } else {
            Meaning::Alias(Written {
                prefix: has_prefix.then(|| self.text(equals + 1).to_owned()),
                name: name.to_owned(),
            })
        }
    }

    fn alias(&mut self) -> Option<(String, PrivateType, Meaning)> {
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
        let last = match self.kind(self.at - 1) {
            Kind::Question => self.at - 2,
            _ => self.at - 1,
        };
        let is_type = matches!(self.kind(last), Kind::Identifier | Kind::Gt);
        let aliased = name.filter(|_| equals.is_some() && is_type);
        let aliased = aliased.map(|name| self.text(name));
        let mut parameters = (start + 1)..equals.unwrap_or(start);
        let ty = if parameters.any(|at| Some(self.text(at)) == aliased) {
            PrivateType::Argument
        } else {
            PrivateType::Alias(aliased.map(str::to_owned))
        };
        let meaning = equals.map_or(Meaning::Class, |equals| self.meaning(start, equals));
        Some((self.text(named).to_owned(), ty, meaning))
    }

    fn class(&self) -> Option<&str> {
        let is_const = |at| usize::from(self.kind(at) == TokenKind::KwConst);
        Some(match self.kind(self.at) {
            TokenKind::KwClass | TokenKind::KwEnum => {
                self.text(self.at + 1 + is_const(self.at + 1))
            }
            TokenKind::KwMixin => self.text(self.at + 1),
            TokenKind::KwExtension if self.text(self.at + 1) == "type" => {
                self.text(self.at + 2 + is_const(self.at + 2))
            }
            TokenKind::KwExtension => self.text(self.at + 1),
            _ => return None,
        })
    }

    fn unit(mut self) -> Unit {
        let mut unit = Unit::default();
        let mut in_value = false;
        loop {
            let next = self.kind(self.at + 1);
            match self.kind(self.at) {
                TokenKind::Eof => return unit,
                TokenKind::KwImport if next == TokenKind::String => {
                    let mut link = self.link();
                    unit.imports_core |= link.uri == CORE;
                    let prefix = link.prefix.take().unwrap_or_default();
                    unit.imports.entry(prefix).or_default().push(link);
                }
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
                TokenKind::KwLibrary
                    if self.text(self.at + 1) == META_LIBRARY
                        && self.kind(self.at + 2) == TokenKind::Semicolon =>
                {
                    unit.is_meta = true;
                    self.at += 3;
                }
                TokenKind::KwTypedef => {
                    if let Some((name, ty, meaning)) = self.alias() {
                        unit.declare(&name, ty, meaning);
                    }
                }
                kind => {
                    if let Some(name) = self.class() {
                        unit.declare(name, PrivateType::Class, Meaning::Class);
                    }
                    if !in_value {
                        unit.declares.extend(self.value());
                    }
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
    let source = rasp_write::own_utf8(path)?;
    let features = Features::new(Version::LATEST, &[]);
    let text = source.strip_prefix(BYTE_ORDER_MARK).unwrap_or(&source);
    let scanned = scanner::scan(text, &features).ok()?;
    let reader = Reader {
        scanned: &scanned,
        at: 0,
    };
    Some(reader.unit())
}

impl Libraries {
    fn unit(&self, path: &Path) -> Option<Arc<Unit>> {
        cached(&self.units, plain(path), || {
            #[cfg(test)]
            self.reads
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            read(path).map(Arc::new)
        })
    }

    pub(super) fn names_its_library_by_uri(&self, part: &Path) -> bool {
        self.unit(part)
            .is_some_and(|unit| matches!(unit.owner, Some(Owner::Uri(_))))
    }

    pub(super) fn library_of(
        &self,
        path: &Path,
        owner: &Owner,
        settings: &Settings,
    ) -> Option<PathBuf> {
        if let Owner::Uri(uri) = owner {
            let Place::File(library) = settings.place(uri, path) else {
                return None;
            };
            let files = &self.library(&library, settings).files;
            let is_whole = files.contains(path)
                || path.canonicalize().is_ok_and(|path| {
                    files
                        .iter()
                        .any(|file| file.canonicalize().is_ok_and(|file| file == path))
                });
            return Some(if is_whole {
                library
            } else {
                path.to_path_buf()
            });
        }
        let path = path.canonicalize().ok()?;
        for folder in path.ancestors().skip(1) {
            let key = (settings.scope().clone(), folder.to_path_buf());
            let owners = cached(&self.owners, &key, || {
                Arc::new(self.owners_in(folder, settings))
            });
            if let Some(library) = owners.get(&path) {
                return Some(plain(library).to_path_buf());
            }
            if folder.join("pubspec.yaml").is_file() {
                return None;
            }
        }
        None
    }

    fn library(&self, path: &Path, settings: &Settings) -> Arc<Library> {
        let key = (settings.scope().clone(), path.to_path_buf());
        cached(&self.libraries, &key, || {
            Arc::new(self.read_library(path, settings))
        })
    }

    fn read_library(&self, path: &Path, settings: &Settings) -> Library {
        let mut library = Library {
            are_parts_there: true,
            are_parts_read: true,
            ..Library::default()
        };
        let mut is_meta = false;
        let mut open = vec![path.to_path_buf()];
        while let Some(path) = open.pop() {
            if !library.files.insert(path.clone()) {
                continue;
            }
            let Some(unit) = self.unit(&path) else {
                library.are_parts_read = false;
                continue;
            };
            library.declares.extend(&unit.declares);
            library.private_types.extend(unit.private_types.clone());
            is_meta |= unit.is_meta;
            for part in &unit.parts {
                match settings.place(part, &path) {
                    Place::File(part) => open.push(part),
                    Place::Nowhere => library.are_parts_there = false,
                    Place::Unknown | Place::Listed(_) => library.are_parts_read = false,
                }
            }
        }
        if is_meta {
            _ = library.declares.remove(INTERNAL);
        }
        library
    }

    pub(super) fn is_meta(&self, path: &Path, settings: &Settings) -> bool {
        let root = self.root_of(path, settings);
        root.and_then(|root| self.unit(&root))
            .is_some_and(|unit| unit.is_meta)
    }

    pub(super) fn reaches_flutter(&self, path: &Path, settings: &Settings) -> bool {
        let Some(root) = self.root_of(path, settings) else {
            return false;
        };
        let mut visited = HashSet::new();
        let mut open = vec![root.clone()];
        while let Some(path) = open.pop() {
            if !visited.insert(path.clone()) {
                continue;
            }
            let Some(unit) = self.unit(&path) else {
                continue;
            };
            let imports = unit.imports.values().flatten();
            for link in imports.filter(|_| path == root).chain(&unit.exports) {
                if link.uri.starts_with("package:flutter/") {
                    return true;
                }
                if let Place::File(file) = settings.place(&link.uri, &path) {
                    open.push(file);
                }
            }
        }
        false
    }

    fn root_of(&self, path: &Path, settings: &Settings) -> Option<PathBuf> {
        let mut library = path.to_path_buf();
        let mut visited = HashSet::new();
        while visited.insert(library.clone())
            && let Some(owner) = &self.unit(&library)?.owner
        {
            library = self.library_of(&library, owner, settings)?;
        }
        Some(library)
    }

    pub(super) fn private_type(
        &self,
        path: &Path,
        name: &str,
        settings: &Settings,
    ) -> Option<PrivateType> {
        let library = self.library(&self.root_of(path, settings)?, settings);
        match library.private_types.get(name) {
            None if library.are_parts_there && library.are_parts_read => Some(PrivateType::Class),
            known => known.cloned(),
        }
    }

    fn declared_in(&self, library: &Library, name: &str) -> Declared {
        library.files.iter().find_map(|file| {
            let unit = self.unit(file)?;
            Some((file.clone(), unit.types.get(name)?.clone()))
        })
    }

    fn offered(&self, name: &str, uri: &str, path: &Path, settings: &Settings) -> Offered {
        let mut offered = Offered {
            declared: None,
            is_known: true,
            is_from_an_sdk: is_of_an_sdk(uri),
        };
        if offered.is_from_an_sdk {
            return offered;
        }
        let Place::File(file) = settings.place(uri, path) else {
            offered.is_known = false;
            return offered;
        };
        let key = (settings.scope().clone(), file.clone(), name.to_owned());
        cached(&self.offered, &key, || {
            let mut open = vec![file];
            let mut visited = HashSet::new();
            while let Some(file) = open.pop() {
                if !visited.insert(file.clone()) {
                    continue;
                }
                let library = self.library(&file, settings);
                offered.declared = self.declared_in(&library, name);
                if offered.declared.is_some() {
                    break;
                }
                offered.is_known &= library.are_parts_there && library.are_parts_read;
                let Some(unit) = self.unit(&file) else {
                    continue;
                };
                for export in unit.exports.iter().filter(|export| export.shows_type(name)) {
                    if is_of_an_sdk(&export.uri) {
                        offered.is_from_an_sdk = true;
                    } else if let Place::File(file) = settings.place(&export.uri, &file) {
                        open.push(file);
                    } else {
                        offered.is_known = false;
                    }
                }
            }
            offered
        })
    }

    fn declared(&self, written: &Written, path: &Path, settings: &Settings) -> Declared {
        let name = written.name.as_str();
        let root = self.root_of(path, settings)?;
        let mut is_known = true;
        if written.prefix.is_none() {
            let library = self.library(&root, settings);
            let declared = self.declared_in(&library, name);
            if declared.is_some() {
                return declared;
            }
            is_known = library.are_parts_there && library.are_parts_read;
        }
        let mut is_from_an_sdk = false;
        let mut is_of_core = written.prefix.is_none() && CORE_TYPES.contains_key(name);
        for file in HashSet::from([path, &root]) {
            let unit = self.unit(file)?;
            let prefix = written.prefix.as_deref().unwrap_or_default();
            is_of_core &= !unit.imports_core;
            let imports = unit.imports.get(prefix).into_iter().flatten();
            for import in imports.filter(|import| import.shows_type(name)) {
                let offered = self.offered(name, &import.uri, file, settings);
                if offered.declared.is_some() {
                    return offered.declared;
                }
                is_known &= offered.is_known;
                is_from_an_sdk |= offered.is_from_an_sdk;
            }
        }
        (is_of_core || is_known && is_from_an_sdk).then_some((root, Meaning::Class))
    }

    pub(super) fn is_never_null(
        &self,
        name: &str,
        prefix: Option<&str>,
        path: &Path,
        settings: &Settings,
    ) -> bool {
        let mut path = path.to_path_buf();
        let mut written = Written {
            prefix: prefix.map(str::to_owned),
            name: name.to_owned(),
        };
        for _ in 0..MOST_ALIASES {
            let Written { prefix, name } = written.clone();
            let key = (settings.scope().clone(), path.clone(), prefix, name);
            let declared = cached(&self.meanings, &key, || {
                self.declared(&written, &path, settings)
            });
            match declared {
                Some((_, Meaning::Class)) => return true,
                Some((file, Meaning::Alias(aliased))) => (path, written) = (file, aliased),
                Some((_, Meaning::CanBeNull)) | None => return false,
            }
        }
        false
    }

    fn owners_in(&self, folder: &Path, settings: &Settings) -> Owners {
        let mut owners = Owners::new();
        let entries = rasp_write::own_folder(folder).into_iter();
        let mut files: Vec<PathBuf> = entries
            .map(|entry| entry.path())
            .filter(|file| {
                file.extension()
                    .and_then(|extension| extension.to_str())
                    .is_some_and(crate::is_dart_extension)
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

    pub(super) fn prefixes(&self, path: &Path, settings: &Settings) -> Prefixes {
        let mut prefixes = Prefixes::new();
        let mut path = path.to_path_buf();
        let mut visited = HashSet::new();
        while visited.insert(path.clone())
            && let Some(unit) = self.unit(&path)
            && let Some(owner) = &unit.owner
            && let Some(library) = self.library_of(&path, owner, settings)
            && let Some(unit) = self.unit(&library)
        {
            for (prefix, imports) in &unit.imports {
                if !prefix.is_empty() {
                    let uris = prefixes.entry(prefix.clone()).or_default();
                    uris.extend(imports.iter().map(|import| import.uri.clone()));
                }
            }
            path = library;
        }
        prefixes
    }

    pub(super) fn imports(
        &self,
        name: &'static str,
        prefix: Option<&str>,
        source: &Source<'_>,
    ) -> Result<Answer> {
        let Some(root) = self.root_of(source.path, source.settings) else {
            return Ok(Answer::Unknown);
        };
        let mut answer = match prefix {
            Some(_) => Answer::No,
            None => self.library(&root, source.settings).declares(name),
        };
        if answer == Answer::Yes {
            return Ok(answer);
        }
        let mut hides_core = false;
        let mut shows_core = false;
        for path in HashSet::from([source.path, &root]) {
            let Some(unit) = self.unit(path) else {
                return Ok(Answer::Unknown);
            };
            hides_core |= unit.imports_core;
            let imports = unit.imports.get(prefix.unwrap_or_default());
            for import in imports.into_iter().flatten() {
                if !import.shows(name) {
                    continue;
                }
                shows_core |= import.uri == CORE;
                answer = answer.max(match source.settings.place(&import.uri, path) {
                    Place::Nowhere => Answer::No,
                    Place::Unknown => Answer::Unknown,
                    Place::Listed(names) => listed(names, name),
                    Place::File(path) => self.exports(name, path, source)?,
                });
                if answer == Answer::Yes {
                    return Ok(answer);
                }
            }
        }
        let is_of_core = name == PRINT || CORE_TYPES.contains_key(name);
        if hides_core && !shows_core && prefix.is_none() && is_of_core {
            return Ok(Answer::Yes);
        }
        Ok(answer)
    }

    fn own_answer(
        &self,
        name: &'static str,
        path: &Path,
        settings: &Settings,
    ) -> (Answer, Vec<PathBuf>) {
        let Some(unit) = self.unit(path) else {
            return (Answer::Unknown, Vec::new());
        };
        let mut answer = self.library(path, settings).declares(name);
        if answer == Answer::Yes {
            return (answer, Vec::new());
        }
        let mut exported = Vec::new();
        for export in unit.exports.iter().filter(|export| export.shows(name)) {
            match settings.place(&export.uri, path) {
                Place::Nowhere => {}
                Place::Unknown => answer = Answer::Unknown,
                Place::Listed(names) => answer = answer.max(listed(names, name)),
                Place::File(path) => exported.push(path),
            }
        }
        (answer, exported)
    }

    fn exports(&self, name: &'static str, path: PathBuf, source: &Source<'_>) -> Result<Answer> {
        let cache = (source.settings.scope().clone(), name);
        if let Some(known) = self.known(&cache, &path) {
            return Ok(known);
        }
        let mut importers: HashMap<PathBuf, Vec<PathBuf>> = HashMap::new();
        let mut answers = Answers::new();
        let mut open = vec![path.clone()];
        while let Some(path) = open.pop() {
            if source
                .deadline
                .is_some_and(|deadline| watched_time() >= deadline)
            {
                return Err(Error::TimedOut);
            }
            if answers.contains_key(&path) {
                continue;
            }
            let (answer, exported) = match self.known(&cache, &path) {
                Some(known) => (known, Vec::new()),
                None => self.own_answer(name, &path, source.settings),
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
        self.remember(cache, answers);
        Ok(answer)
    }

    fn known(&self, cache: &(Scope, &'static str), path: &Path) -> Option<Answer> {
        self.exporting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(cache)?
            .get(path)
            .copied()
    }

    fn remember(&self, cache: (Scope, &'static str), answers: Answers) {
        self.exporting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(cache)
            .or_default()
            .extend(answers);
    }

    pub fn core_names(&self, path: &Path) -> Option<CoreNames> {
        let unit = self.unit(path)?;
        let all = [PRINT].into_iter().chain(OBJECT_MEMBERS);
        let all: Vec<&str> = all.chain(CORE_TYPES.keys().copied()).collect();
        let shown = |export: &Link| {
            let shown = all.iter().copied().filter(|name| export.shows(name));
            (export.uri.clone(), shown.collect())
        };
        Some(CoreNames {
            declared: unit
                .declares
                .iter()
                .copied()
                .filter(|name| *name != LOWER)
                .collect(),
            exported: unit.exports.iter().map(shown).collect(),
        })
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
            source.push_str("class A {\n  A(_P a);\n  f() => this.toString();\n}\n");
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
            assert_eq!(unit.declares.contains("print"), declares, "{text}");
        }
    }

    #[test]
    fn a_library_gives_the_debug_mode_of_flutter_to_its_parts_and_importers() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let flutter = "'package:flutter/foundation.dart';\n";
        let call = "f() {\n  if (kDebugMode) print(1);\n}\n";
        write(
            root,
            &[
                ("pubspec.yaml", "name: app\n"),
                ("analysis_options.yaml", RULE),
                ("a.dart", &format!("import {flutter}part 'b.dart';\n")),
                ("b.dart", &format!("part of 'a.dart';\n{call}")),
                ("all.dart", "export 'some.dart';\n"),
                ("some.dart", &format!("export {flutter}")),
                ("c.dart", &format!("import 'all.dart';\n{call}")),
                (
                    "own.dart",
                    &format!("import {flutter}const kDebugMode = 1 > 0;\n"),
                ),
                ("d.dart", &format!("import 'own.dart';\n{call}")),
            ],
        );
        for (file, count) in [("b.dart", 0), ("c.dart", 0), ("d.dart", 1)] {
            let (found, _, _) = lint_and_fix(root, file);
            assert_eq!(found.len(), count, "{file}: {found:?}");
        }
    }

    fn lint_and_fix(root: &std::path::Path, file: &str) -> (Vec<&'static str>, bool, String) {
        let path = root.join(file);
        let source = std::fs::read_to_string(&path).unwrap();
        let settings = ConfigCache::default().settings(&path).unwrap();
        let options = &settings.options;
        let linted =
            crate::lint::lint(&source, &path, options, &settings, &Libraries::default()).unwrap();
        let fixed =
            crate::lint::fix(&source, &path, options, &settings, &Libraries::default()).unwrap();
        let rules = linted.findings.iter().map(|finding| finding.rule).collect();
        (rules, linted.uncertain.is_empty(), fixed)
    }

    #[test]
    fn a_canonical_path_gives_the_findings_and_fixes_of_a_plain_one() {
        let dir = tempfile::tempdir().unwrap();
        let canonical = dir.path().canonicalize().unwrap();
        let plain = dunce::canonicalize(dir.path()).unwrap();
        let rules = "always_use_package_imports, simple_directive_paths";
        write(
            &plain,
            &[
                ("pubspec.yaml", "name: app\nenvironment: {sdk: ^3.8.0}\n"),
                (
                    "analysis_options.yaml",
                    &format!("linter: {{rules: [{rules}]}}\n"),
                ),
                ("lib/a.dart", "import 'b.dart';\n"),
                ("lib/b.dart", ""),
                ("lib/p.dart", "part of '../bin/main.dart';\n"),
                ("bin/main.dart", "part '../lib/p.dart';\n"),
            ],
        );
        for (file, rule, fixed) in [
            (
                "lib/a.dart",
                "always_use_package_imports",
                Some("import 'package:app/b.dart';\n"),
            ),
            ("lib/p.dart", "simple_directive_paths", None),
        ] {
            let found = lint_and_fix(&plain, file);
            assert_eq!(found.0, [rule], "{file}");
            assert!(fixed.is_none_or(|fixed| fixed == found.2), "{}", found.2);
            assert_eq!(lint_and_fix(&canonical, file), found, "{file}");
        }
    }

    #[test]
    fn a_library_with_the_name_of_a_device_is_read_as_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let canonical = dir.path().canonicalize().unwrap();
        let plain = dunce::canonicalize(dir.path()).unwrap();
        write(
            &canonical,
            &[
                ("pubspec.yaml", "name: app\nenvironment: {sdk: ^3.8.0}\n"),
                (
                    "analysis_options.yaml",
                    "linter: {rules: [avoid_print, file_names]}\n",
                ),
                (
                    "nul.dart",
                    "library app;\n\npart 'P-x.dart';\n\nvoid print(Object? o) {}\n",
                ),
                ("P-x.dart", "part of app;\n\nf() {\n  print(1);\n}\n"),
            ],
        );
        for root in [&plain, &canonical] {
            let (rules, is_certain, _) = lint_and_fix(root, "P-x.dart");
            assert!(rules.is_empty(), "{rules:?}");
            assert!(is_certain);
        }
    }

    #[test]
    fn a_linted_file_with_the_name_of_a_device_keeps_its_findings() {
        let dir = tempfile::tempdir().unwrap();
        let canonical = dir.path().canonicalize().unwrap();
        for name in ["nul.dart", "conin$.dart", "CONOUT$.g.dart", "com¹.dart"] {
            write(
                &canonical,
                &[
                    ("analysis_options.yaml", "linter: {rules: [avoid_print]}\n"),
                    (name, "f() {\n  print(1);\n}\n"),
                ],
            );
            let (rules, is_certain, _) = lint_and_fix(&canonical, name);
            assert_eq!(rules, ["avoid_print"], "{name}");
            assert!(is_certain, "{name}");
        }
    }

    #[test]
    fn a_run_reads_every_file_once_and_only_for_rules_that_are_on() {
        assert_eq!(reads("avoid_print"), 60);
        assert_eq!(reads("unnecessary_new"), 0);
    }
}

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::Hash;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

#[derive(Clone)]
pub(super) struct Import {
    pub(super) line: usize,
    pub(super) name: String,
}

#[derive(Default)]
pub(super) struct Source {
    pub(super) imports: Vec<Import>,
    package: String,
    pub(super) message_set: bool,
    names: BTreeSet<String>,
    numbers: BTreeSet<String>,
    twice: BTreeSet<String>,
}

pub(super) struct Memo<K, V>(Mutex<HashMap<K, Arc<V>>>);

impl<K: Eq + Hash + Clone, V> Memo<K, V> {
    pub(super) fn new() -> Self {
        Self(Mutex::new(HashMap::new()))
    }

    pub(super) fn get(&self, key: &K, create: impl FnOnce() -> V) -> Arc<V> {
        let held = |held: &Mutex<HashMap<K, Arc<V>>>| {
            held.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get(key)
                .cloned()
        };
        held(&self.0).unwrap_or_else(|| {
            let made = Arc::new(create());
            Arc::clone(
                self.0
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .entry(key.clone())
                    .or_insert(made),
            )
        })
    }
}

#[derive(PartialEq, Eq)]
enum Token<'text> {
    Word(&'text str),
    Text(&'text str),
    Sign(char),
}

fn tokens(text: &str) -> Vec<(usize, Token<'_>)> {
    let mut tokens = Vec::new();
    let mut line = 1;
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let after = rest.get(first.len_utf8()..).unwrap_or("");
        let (length, token) = if rest.starts_with("//") {
            (rest.find('\n').unwrap_or(rest.len()), None)
        } else if rest.starts_with("/*") {
            let end = rest.get(2..).and_then(|rest| rest.find("*/"));
            (end.map_or(rest.len(), |end| end + 4), None)
        } else if matches!(first, '"' | '\'') {
            let mut escaped = false;
            let end = after.find(|c| {
                let ends = !escaped && (c == first || c == '\n');
                escaped = !escaped && c == '\\';
                ends
            });
            let end = end.unwrap_or(after.len());
            let closing = usize::from(after.get(end..).is_some_and(|rest| rest.starts_with(first)));
            (
                1 + end + closing,
                Some(Token::Text(after.get(..end).unwrap_or(""))),
            )
        } else if first.is_alphanumeric() || matches!(first, '_' | '.') {
            let end = rest
                .find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '.')))
                .unwrap_or(rest.len());
            (end, Some(Token::Word(rest.get(..end).unwrap_or(""))))
        } else if first.is_whitespace() || first == '\u{feff}' {
            (first.len_utf8(), None)
        } else {
            (first.len_utf8(), Some(Token::Sign(first)))
        };
        tokens.extend(token.map(|token| (line, token)));
        let (skipped, next) = rest.split_at_checked(length).unwrap_or((rest, ""));
        line += skipped.matches('\n').count();
        rest = next;
    }
    tokens
}

enum Block {
    Enum,
    Extend(String),
    Other,
}

fn number(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let (digits, radix) = lower
        .strip_prefix("0x")
        .map(|hex| (hex, 16))
        .or_else(|| Some((lower.strip_prefix('0')?, 8)))
        .filter(|(digits, _)| !digits.is_empty())
        .unwrap_or((&lower, 10));
    let parsed = u64::from_str_radix(digits, radix);
    parsed.map_or_else(|_| lower.clone(), |number| number.to_string())
}

pub(super) fn read(text: &str) -> Source {
    let mut source = Source::default();
    let mut names = Vec::new();
    let mut numbers = Vec::new();
    let mut blocks: Vec<Block> = Vec::new();
    let mut statement: Vec<Token<'_>> = Vec::new();
    let mut started = 1;
    for (line, token) in tokens(text) {
        let Token::Sign(sign @ ('{' | '}' | ';')) = token else {
            if statement.is_empty() {
                started = line;
            }
            statement.push(token);
            continue;
        };
        let words = match statement.as_slice() {
            [Token::Word("export" | "local"), rest @ ..]
                if matches!(rest, [Token::Word("message" | "enum"), ..]) =>
            {
                rest
            }
            words => words,
        };
        let mut opened = Block::Other;
        match (blocks.last(), words) {
            (None, [Token::Word("import"), rest @ ..]) => {
                let parts = rest.iter().filter_map(|part| match part {
                    Token::Text(text) => Some(*text),
                    _ => None,
                });
                if matches!(rest.last(), Some(Token::Text(_))) {
                    source.imports.push(Import {
                        line: started,
                        name: parts.collect(),
                    });
                }
            }
            (None, [Token::Word("package"), Token::Word(name)]) => {
                (*name).clone_into(&mut source.package);
            }
            (None, [Token::Word("enum"), Token::Word(name), ..]) if sign == '{' => {
                names.push((*name).to_owned());
                opened = Block::Enum;
            }
            (None, [Token::Word("message" | "service"), Token::Word(name), ..]) if sign == '{' => {
                names.push((*name).to_owned());
            }
            (_, [Token::Word("extend"), Token::Word(name), ..]) if sign == '{' => {
                opened = Block::Extend(name.trim_start_matches('.').to_owned());
            }
            (
                _,
                [
                    Token::Word("option"),
                    Token::Word("message_set_wire_format"),
                    Token::Sign('='),
                    Token::Word("true"),
                ],
            ) => source.message_set = true,
            (Some(Block::Enum), [Token::Word(name), Token::Sign('='), ..]) => {
                names.push((*name).to_owned());
            }
            (Some(Block::Extend(extended)), tokens) => {
                let at = tokens.iter().position(|token| *token == Token::Sign('='));
                let (before, after) = tokens.split_at(at.unwrap_or(0));
                if let (Some(Token::Word(name)), [_, Token::Word(value), ..]) =
                    (before.last(), after)
                {
                    numbers.push((extended.clone(), number(value)));
                    if blocks.len() == 1 {
                        names.push((*name).to_owned());
                    }
                }
            }
            _ => {}
        }
        match sign {
            '{' => blocks.push(opened),
            '}' => drop(blocks.pop()),
            _ => {}
        }
        statement.clear();
    }
    let package = &source.package;
    let numbers = numbers.into_iter().map(|(extended, number)| {
        if extended.contains('.') {
            format!("{extended}={number}")
        } else {
            format!("{package}.{extended}={number}")
        }
    });
    let declared = names.into_iter().map(|name| format!("{package}.{name}"));
    for name in declared {
        if !source.names.insert(name.clone()) {
            _ = source.twice.insert(name);
        }
    }
    for number in numbers {
        if !source.numbers.insert(number.clone()) {
            _ = source.twice.insert(number);
        }
    }
    source
}

impl Source {
    pub(super) fn package_or_none(&self) -> &str {
        &self.package
    }

    pub(super) fn package(&self) -> Option<&str> {
        Some(self.package.as_str()).filter(|package| !package.is_empty())
    }

    pub(super) fn declares_as_well(&self, other: &Self, named: &str) -> bool {
        let shares = |own: &BTreeSet<String>, others: &BTreeSet<String>| {
            own.intersection(others).any(|name| is_named(name, named))
        };
        shares(&self.names, &other.names)
            || !self.names.is_disjoint(&other.names) && shares(&self.numbers, &other.numbers)
    }

    pub(super) fn declares(&self, name: &str) -> bool {
        self.names.contains(name)
    }

    pub(super) fn declares_named(&self, named: &str) -> bool {
        let mut own = self.names.iter().chain(&self.numbers);
        own.any(|name| is_named(name, named))
    }

    pub(super) fn shares(&self, other: &Self, named: &str) -> bool {
        let both = |one: &BTreeSet<String>, two: &BTreeSet<String>| {
            let mut shared = one.intersection(two);
            shared.any(|name| is_named(name, named))
        };
        both(&self.names, &other.names) || both(&self.numbers, &other.numbers)
    }

    pub(super) fn imports_itself_as(&self, import: &str) -> bool {
        self.imports.iter().any(|own| own.name == import)
    }

    pub(super) fn is_inside(&self, package: &str) -> bool {
        self.package
            .strip_prefix(package)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
    }

    pub(super) fn declares_twice(&self, named: &str) -> bool {
        self.twice.iter().any(|name| is_named(name, named))
    }

    pub(super) fn names(&self) -> impl Iterator<Item = &str> {
        self.names.iter().map(String::as_str)
    }
}

fn is_named(name: &str, named: &str) -> bool {
    name.strip_suffix(named)
        .is_some_and(|before| before.ends_with(['.', '=']))
}

pub(super) type Sources = BTreeMap<PathBuf, Arc<Source>>;

#[derive(Default)]
struct Apart {
    files: Vec<String>,
    names: HashMap<String, PathBuf>,
}

impl Apart {
    fn takes(&self, sources: &Sources) -> bool {
        sources.iter().all(|(path, source)| {
            source.names.iter().all(|name| {
                self.names
                    .get(name)
                    .is_none_or(|held| held == path || held.parent() == path.parent())
            })
        })
    }

    fn add(&mut self, files: Vec<String>, sources: &Sources) {
        for (path, source) in sources {
            for name in &source.names {
                _ = self
                    .names
                    .entry(name.clone())
                    .or_insert_with(|| path.clone());
            }
        }
        self.files.extend(files);
    }
}

pub(super) struct Runs {
    pub(super) apart: Vec<Vec<String>>,
    pub(super) clashing: Vec<([PathBuf; 2], Vec<String>)>,
}

fn clash(sources: &Sources) -> Option<[PathBuf; 2]> {
    let mut held: HashMap<&str, &Path> = HashMap::new();
    sources.iter().find_map(|(path, source)| {
        source.names.iter().find_map(|name| {
            let first = *held.entry(name).or_insert(path);
            (first.parent() != path.parent()).then(|| [first.to_path_buf(), path.clone()])
        })
    })
}

pub(super) fn apart(files: Vec<String>, mut closure: impl FnMut(&str) -> Sources) -> Runs {
    let mut clashing: BTreeMap<[PathBuf; 2], Vec<String>> = BTreeMap::new();
    let mut folders: BTreeMap<PathBuf, Vec<(String, Sources)>> = BTreeMap::new();
    for file in files {
        let sources = closure(&file);
        if let Some(pair) = clash(&sources) {
            clashing.entry(pair).or_default().push(file);
            continue;
        }
        let folder = Path::new(&file).parent().unwrap_or_else(|| Path::new(""));
        let folder = folder.to_path_buf();
        folders.entry(folder).or_default().push((file, sources));
    }
    let mut groups: Vec<Apart> = Vec::new();
    let mut add = |files: Vec<String>, sources: &Sources| {
        let at = groups.iter().position(|group| group.takes(sources));
        if let Some(group) = at.and_then(|at| groups.get_mut(at)) {
            group.add(files, sources);
            return;
        }
        let mut group = Apart::default();
        group.add(files, sources);
        groups.push(group);
    };
    for folder in folders.into_values() {
        let all: Sources = folder
            .iter()
            .flat_map(|(_, sources)| sources.clone())
            .collect();
        if clash(&all).is_none() {
            add(folder.into_iter().map(|(file, _)| file).collect(), &all);
            continue;
        }
        for (file, sources) in folder {
            add(vec![file], &sources);
        }
    }
    Runs {
        apart: groups.into_iter().map(|group| group.files).collect(),
        clashing: clashing.into_iter().collect(),
    }
}

pub(super) fn stays_inside(import: &str) -> bool {
    let parts: Option<Vec<&str>> = Path::new(import)
        .components()
        .map(|part| match part {
            std::path::Component::Normal(part) => part.to_str(),
            _ => None,
        })
        .collect();
    parts.is_some_and(|parts| !parts.is_empty() && parts.join("/") == import)
}

#[cfg(test)]
mod tests {
    use super::{read, stays_inside};

    #[test]
    fn a_source_names_its_imports_and_what_it_declares() {
        let source = read(concat!(
            "\u{feff}syntax = \"proto3\"; package a.b;\r\n",
            "/* import \"no/one.proto\";\n*/ import public \"x/y.proto\"; import 'z.proto';\r\n",
            "// import \"no/two.proto\";\n",
            "message M { option (o) = { a: \"}\" }; enum Inner { IN = 0; } M m = 1; }\n",
            "enum E { option allow_alias = true; ZERO = 0 [(o) = { b: 1 }]; ONE = 1; }\n",
            "extend .google.protobuf.FileOptions { string s = 0x1F5; }\n",
            "message N { extend google.protobuf.EnumOptions { string t = 0502; } }\n",
            "export message X {} local enum L { LOW = 0; }\n",
            "service S { rpc R (M) returns (M) {} }",
        ));
        let imports: Vec<(usize, &str)> = source
            .imports
            .iter()
            .map(|import| (import.line, import.name.as_str()))
            .collect();
        assert_eq!(imports, [(3, "x/y.proto"), (3, "z.proto")]);
        assert_eq!(source.package(), Some("a.b"));
        assert_eq!(
            source.names.iter().map(String::as_str).collect::<Vec<_>>(),
            [
                "a.b.E", "a.b.L", "a.b.LOW", "a.b.M", "a.b.N", "a.b.ONE", "a.b.S", "a.b.X",
                "a.b.ZERO", "a.b.s",
            ]
        );
        assert_eq!(
            source
                .numbers
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            [
                "google.protobuf.EnumOptions=322",
                "google.protobuf.FileOptions=501",
            ]
        );
    }

    #[test]
    fn names_that_a_file_declares_twice_or_shares_are_told_apart() {
        let one = read(concat!(
            "package a; message M {} enum E { M = 0; }",
            "extend Foo { string same = 7; } message N { extend Foo { string in = 7; } }",
        ));
        let two = read("package a; extend Foo { string same = 8; }");
        let other = read("package b; extend Foo { string more = 7; }");
        assert!(one.declares_twice("M"));
        assert!(one.declares_twice("7"));
        assert!(!one.declares_twice("same"));
        assert!(!one.declares_twice("E"));
        assert!(one.declares_as_well(&two, "same"));
        assert!(!one.declares_as_well(&two, "ame"));
        assert!(!one.declares_as_well(&other, "7"));
        let same = read("package a; extend Foo { string more = 7; }");
        assert!(!one.declares_as_well(&same, "7"));
        let copy = read("package a; extend Foo { string same = 7; }");
        assert!(one.declares_as_well(&copy, "7"));
    }

    #[test]
    fn an_import_in_several_strings_is_one_name() {
        let source = read("import \"a/\" 'b/' /* c */\n\"d.proto\"; import public \"e.proto\";");
        let names: Vec<&str> = source.imports.iter().map(|one| &*one.name).collect();
        assert_eq!(names, ["a/b/d.proto", "e.proto"]);
        assert!(source.imports_itself_as("e.proto"));
        assert!(!source.imports_itself_as("d.proto"));
    }

    #[test]
    fn broken_text_is_read_to_its_end() {
        for text in [
            "",
            "/*",
            "\"",
            "message {",
            "}}}};",
            "import",
            "import weak",
            "enum 日本 { 日 =",
        ] {
            assert!(read(text).imports.is_empty(), "{text}");
        }
    }

    #[test]
    fn an_import_that_leaves_its_root_is_not_followed() {
        for import in ["a.proto", "a/b c/größe.proto", "..a/b.proto"] {
            assert!(stays_inside(import), "{import}");
        }
        for import in [
            "",
            "../a.proto",
            "a/../../b.proto",
            "/a.proto",
            "./a.proto",
            "a//b.proto",
            "a/",
        ] {
            assert!(!stays_inside(import), "{import}");
        }
    }
}

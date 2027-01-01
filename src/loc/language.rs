use std::fmt;
use std::io::Read;
use std::path::Path;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::script::ScriptKind;

#[derive(Debug)]
pub(crate) struct Definition {
    pub(crate) key: &'static str,
    pub(crate) name: &'static str,
    pub(crate) line_comments: &'static [&'static str],
    pub(crate) multi_line_comments: &'static [(&'static str, &'static str)],
    pub(crate) nested_comments: &'static [(&'static str, &'static str)],
    pub(crate) any_multi_line_comments: &'static [(&'static str, &'static str)],
    pub(crate) quotes: &'static [(&'static str, &'static str)],
    pub(crate) verbatim_quotes: &'static [(&'static str, &'static str)],
    pub(crate) doc_quotes: &'static [(&'static str, &'static str)],
    pub(crate) important_syntax: &'static [&'static str],
    pub(crate) nested: bool,
    pub(crate) literate: bool,
    pub(crate) extensions: &'static [&'static str],
}

pub(crate) static LANGUAGES: &[Definition] = include!(concat!(env!("OUT_DIR"), "/languages.rs"));

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct Lang(u16);

include!(concat!(env!("OUT_DIR"), "/language_lookup.rs"));

fn find(table: &[(&str, u16)], name: &str) -> Option<Lang> {
    let at = table
        .binary_search_by(|(known, _)| (*known).cmp(name))
        .ok()?;
    table.get(at).map(|(_, lang)| Lang(*lang))
}

fn first(table: &[(&str, u16)], wanted: impl Fn(&str) -> bool) -> Option<Lang> {
    table
        .iter()
        .find(|(known, _)| wanted(known))
        .map(|(_, lang)| Lang(*lang))
}

impl Lang {
    pub(crate) fn all() -> impl Iterator<Item = Self> {
        (0..LANGUAGES.len()).filter_map(|i| u16::try_from(i).ok().map(Self))
    }

    pub(crate) fn def(self) -> &'static Definition {
        LANGUAGES
            .get(usize::from(self.0))
            .unwrap_or(&FALLBACK_DEFINITION)
    }

    pub(crate) const fn index(self) -> usize {
        self.0 as usize
    }

    pub(crate) fn name(self) -> &'static str {
        self.def().name
    }

    pub(crate) fn key(key: &str) -> Option<Self> {
        find(KEYS, key)
    }

    pub(crate) fn named(key: &str) -> Self {
        Self::key(key).unwrap_or(Self(0))
    }

    pub(crate) fn from_name(name: &str) -> Option<Self> {
        find(NAMES, name)
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        find(LOWER_NAMES, &text.to_lowercase())
    }

    pub(crate) fn from_extension(ext: &str) -> Option<Self> {
        find(EXTENSIONS, ext)
    }

    pub(crate) fn from_mime(mime: &str) -> Option<Self> {
        find(MIMES, mime)
    }

    pub(crate) fn from_path(path: &Path) -> Option<Self> {
        if let Some(file_name) = path.file_name() {
            let file_name = file_name.to_string_lossy().to_lowercase();
            let by_name = find(FILENAMES, &file_name)
                .or_else(|| first(PATH_SUFFIXES, |end| file_name.ends_with(end)));
            if by_name.is_some() {
                return by_name;
            }
        }
        path.extension().map_or_else(
            || Self::from_shebang(path).or_else(|| Self::from_program(path)),
            |ext| Self::from_extension(&ext.to_string_lossy().to_lowercase()),
        )
    }

    pub(crate) fn from_shebang(path: &Path) -> Option<Self> {
        let mut buf = [0_u8; 128];
        let read = rasp_write::once_let_go(path, || std::fs::File::open(path)?.read(&mut buf));
        let len = read.ok()?;
        let head = buf.get(..len)?;
        let line = head.split(|b| *b == b'\n').next()?;
        let line = std::str::from_utf8(line).ok()?;
        let mut words = line.split_whitespace();
        let word = words.next()?;
        let lang = find(SHEBANGS, word);
        if lang.is_some() {
            return lang;
        }
        if word != "#!/usr/bin/env" {
            return None;
        }
        let program = words.next()?;
        first(ENVS, |env| program.starts_with(env))
    }

    fn from_program(path: &Path) -> Option<Self> {
        Self::from_extension(match ScriptKind::of_file(path)? {
            ScriptKind::Shell => "sh",
            ScriptKind::Python => "py",
            ScriptKind::Ruby => "rb",
            ScriptKind::JavaScript => "js",
            ScriptKind::Php => "php",
        })
    }
}

static FALLBACK_DEFINITION: Definition = Definition {
    key: "",
    name: "",
    line_comments: &[],
    multi_line_comments: &[],
    nested_comments: &[],
    any_multi_line_comments: &[],
    quotes: &[],
    verbatim_quotes: &[],
    doc_quotes: &[],
    important_syntax: &[],
    nested: false,
    literate: false,
    extensions: &[],
};

impl fmt::Display for Lang {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl Serialize for Lang {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.name())
    }
}

impl<'de> Deserialize<'de> for Lang {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::from_name(&text)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown language `{text}`")))
    }
}

impl JsonSchema for Lang {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Language".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        let names: std::collections::BTreeSet<&str> = LANGUAGES
            .iter()
            .flat_map(|def| [def.name, def.key])
            .collect();
        json_schema!({ "type": "string", "enum": names })
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{
        EXTENSIONS, FILENAMES, KEYS, LANGUAGES, LOWER_NAMES, Lang, MIMES, NAMES, SHEBANGS,
    };

    #[test]
    fn table_is_sorted_by_key() {
        assert!(
            LANGUAGES.windows(2).all(|w| w[0].key < w[1].key),
            "keys sorted"
        );
        assert!(LANGUAGES.len() > 300, "every tokei language");
    }

    #[test]
    fn a_name_that_several_languages_share_finds_the_first() {
        type Names = fn(&super::Definition) -> &[&'static str];
        type Find = fn(&str) -> Option<Lang>;
        let tables: [(Names, Find); 2] = [
            (|def| def.extensions, Lang::from_extension),
            (|def| std::slice::from_ref(&def.key), Lang::key),
        ];
        for (names, find) in tables {
            for name in LANGUAGES.iter().flat_map(names) {
                let first = Lang::all().find(|lang| names(lang.def()).contains(name));
                assert_eq!(find(name), first, "{name}");
            }
        }
        for lang in Lang::all() {
            let first = |wanted: &dyn Fn(&super::Definition) -> bool| {
                Lang::all().find(|lang| wanted(lang.def()))
            };
            let name = lang.name();
            assert_eq!(
                Lang::from_name(name),
                first(&|def| def.name == name || def.key == name),
                "{name}"
            );
            let lower = name.to_lowercase();
            assert_eq!(
                Lang::parse(name),
                first(&|def| def.name.to_lowercase() == lower),
                "{name}"
            );
        }
    }

    #[test]
    fn every_searched_table_is_sorted() {
        for table in [
            EXTENSIONS,
            FILENAMES,
            MIMES,
            SHEBANGS,
            KEYS,
            NAMES,
            LOWER_NAMES,
        ] {
            assert!(table.len() > 5);
            assert!(table.is_sorted_by(|one, two| one.0 < two.0));
            assert!(
                table
                    .iter()
                    .all(|(_, at)| usize::from(*at) < LANGUAGES.len())
            );
        }
    }

    #[test]
    fn detects_by_name_suffix_and_extension() {
        let lang = |p: &str| Lang::from_path(Path::new(p)).map(Lang::name);
        assert_eq!(lang("src/main.rs"), Some("Rust"), "extension");
        assert_eq!(lang("Dockerfile"), Some("Dockerfile"), "filename");
        assert_eq!(lang("x.TSX"), Some("TSX"), "case");
        assert_eq!(lang("x.unknownext"), None, "unknown");
        assert_eq!(
            Lang::parse("c++").map(Lang::name),
            Some("C++"),
            "lower name"
        );
        assert_eq!(Lang::from_name("Cpp").map(Lang::name), Some("C++"), "key");
    }
}

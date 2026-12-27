use std::collections::BTreeSet;

use super::super::tree::Kind;
use super::filters::{Files, no_files};
use super::modules::Reader;
use super::pattern::Pattern;

pub struct Options<'m> {
    properties: &'m [(String, String)],
    used: BTreeSet<&'static str>,
    wrong: Vec<String>,
    reader: Option<Reader>,
    files: Files<'m>,
}

#[derive(Debug, Clone, Default)]
pub struct Kinds(Vec<Kind>);

impl Kinds {
    pub fn has(&self, kind: Kind) -> bool {
        self.0.contains(&kind)
    }

    pub fn all(&self) -> &[Kind] {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl<'m> Options<'m> {
    pub fn new(properties: &'m [(String, String)]) -> Self {
        Self::with_files(properties, &no_files)
    }

    pub fn with_files(properties: &'m [(String, String)], files: Files<'m>) -> Self {
        Self {
            properties,
            used: BTreeSet::new(),
            wrong: Vec::new(),
            reader: None,
            files,
        }
    }

    pub fn given(&mut self, name: &'static str) -> Option<&'m str> {
        _ = self.used.insert(name);
        self.properties
            .iter()
            .rev()
            .find(|(known, _)| known.trim() == name)
            .map(|(_, value)| value.as_str())
    }

    pub fn refuse(&mut self, name: &str) {
        self.wrong.push(name.to_owned());
    }

    pub fn text(&mut self, name: &'static str, default: &'static str) -> &'m str {
        self.given(name).unwrap_or(default)
    }

    pub fn file(&mut self, name: &'static str) -> Option<String> {
        let path = self.given(name)?;
        let text = self.read(path);
        if text.is_none() {
            self.refuse(name);
        }
        text
    }

    pub fn read(&self, path: &str) -> Option<String> {
        (self.files)(path).ok()
    }

    pub fn flag(&mut self, name: &'static str, default: bool) -> bool {
        match self.given(name).map(str::trim) {
            None => default,
            Some("true") => true,
            Some("false") => false,
            Some(_) => {
                self.refuse(name);
                default
            }
        }
    }

    pub fn number(&mut self, name: &'static str, default: usize) -> usize {
        let Some(value) = self.given(name) else {
            return default;
        };
        let number = value.trim().parse::<i32>().ok();
        number
            .and_then(|number| usize::try_from(number).ok())
            .unwrap_or_else(|| {
                self.refuse(name);
                default
            })
    }

    pub fn java_version(&mut self, name: &'static str, default: usize) -> usize {
        let Some(value) = self.given(name) else {
            return default;
        };
        let value = value.trim();
        let value = value.strip_prefix("1.").unwrap_or(value);
        value.parse().unwrap_or_else(|_| {
            self.refuse(name);
            default
        })
    }

    pub fn words(&mut self, name: &'static str, default: &'static str) -> Vec<String> {
        let words = self.text(name, default).split(',').map(str::trim);
        words
            .filter(|word| !word.is_empty())
            .map(str::to_owned)
            .collect()
    }

    pub fn pattern(&mut self, name: &'static str, default: &'static str) -> Pattern {
        let text = self.text(name, default);
        self.compile(name, text)
    }

    pub fn pattern_with(
        &mut self,
        name: &'static str,
        default: &'static str,
        flags: &str,
    ) -> Pattern {
        let text = self.text(name, default);
        Pattern::with(text, flags).unwrap_or_else(|| {
            self.refuse(name);
            Pattern::default()
        })
    }

    pub fn optional_pattern(&mut self, name: &'static str) -> Option<Pattern> {
        let text = self.given(name)?;
        Some(self.compile(name, text))
    }

    pub fn patterns(&mut self, name: &'static str, default: &'static str) -> Vec<Pattern> {
        let words = self.words(name, default);
        words.iter().map(|text| self.compile(name, text)).collect()
    }

    pub fn compile(&mut self, name: &'static str, text: &str) -> Pattern {
        Pattern::new(text).unwrap_or_else(|| {
            self.refuse(name);
            Pattern::default()
        })
    }

    pub fn choice<T: Copy>(&mut self, name: &'static str, default: T, choices: &[(&str, T)]) -> T {
        self.chosen(name, default, choices, str::eq_ignore_ascii_case)
    }

    pub fn exact_choice<T: Copy>(
        &mut self,
        name: &'static str,
        default: T,
        choices: &[(&str, T)],
    ) -> T {
        self.chosen(name, default, choices, |choice, value| choice == value)
    }

    fn chosen<T: Copy>(
        &mut self,
        name: &'static str,
        default: T,
        choices: &[(&str, T)],
        is_same: fn(&str, &str) -> bool,
    ) -> T {
        let Some(value) = self.given(name) else {
            return default;
        };
        let value = value.trim();
        let chosen = choices.iter().find(|(choice, _)| is_same(choice, value));
        chosen.map_or_else(
            || {
                self.refuse(name);
                default
            },
            |(_, chosen)| *chosen,
        )
    }

    pub fn tokens(&mut self, default: &[Kind], more: &[Kind]) -> Kinds {
        self.kinds("tokens", default, more)
    }

    pub fn kinds(&mut self, name: &'static str, default: &[Kind], more: &[Kind]) -> Kinds {
        let Some(value) = self.given(name) else {
            return Kinds(default.to_vec());
        };
        let mut kinds = Vec::new();
        for word in value
            .split(',')
            .map(str::trim)
            .filter(|word| !word.is_empty())
        {
            match Kind::parse(word) {
                Some(kind) if default.contains(&kind) || more.contains(&kind) => kinds.push(kind),
                _ => self.refuse(name),
            }
        }
        if kinds.is_empty() {
            kinds.extend(default);
        }
        Kinds(kinds)
    }

    pub fn reads(&mut self, reader: Reader) {
        self.reader = Some(reader);
    }

    pub fn reader(&mut self) -> Option<Reader> {
        self.reader.take()
    }

    pub fn any_kinds(&mut self, name: &'static str, default: &'static str) -> Kinds {
        let words = self.words(name, default);
        let kinds = words.iter().filter_map(|word| {
            let kind = Kind::parse(word);
            if kind.is_none() {
                self.refuse(name);
            }
            kind
        });
        Kinds(kinds.collect())
    }

    pub fn unknown(self) -> Vec<String> {
        let given = self.properties.iter();
        let mut unknown: Vec<String> = given
            .filter(|(name, value)| !self.used.contains(name.trim()) || value.contains("${"))
            .map(|(name, _)| name.clone())
            .collect();
        unknown.extend(self.wrong);
        unknown.sort();
        unknown.dedup();
        unknown
    }
}

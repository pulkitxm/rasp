use std::cmp::Ordering;
use std::path::Path;
use std::sync::LazyLock;

use indexmap::IndexMap;
use regex::Regex;

use super::yaml::re;

const VERSION: &str = r"[0-9]+(?:\.[0-9a-zA-Z]+)*(?:-[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?";

#[derive(Clone, Debug)]
pub struct GemVersion {
    text: String,
    segments: Vec<Segment>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Segment {
    Number(u64),
    Letters(String),
}

impl GemVersion {
    pub fn parse(text: &str) -> Option<Self> {
        static PATTERN: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^\s*(?:{VERSION})?\s*$")));
        if !PATTERN.is_match(text) {
            return None;
        }
        let text = text.trim();
        let text = if text.is_empty() { "0" } else { text };
        Some(Self::from_valid(text.replace('-', ".pre.")))
    }

    fn from_valid(text: String) -> Self {
        static PART: LazyLock<Regex> = LazyLock::new(|| re("[0-9]+|[a-zA-Z]+"));
        let segments = PART
            .find_iter(&text)
            .map(|part| {
                part.as_str().parse().map_or_else(
                    |_| Segment::Letters(part.as_str().to_owned()),
                    Segment::Number,
                )
            })
            .collect();
        Self { text, segments }
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    fn numbers(&self) -> Vec<u64> {
        self.segments
            .iter()
            .map_while(|segment| match segment {
                Segment::Number(number) => Some(*number),
                Segment::Letters(_) => None,
            })
            .collect()
    }

    fn from_numbers(numbers: &[u64]) -> Self {
        Self::from_valid(
            numbers
                .iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join("."),
        )
    }

    pub fn is_prerelease(&self) -> bool {
        self.segments
            .iter()
            .any(|segment| matches!(segment, Segment::Letters(_)))
    }

    pub fn release(&self) -> Self {
        if self.is_prerelease() {
            Self::from_numbers(&self.numbers())
        } else {
            self.clone()
        }
    }

    fn bump(&self) -> Self {
        let mut numbers = self.numbers();
        if numbers.len() > 1 {
            numbers.pop();
        }
        if let Some(last) = numbers.last_mut() {
            *last += 1;
        }
        Self::from_numbers(&numbers)
    }

    fn canonical(&self) -> Vec<&Segment> {
        let zero = Segment::Number(0);
        let mut out: Vec<&Segment> = Vec::new();
        let first_letters = self
            .segments
            .iter()
            .position(|segment| matches!(segment, Segment::Letters(_)));
        for (index, segment) in self.segments.iter().enumerate() {
            if first_letters == Some(index) {
                while out.last() == Some(&&zero) {
                    out.pop();
                }
            }
            out.push(segment);
        }
        while out.last() == Some(&&zero) {
            out.pop();
        }
        out
    }
}

impl PartialEq for GemVersion {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for GemVersion {}

impl PartialOrd for GemVersion {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for GemVersion {
    fn cmp(&self, other: &Self) -> Ordering {
        let (left, right) = (self.canonical(), other.canonical());
        let zero = Segment::Number(0);
        for index in 0..left.len().max(right.len()) {
            let a = left.get(index).copied().unwrap_or(&zero);
            let b = right.get(index).copied().unwrap_or(&zero);
            let order = match (a, b) {
                (Segment::Number(a), Segment::Number(b)) => a.cmp(b),
                (Segment::Letters(a), Segment::Letters(b)) => a.cmp(b),
                (Segment::Letters(_), Segment::Number(_)) => Ordering::Less,
                (Segment::Number(_), Segment::Letters(_)) => Ordering::Greater,
            };
            if order != Ordering::Equal {
                return order;
            }
        }
        Ordering::Equal
    }
}

pub(super) struct Requirement(Vec<(String, GemVersion)>);

impl Requirement {
    pub(super) fn parse(parts: &[String]) -> Option<Self> {
        static PATTERN: LazyLock<Regex> =
            LazyLock::new(|| re(&format!(r"^\s*(=|!=|>=|<=|~>|>|<)?\s*({VERSION})\s*$")));
        parts
            .iter()
            .map(|part| {
                let captures = PATTERN.captures(part)?;
                let operator = captures.get(1).map_or("=", |m| m.as_str());
                Some((operator.to_owned(), GemVersion::parse(&captures[2])?))
            })
            .collect::<Option<_>>()
            .map(Self)
    }

    pub(super) fn satisfied_by(&self, version: &GemVersion) -> bool {
        self.0
            .iter()
            .all(|(operator, wanted)| match operator.as_str() {
                "=" => version == wanted,
                "!=" => version != wanted,
                ">" => version > wanted,
                "<" => version < wanted,
                ">=" => version >= wanted,
                "<=" => version <= wanted,
                _ => version >= wanted && version.release() < wanted.bump(),
            })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GemSource {
    Rubygems,
    Path(String),
    Git { remote: String, revision: String },
}

#[derive(Clone, Debug)]
pub struct LockedGem {
    pub version: GemVersion,
    pub source: GemSource,
}

impl LockedGem {
    pub fn is_local(&self) -> bool {
        matches!(self.source, GemSource::Path(_))
    }
}

pub type Lockfile = IndexMap<String, LockedGem>;

pub(super) fn parse_lockfile(text: &str) -> Option<Lockfile> {
    static OPTION: LazyLock<Regex> = LazyLock::new(|| re("^  ([a-zA-Z]+): (.*)$"));
    static SPEC: LazyLock<Regex> =
        LazyLock::new(|| re(r"^ {4}([^ ].*?)(?: \(([^-]*)(?:-(.*))?\))?(!)?(?: ([^ ]+))?$"));
    if ["<<<<<<<", "=======", ">>>>>>>", "|||||||"]
        .iter()
        .any(|mark| text.contains(mark))
    {
        return None;
    }
    let mut section = "";
    let mut remote = String::new();
    let mut revision = String::new();
    let mut gems: Vec<(String, String, LockedGem)> = Vec::new();
    for line in text.lines() {
        if matches!(line, "GIT" | "GEM" | "PATH" | "PLUGIN SOURCE") {
            section = line;
            remote.clear();
            revision.clear();
        } else if line.starts_with(|c: char| !c.is_whitespace()) {
            section = "";
        } else if section.is_empty() {
        } else if let Some(option) = OPTION.captures(line) {
            match &option[1] {
                "remote" => remote = option[2].to_owned(),
                "revision" => revision = option[2].to_owned(),
                _ => {}
            }
        } else if let Some(spec) = SPEC.captures(line) {
            let version = GemVersion::parse(spec.get(2).map_or("", |m| m.as_str()))?;
            let source = match section {
                "PATH" => GemSource::Path(remote.clone()),
                "GIT" => GemSource::Git {
                    remote: remote.clone(),
                    revision: revision.clone(),
                },
                _ => GemSource::Rubygems,
            };
            let mut full_name = format!("{}-{}", &spec[1], version.as_str());
            if let Some(platform) = spec.get(3) {
                full_name.push('-');
                full_name.push_str(platform.as_str());
            }
            gems.push((full_name, spec[1].to_owned(), LockedGem { version, source }));
        }
    }
    gems.sort_by(|a, b| a.0.cmp(&b.0));
    Some(gems.into_iter().map(|(_, name, gem)| (name, gem)).collect())
}

pub(super) struct GemDirs<'a> {
    pub(super) gem_paths: &'a [String],
    pub(super) bundle_paths: &'a [String],
}

impl GemDirs<'_> {
    pub(super) fn locate(&self, name: &str, locked: Option<(&LockedGem, &str)>) -> Option<String> {
        if let Some((gem, lock_dir)) = locked {
            match &gem.source {
                GemSource::Path(remote) => {
                    let dir = super::path::expand(remote, lock_dir);
                    if Path::new(&dir).is_dir() {
                        return Some(dir);
                    }
                }
                GemSource::Git { remote, revision } => {
                    let short = revision.get(..12).unwrap_or(revision);
                    let repository = super::path::basename(remote).trim_end_matches(".git");
                    let found = self
                        .roots()
                        .map(|root| format!("{root}/bundler/gems/{repository}-{short}"))
                        .find(|dir| Path::new(dir).is_dir());
                    if found.is_some() {
                        return found;
                    }
                }
                GemSource::Rubygems => {
                    let found = self
                        .installed(name)
                        .into_iter()
                        .find(|(version, _)| version.as_str() == gem.version.as_str());
                    if let Some((_, dir)) = found {
                        return Some(dir);
                    }
                }
            }
        }
        self.installed(name)
            .into_iter()
            .max_by(|a, b| a.0.cmp(&b.0))
            .map(|(_, dir)| dir)
    }

    fn roots(&self) -> impl Iterator<Item = &String> {
        self.bundle_paths.iter().chain(self.gem_paths)
    }

    fn installed(&self, name: &str) -> Vec<(GemVersion, String)> {
        let mut found = Vec::new();
        for root in self.roots() {
            let gems = format!("{root}/gems");
            for entry in super::path::names(&gems) {
                let Some(rest) = entry
                    .strip_prefix(name)
                    .and_then(|rest| rest.strip_prefix('-'))
                else {
                    continue;
                };
                let number = rest.split('-').next().unwrap_or(rest);
                let specification = format!("{root}/specifications/{entry}.gemspec");
                if rest.starts_with(|c: char| c.is_ascii_digit())
                    && Path::new(&specification).is_file()
                    && let Some(version) = GemVersion::parse(number)
                {
                    found.push((version, format!("{gems}/{entry}")));
                }
            }
        }
        found
    }
}

use std::path::{Component, Path, PathBuf};

use globset::{GlobBuilder, GlobMatcher};
use regex::Regex;

use super::decode::{DecodeError, Decoder};
use super::go::quote;
use super::go_regex;
use super::yaml::{Kind, NodeId, load};

#[derive(Debug)]
struct PathConfig {
    glob: GlobMatcher,
    ignore: Vec<Regex>,
}

#[derive(Debug, Default)]
pub(crate) struct Config {
    pub(crate) labels: Vec<String>,
    pub(crate) variables: Option<Vec<String>>,
    paths: Vec<PathConfig>,
}

#[derive(Debug, Clone, Default)]
pub struct Settings {
    pub labels: Vec<String>,
    pub variables: Option<Vec<String>>,
    pub ignore: Vec<(String, Vec<String>)>,
}

impl Settings {
    pub fn check(&self) -> Result<(), String> {
        self.config().map(drop)
    }

    fn config(&self) -> Result<Config, String> {
        let mut room = go_regex::ROOM;
        let paths = self
            .ignore
            .iter()
            .map(|(pattern, ignore)| {
                let ignore = ignore
                    .iter()
                    .map(|text| {
                        go_regex::compile(text, &mut room).map_err(|reason| {
                            format!("invalid regular expression {}: {reason}", quote(text))
                        })
                    })
                    .collect::<Result<_, _>>()?;
                Ok(PathConfig {
                    glob: glob(pattern)
                        .ok_or_else(|| format!("invalid glob pattern {}", quote(pattern)))?,
                    ignore,
                })
            })
            .collect::<Result<_, String>>()?;
        Ok(Config {
            labels: self.labels.clone(),
            variables: self.variables.clone(),
            paths,
        })
    }
}

fn glob(pattern: &str) -> Option<GlobMatcher> {
    let glob = GlobBuilder::new(pattern)
        .literal_separator(true)
        .backslash_escape(true)
        .empty_alternates(true)
        .build();
    glob.ok().map(|glob| glob.compile_matcher())
}

#[derive(Debug)]
pub struct Project {
    pub(crate) root: PathBuf,
    pub(crate) config: Option<Config>,
}

pub(crate) fn clean(path: &Path) -> PathBuf {
    let mut cleaned = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir if cleaned.file_name().is_some() => _ = cleaned.pop(),
            Component::ParentDir if cleaned.has_root() => {}
            part => cleaned.push(part),
        }
    }
    cleaned
}

pub(crate) fn describe_io_error(error: &std::io::Error, action: &str, path: &Path) -> String {
    let text = error.to_string();
    let text = text.split(" (os error").next().unwrap_or_default();
    let mut chars = text.chars();
    let lowered: String = chars
        .next()
        .into_iter()
        .flat_map(char::to_lowercase)
        .chain(chars)
        .collect();
    let action = if error.kind() == std::io::ErrorKind::IsADirectory {
        "read"
    } else {
        action
    };
    format!("{action} {}: {lowered}", path.display())
}

struct Reader<'a> {
    decoder: Decoder<'a>,
    room: usize,
}

impl Reader<'_> {
    fn ignore(&mut self, id: NodeId) -> Option<Vec<Regex>> {
        let id = self.decoder.resolve(id);
        let node = self.decoder.node(id);
        if node.is("!!null") {
            return None;
        }
        if node.kind != Kind::Sequence {
            self.decoder.fault(
                id,
                format!("yaml: \"ignore\" must be a sequence node at {}", node.pos),
            );
            return None;
        }
        let mut patterns = Vec::new();
        for child in &node.content {
            let pattern = &self.decoder.node(*child).value;
            match go_regex::compile(pattern, &mut self.room) {
                Ok(regex) => patterns.push(regex),
                Err(reason) => {
                    self.decoder.fault(
                        id,
                        format!(
                            "invalid regular expression {} in \"ignore\" at line{},col:{}: {reason}",
                            quote(pattern),
                            node.pos.line,
                            node.pos.col
                        ),
                    );
                    return None;
                }
            }
        }
        Some(patterns)
    }

    fn paths(&mut self, id: NodeId) -> Result<Vec<(String, Vec<Regex>)>, DecodeError> {
        let mut paths = Vec::new();
        for (pattern, value) in self
            .decoder
            .entries(id, "map[string]actionlint.PathConfig")?
        {
            let mut ignore = Vec::new();
            for (name, value) in self.decoder.entries(value, "actionlint.PathConfig")? {
                if name == "ignore" {
                    ignore = self.ignore(value).unwrap_or_default();
                }
            }
            paths.push((pattern, ignore));
        }
        Ok(paths)
    }

    fn config(
        mut self,
        id: NodeId,
        config: &mut Config,
    ) -> Result<Vec<(String, Vec<Regex>)>, DecodeError> {
        let mut paths = Vec::new();
        for (name, value) in self.decoder.entries(id, "actionlint.Config")? {
            match name.as_str() {
                "self-hosted-runner" => {
                    let go_type = "struct { Labels []string \"yaml:\\\"labels\\\"\" }";
                    for (name, value) in self.decoder.entries(value, go_type)? {
                        if name == "labels" {
                            config.labels = self.decoder.strings(value)?.unwrap_or_default();
                        }
                    }
                }
                "config-variables" => config.variables = self.decoder.strings(value)?,
                "paths" => paths = self.paths(value)?,
                _ => {}
            }
        }
        self.decoder.finish(paths)
    }
}

impl Config {
    pub(crate) fn parse(source: &[u8]) -> Result<Self, String> {
        let mut config = Self::default();
        let Some(document) = load(source).map_err(|e| e.describe())? else {
            return Ok(config);
        };
        let Some(body) = document.node(document.root).content.first().copied() else {
            return Ok(config);
        };
        let reader = Reader {
            decoder: Decoder::new(&document),
            room: go_regex::ROOM,
        };
        for (pattern, ignore) in reader
            .config(body, &mut config)
            .map_err(|e| e.describe(" "))?
        {
            let glob = glob(&pattern)
                .ok_or_else(|| format!("invalid glob pattern {} in \"paths\"", quote(&pattern)))?;
            config.paths.push(PathConfig { glob, ignore });
        }
        Ok(config)
    }

    pub(crate) fn ignore_patterns(&self, path: &str) -> Vec<&Regex> {
        self.paths
            .iter()
            .filter(|config| config.glob.is_match(path))
            .flat_map(|config| &config.ignore)
            .collect()
    }
}

impl Project {
    pub fn find(path: &Path) -> Result<Option<Self>, String> {
        Self::root_of(path, true)?
            .map(|root| Self::open(&root))
            .transpose()
    }

    pub fn find_with(path: &Path, settings: &Settings) -> Result<Option<Self>, String> {
        let repository = Self::root_of(path, true)?;
        let root = if repository.is_some() {
            repository
        } else {
            Self::root_of(path, false)?
        };
        let config = settings.config()?;
        Ok(root.map(|root| Self {
            root,
            config: Some(config),
        }))
    }

    fn root_of(path: &Path, needs_git: bool) -> Result<Option<PathBuf>, String> {
        let path = std::path::absolute(path).map_err(|e| e.to_string())?;
        let path = clean(dunce::simplified(&path));
        let root = path.ancestors().find(|dir| {
            dir.join(".github").join("workflows").is_dir()
                && (!needs_git || dir.join(".git").exists())
        });
        Ok(root.map(|root| dunce::simplified(root).to_owned()))
    }

    pub fn open(root: &Path) -> Result<Self, String> {
        let root = dunce::simplified(root).to_owned();
        for name in ["actionlint.yaml", "actionlint.yml"] {
            let path = root.join(".github").join(name);
            let shown = quote(&path.display().to_string());
            match super::read(&path) {
                Ok(source) => {
                    let config = Config::parse(&source).map_err(|reason| {
                        format!(
                            "could not parse config file {shown}: could not parse config file {shown}: {reason}"
                        )
                    })?;
                    return Ok(Self {
                        root,
                        config: Some(config),
                    });
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => {
                    return Err(format!(
                        "could not parse config file {shown}: could not read config file {shown}: {}",
                        describe_io_error(&error, "open", &path)
                    ));
                }
            }
        }
        Ok(Self { root, config: None })
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn room() -> usize {
        go_regex::ROOM
    }

    #[test]
    fn patterns_share_their_room() {
        let mut left = room();
        let refused = (0..300).any(|_| go_regex::compile(r"\pL{1000}x", &mut left).is_err());
        assert!(refused);
        for (open, close) in [("(", ")"), ("(?:a|", ")"), ("(", ")*")] {
            let deep = format!("{}a{}", open.repeat(490), close.repeat(490));
            assert!(
                go_regex::compile(&deep, &mut room()).is_ok(),
                "{open}{close}"
            );
        }
        let many = format!("{}label", "()".repeat(70_000));
        assert!(go_regex::compile(&many, &mut room()).is_ok_and(|regex| regex.is_match("a label")));
        let nested = |open: &str, depth: usize| {
            let pattern = format!("{}a{}", open.repeat(depth), ")".repeat(depth));
            go_regex::compile(&pattern, &mut room()).is_ok()
        };
        assert!(nested("(", 999) && nested("(?:", 1_100));
        assert!(!nested("(", 1_000) && !nested("(", 3_000) && !nested("(?:", 100_000));
        let mut left = room();
        for index in 0..5_000 {
            let small = go_regex::compile(&format!("some message {index}"), &mut left);
            assert!(small.is_ok(), "{index}");
        }
    }

    #[test]
    fn go_patterns_keep_their_meaning() {
        for (pattern, text, matches) in [
            ("${{ foo }}", "a", false),
            (r"\$\{\{ x }}", "${{ x }}", true),
            ("label \"[a-z[]+\"", "label \"a[b\"", true),
            (r"\Qa.b\E+", "a.bb", true),
            (r"SC20\d{2}:", "SC2086:", true),
            (r"\bfoo\b", "a foo b", true),
            ("[]a]+", "]a", true),
            ("[[:alpha:]]+x", "abx", true),
            ("x{,3}", "x{,3}", true),
            (r"\p{L}+ is unknown", "é is unknown", true),
            (r"\p{^L}", "é", false),
            (r"\P{Greek}", "α", false),
            (r"\x{201C}a\x{201D}", "“a”", true),
            (r"[\p{Lu}\x{e9}]x", "éx", true),
            (r"\<a\>", "b <a>", true),
            (r"\141\012", "a\n", true),
            ("(?P<n>a)(?<n>b)", "ab", true),
            ("(?)a(?ii-s:B)", "ab", true),
            (r"^\p{L}{0,1000}!", "a!", true),
            (r"^\x{D800}?a[\x{D7FF}-\x{DFFF}\p{Cs}]?\P{Cs}$", "ab", true),
            (r"^[\x{D800}-\x{E000}]$", "\u{e000}", true),
            (r"\p{Lowercase-Letter}\pL\p{^Greek}", "abc", true),
            ("((a{10}){10}|b{100}){1,10}", "aaa", false),
            ("(((a{1000}){0}){5})b", "b", true),
            ("a{01}", "a{01}", true),
        ] {
            let regex = go_regex::compile(pattern, &mut room()).unwrap();
            assert_eq!(regex.is_match(text), matches, "{pattern}");
        }
    }

    #[test]
    fn patterns_that_go_refuses_are_refused() {
        for pattern in [
            "(?i)*",
            "(?<=a)b>c)",
            "(?<!x>label)",
            "(?P<>label)",
            "(?P<a b>label)",
            r"\x4",
            "label**",
            "label{1,1001}",
            "label{3,2}",
            "(?x)label",
            "(?u)label",
            "(?R)label",
            "(?i-)label",
            "[[:foo:]]",
            r"\x{110000}41",
            r"\xg041",
            r"\x+4",
            "*",
            "a|*",
            "(+)",
            r"\y",
            r"\p{sc=Greek}",
            r"\p{L",
            r"\p{Emoji}",
            r"\p{White_Space}",
            "(a{100}){100}",
            "((a{10}){10}){11}",
            "(label|x{2,}){501}",
            r"[a-\d]",
            "[a",
            "(a",
            "a)",
        ] {
            let compiled = go_regex::compile(pattern, &mut room());
            assert!(compiled.is_err(), "{pattern}");
        }
    }

    #[test]
    #[ignore = "needs the output of parity/patterns.go in RASP_PARITY_GO_PATTERNS"]
    fn random_go_patterns_match_the_same_texts() {
        let file = std::env::var("RASP_PARITY_GO_PATTERNS").unwrap();
        let mut different = Vec::new();
        let mut compared = 0;
        for line in std::fs::read_to_string(file).unwrap().lines() {
            let (pattern, matches): (String, Option<std::collections::BTreeMap<String, bool>>) =
                serde_json::from_str(line).unwrap();
            let compiled = go_regex::compile(&pattern, &mut room());
            compared += 1;
            match (compiled, matches) {
                (Err(_), None) => {}
                (Ok(regex), None) => {
                    different.push(format!("{pattern:?} is refused by Go, not as {regex}"));
                }
                (Err(error), Some(_)) => different.push(format!("{pattern:?}: {error}")),
                (Ok(regex), Some(matches)) => different.extend(
                    matches
                        .iter()
                        .filter(|(text, wanted)| regex.is_match(text) != **wanted)
                        .map(|(text, wanted)| {
                            format!("{pattern:?} as {regex} on {text:?}: want {wanted}")
                        }),
                ),
            }
        }
        assert!(
            different.is_empty() && compared > 0,
            "{} of {compared}: {:#?}",
            different.len(),
            different.iter().take(12).collect::<Vec<_>>()
        );
    }

    #[test]
    fn config_reads_every_section() {
        let config = Config::parse(
            b"self-hosted-runner:\n  labels: [gpu, null]\nconfig-variables: []\npaths:\n  .github/workflows/**/*.yml:\n    ignore: ['foo.+']\n",
        )
        .unwrap();
        assert_eq!(config.labels, ["gpu"]);
        assert_eq!(config.variables, Some(Vec::new()));
        assert_eq!(config.ignore_patterns(".github/workflows/a.yml").len(), 1);
        assert_eq!(config.ignore_patterns(".github/b.yml").len(), 0);
    }

    #[test]
    fn config_faults_are_reported() {
        assert_eq!(
            Config::parse(b"paths:\n  a:\n    ignore: x\n").unwrap_err(),
            "yaml: unmarshal errors:   line 3: yaml: \"ignore\" must be a sequence node at line:3,col:13"
        );
        assert_eq!(
            Config::parse(b"config-variables: x\n").unwrap_err(),
            "yaml: unmarshal errors:   line 1: cannot unmarshal !!str `x` into []string"
        );
    }
}

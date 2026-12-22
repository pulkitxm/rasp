use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;

use globset::{GlobBuilder, GlobMatcher};
use regex::Regex;

use super::decode::{DecodeError, Decoder};
use super::go::{quote, sub};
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

fn repeat_length(rest: &str) -> Option<usize> {
    static REPEAT: LazyLock<Option<Regex>> =
        LazyLock::new(|| Regex::new(r"^\{[0-9]+(?:,[0-9]*)?\}").ok());
    REPEAT.as_ref()?.find(rest).map(|found| found.end())
}

const fn escaped_class(c: char, inside: bool) -> Option<&'static str> {
    Some(match (c, inside) {
        ('d', false) => "[0-9]",
        ('d', true) => "0-9",
        ('D', _) => "[^0-9]",
        ('w', false) => "[0-9A-Za-z_]",
        ('w', true) => "0-9A-Za-z_",
        ('W', _) => "[^0-9A-Za-z_]",
        ('s', false) => "[\\t\\n\\f\\r ]",
        ('s', true) => "\\t\\n\\f\\r ",
        ('S', _) => "[^\\t\\n\\f\\r ]",
        ('b', false) => "(?-u:\\b)",
        ('B', false) => "(?-u:\\B)",
        _ => return None,
    })
}

fn translate_regex(pattern: &str) -> String {
    let mut out = String::with_capacity(pattern.len());
    let mut at = 0;
    let mut inside: Option<usize> = None;
    let mut repeatable = false;
    while let Some(c) = pattern.get(at..).and_then(|rest| rest.chars().next()) {
        let rest = sub(pattern, at, pattern.len());
        let mut taken = c.len_utf8();
        if let Some(literal) = rest.strip_prefix("\\Q") {
            let end = literal.find("\\E").unwrap_or(literal.len());
            out.push_str(&regex::escape(sub(literal, 0, end)));
            at += (2 + end + 2).min(rest.len());
            repeatable = end > 0;
            continue;
        }
        if c == '\\' {
            let next = rest.chars().nth(1);
            taken += next.map_or(0, char::len_utf8);
            match next.and_then(|next| escaped_class(next, inside.is_some())) {
                Some(class) => out.push_str(class),
                None => out.push_str(sub(rest, 0, taken)),
            }
            repeatable = true;
        } else if let Some(start) = inside {
            if c == ']' && at > start {
                inside = None;
                repeatable = true;
                out.push(']');
            } else if rest.starts_with("[:") && rest.contains(":]") {
                taken = rest.find(":]").unwrap_or(0) + 2;
                out.push_str(sub(rest, 0, taken));
            } else {
                if matches!(c, '[' | '&' | '~' | ']') {
                    out.push('\\');
                }
                out.push(c);
            }
        } else if c == '[' {
            if rest.starts_with("[^") {
                taken += 1;
            }
            out.push_str(sub(rest, 0, taken));
            inside = Some(at + taken);
        } else if c == '{' {
            match repeat_length(rest).filter(|_| repeatable) {
                Some(length) => {
                    taken = length;
                    out.push_str(sub(rest, 0, length));
                }
                None => out.push_str("\\{"),
            }
        } else {
            if c == '}' {
                out.push('\\');
            }
            out.push(c);
            repeatable = !matches!(c, '(' | '|');
        }
        at += taken;
    }
    out
}

struct Reader<'a> {
    decoder: Decoder<'a>,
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
            match Regex::new(&translate_regex(pattern)) {
                Ok(regex) => patterns.push(regex),
                Err(error) => {
                    let reason = error.to_string();
                    let reason = reason.lines().last().unwrap_or_default();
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
        };
        for (pattern, ignore) in reader
            .config(body, &mut config)
            .map_err(|e| e.describe(" "))?
        {
            let glob = GlobBuilder::new(&pattern)
                .literal_separator(true)
                .backslash_escape(true)
                .empty_alternates(true)
                .build()
                .map_err(|_| format!("invalid glob pattern {} in \"paths\"", quote(&pattern)))?
                .compile_matcher();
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
        let path = std::path::absolute(path).map_err(|e| e.to_string())?;
        let path = clean(&path);
        let root = path.ancestors().find(|dir| {
            dir.join(".github").join("workflows").is_dir() && dir.join(".git").exists()
        });
        root.map(|root| Self::open(root.to_owned())).transpose()
    }

    pub fn open(root: PathBuf) -> Result<Self, String> {
        for name in ["actionlint.yaml", "actionlint.yml"] {
            let path = root.join(".github").join(name);
            let shown = quote(&path.display().to_string());
            match std::fs::read(&path) {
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
        ] {
            let regex = Regex::new(&translate_regex(pattern)).unwrap();
            assert_eq!(regex.is_match(text), matches, "{pattern}");
        }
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

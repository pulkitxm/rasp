use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

use aho_corasick::AhoCorasick;
use anyhow::{Result, bail};
use base64::Engine as _;
use base64::prelude::{BASE64_STANDARD_NO_PAD, BASE64_URL_SAFE_NO_PAD};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use sha2::{Digest as _, Sha256};

use super::Loaded;
use super::cache::Cache;
use super::graph::Node;
use crate::diagnostic::Diagnostic;
use crate::engine::ToolFailure;
use crate::output::hex;

pub(crate) const MASK: &str = "***";
const SHORTEST: usize = 4;
const SHORTEST_ENCODED: usize = 6;
const HARMLESS: &[&str] = &["true", "false"];
const UNRESERVED: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');

type Values = BTreeMap<String, String>;

#[derive(Clone, Default)]
pub(crate) struct Secrets {
    of: BTreeMap<String, Values>,
    masks: Option<Arc<AhoCorasick>>,
}

impl std::fmt::Debug for Secrets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Secrets").finish_non_exhaustive()
    }
}

fn is_worth_masking(text: &str) -> bool {
    text.chars().count() >= SHORTEST && !HARMLESS.contains(&text.to_ascii_lowercase().as_str())
}

fn encoded(value: &str, before: usize) -> Vec<String> {
    let mut bytes = vec![0; before];
    bytes.extend_from_slice(value.as_bytes());
    let whole = (bytes.len() * 8).saturating_sub(5).div_ceil(6);
    let certain = (before * 8).div_ceil(6)..whole;
    if certain.len() < SHORTEST_ENCODED {
        return Vec::new();
    }
    let cut = |text: String| text.get(certain.clone()).map(str::to_owned);
    [
        BASE64_STANDARD_NO_PAD.encode(&bytes),
        BASE64_URL_SAFE_NO_PAD.encode(&bytes),
    ]
    .into_iter()
    .filter_map(cut)
    .collect()
}

fn spellings(value: &str) -> BTreeSet<String> {
    let trimmed = value.trim();
    let quoted = serde_json::Value::from(value).to_string();
    let whole = [
        value.to_owned(),
        trimmed.to_owned(),
        quoted.trim_matches('"').to_owned(),
        utf8_percent_encode(value, UNRESERVED).to_string(),
    ];
    let encoded = (0..3).flat_map(|before| encoded(value, before));
    let lines = value.lines().map(|line| line.trim().to_owned());
    let known = is_worth_masking(trimmed);
    whole
        .into_iter()
        .chain(encoded)
        .filter(|_| known)
        .chain(lines)
        .filter(|text| is_worth_masking(text))
        .collect()
}

fn masks<'a>(values: impl Iterator<Item = &'a String>) -> Result<Option<Arc<AhoCorasick>>> {
    let all: BTreeSet<String> = values.flat_map(|value| spellings(value)).collect();
    if all.is_empty() {
        return Ok(None);
    }
    Ok(Some(Arc::new(AhoCorasick::new(all)?)))
}

impl Secrets {
    pub(crate) fn gather<'n>(
        nodes: impl IntoIterator<Item = &'n Node>,
        loaded: &Loaded,
    ) -> Result<Self> {
        let mut of = BTreeMap::new();
        let mut problems = BTreeSet::new();
        for node in nodes {
            if node.spec.env_file.is_empty() && node.spec.needs_env.is_empty() {
                continue;
            }
            match values_for(node, loaded) {
                Ok(values) => drop(of.insert(node.id.clone(), values)),
                Err(error) => drop(problems.insert(format!("{error:#}"))),
            }
        }
        if !problems.is_empty() {
            bail!("{}", problems.into_iter().collect::<Vec<_>>().join("\n"));
        }
        let masks = masks(of.values().flat_map(Values::values))?;
        Ok(Self { of, masks })
    }

    pub(crate) fn of(&self, node: &Node) -> impl Iterator<Item = (&String, &String)> {
        self.of.get(&node.id).into_iter().flatten()
    }

    pub(crate) fn mask<'t>(&self, text: &'t str) -> Cow<'t, str> {
        let Some(masks) = &self.masks else {
            return Cow::Borrowed(text);
        };
        let mut hidden: Vec<Range<usize>> = Vec::new();
        let mut found: Vec<Range<usize>> = masks
            .find_overlapping_iter(text)
            .map(|found| found.range())
            .collect();
        found.sort_by_key(|range| range.start);
        for range in found {
            match hidden.last_mut() {
                Some(last) if range.start < last.end => last.end = last.end.max(range.end),
                _ => hidden.push(range),
            }
        }
        if hidden.is_empty() {
            return Cow::Borrowed(text);
        }
        let mut shown = String::with_capacity(text.len());
        let mut at = 0;
        for range in hidden {
            shown.push_str(text.get(at..range.start).unwrap_or_default());
            shown.push_str(MASK);
            at = range.end;
        }
        shown.push_str(text.get(at..).unwrap_or_default());
        Cow::Owned(shown)
    }

    pub(crate) fn hide<T: AsRef<str> + From<String>>(&self, text: &mut T) {
        if let Cow::Owned(masked) = self.mask(text.as_ref()) {
            *text = masked.into();
        }
    }

    pub(crate) fn hide_in(&self, diagnostics: &mut [Diagnostic], failed: &mut [ToolFailure]) {
        if self.masks.is_none() {
            return;
        }
        for diagnostic in diagnostics {
            self.hide(&mut diagnostic.message);
            self.hide(&mut diagnostic.path);
            if let Some(source) = &mut diagnostic.source {
                self.hide(source);
            }
        }
        for failure in failed {
            self.hide(&mut failure.message);
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.of.is_empty()
    }

    pub(super) fn fingerprint(&self, node: &Node, cache: &Cache) -> Option<String> {
        let values = self.of.get(&node.id)?;
        let mut hasher = Sha256::new();
        hasher.update(cache.salt());
        let parts = values.iter().flat_map(<[&String; 2]>::from);
        for part in parts {
            hasher.update(part.len().to_le_bytes());
            hasher.update(part.as_bytes());
        }
        Some(hex(&hasher.finalize()))
    }
}

fn is_set(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|value| !value.is_empty())
}

fn shown(node: &Node) -> String {
    if node.id.contains(' ') {
        node.id.clone()
    } else {
        format!("task `{}`", node.id)
    }
}

fn values_for(node: &Node, loaded: &Loaded) -> Result<Values> {
    let shown = shown(node);
    let files = files_of(node, loaded);
    for (path, name) in &files {
        if path.is_file() && is_tracked(path) {
            bail!(
                "{shown} reads {name}, and git tracks that file, so its secrets are in the repository; take it out with `git rm --cached {name}`, add it to .gitignore and change the secrets, or put values that are no secrets in `env`"
            );
        }
    }
    let (there, gone): (Vec<_>, Vec<_>) = files.into_iter().partition(|(path, _)| path.is_file());
    let is_all_set = !node.spec.needs_env.is_empty()
        && node
            .spec
            .needs_env
            .iter()
            .all(|name| is_set(name) || node.spec.env.contains_key(name));
    if let Some((_, name)) = gone.first().filter(|_| !is_all_set) {
        let names = if node.spec.needs_env.is_empty() {
            String::new()
        } else {
            format!(" with {}", node.spec.needs_env.join(", "))
        };
        bail!("{shown} reads {name}, which is not there; create it{names}");
    }
    let mut values = crate::env::read(&there)?;
    let mut missing = Vec::new();
    for name in &node.spec.needs_env {
        if values.get(name).is_some_and(|value| !value.is_empty())
            || node
                .spec
                .env
                .get(name)
                .is_some_and(|value| !value.is_empty())
        {
            continue;
        }
        match std::env::var(name) {
            Ok(value) if !value.is_empty() => drop(values.insert(name.clone(), value)),
            _ => missing.push(name.as_str()),
        }
    }
    if !missing.is_empty() {
        let place = there
            .last()
            .map_or_else(|| "the environment".to_owned(), |(_, name)| name.clone());
        bail!(
            "{shown} needs {}, which {} not set; put {} in {place}",
            missing.join(", "),
            if missing.len() == 1 { "is" } else { "are" },
            if missing.len() == 1 { "it" } else { "them" },
        );
    }
    Ok(values)
}

pub(crate) fn files_of(node: &Node, loaded: &Loaded) -> Vec<(PathBuf, String)> {
    let inside = node.dir.strip_prefix(&loaded.root).ok();
    let home = match (&loaded.env_root, inside) {
        (Some(root), Some(inside)) => root.join(inside),
        _ => node.dir.clone(),
    };
    let named = |file: &String| {
        let path = home.join(file);
        let shown = inside.map_or_else(|| PathBuf::from(file), |inside| inside.join(file));
        (path, shown.to_string_lossy().replace('\\', "/"))
    };
    node.spec.env_file.iter().map(named).collect()
}

pub(crate) fn is_tracked(file: &Path) -> bool {
    let Ok(real) = dunce::canonicalize(file) else {
        return false;
    };
    let (Some(folder), Some(name)) = (real.parent(), real.file_name()) else {
        return false;
    };
    let mut command = Command::new("git");
    for variable in crate::hooks::git::LOCAL_VARIABLES {
        _ = command.env_remove(variable);
    }
    command
        .args(["--literal-pathspecs", "ls-files", "-z", "--"])
        .arg(name)
        .current_dir(folder)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .is_ok_and(|found| !found.stdout.is_empty())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::{Secrets, masks};

    fn secrets(values: &[&str]) -> Secrets {
        let values: Vec<String> = values.iter().map(|value| (*value).to_owned()).collect();
        Secrets {
            of: BTreeMap::new(),
            masks: masks(values.iter()).unwrap(),
        }
    }

    #[test]
    fn a_value_is_hidden_in_every_spelling() {
        let secrets = secrets(&["p@ss word/1"]);
        for text in [
            "p@ss word/1",
            "p%40ss%20word%2F1",
            "cEBzcyB3b3JkLzE=",
            "a p@ss word/1 b",
        ] {
            let shown = secrets.mask(text);
            assert!(shown.contains("***"), "{shown}");
            assert!(!shown.contains("ss"), "{shown}");
        }
    }

    #[test]
    fn a_value_inside_a_longer_encoded_text_is_hidden() {
        use base64::Engine as _;
        let encode = |text: &str| base64::prelude::BASE64_STANDARD.encode(text);
        let secrets = secrets(&["s3cr3t-value"]);
        for text in ["s3cr3t-value\n", "u:s3cr3t-value", "me:s3cr3t-value:x"] {
            let shown = secrets.mask(&encode(text)).into_owned();
            assert!(shown.contains("***"), "{shown}");
            assert!(shown.len() < encode(text).len() - 8, "{shown}");
        }
    }

    #[test]
    fn values_that_overlap_leave_no_part_behind() {
        let secrets = secrets(&["abcd1234", "1234wxyz", "abcd"]);
        assert_eq!(secrets.mask("<abcd1234wxyz>"), "<***>");
        assert_eq!(secrets.mask("abcdabcd"), "******");
    }

    #[test]
    fn each_line_of_a_key_is_hidden() {
        let secrets = secrets(&["-----BEGIN KEY-----\nAAAABBBB\nCCCCDDDD\n"]);
        assert_eq!(secrets.mask("x AAAABBBB\ny CCCCDDDD"), "x ***\ny ***");
        let escaped = "\"-----BEGIN KEY-----\\nAAAABBBB\\nCCCCDDDD\\n\"";
        assert!(!secrets.mask(escaped).contains("BBBB"));
    }

    #[test]
    fn short_and_plain_values_stay_readable() {
        let secrets = secrets(&["1", "on", "true", "3000"]);
        assert_eq!(
            secrets.mask("1 file, true, on, :3000"),
            "1 file, true, on, :***"
        );
        assert_eq!(Secrets::default().mask("anything"), "anything");
    }

    #[test]
    fn debug_output_names_no_value() {
        let mut secrets = secrets(&["hunter2hunter2"]);
        let values = BTreeMap::from([("KEY".to_owned(), "hunter2hunter2".to_owned())]);
        drop(secrets.of.insert("task".to_owned(), values));
        assert!(!format!("{secrets:?}").contains("hunter2"));
    }
}

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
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
const WINDOW: usize = 12;
const STEP: usize = 4;
const MOST_IN_WINDOWS: usize = 16 * 1024;
const WIDTHS: [usize; 2] = [64, 76];
const WIDTH_OF_DIGITS: usize = 60;
const UNRESERVED: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');
const IN_A_PART: &AsciiSet = &UNRESERVED
    .remove(b'!')
    .remove(b'*')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')');
const IN_AN_ADDRESS: &AsciiSet = &IN_A_PART
    .remove(b';')
    .remove(b',')
    .remove(b'/')
    .remove(b'?')
    .remove(b':')
    .remove(b'@')
    .remove(b'&')
    .remove(b'=')
    .remove(b'+')
    .remove(b'$')
    .remove(b'#');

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

fn in_base64(value: &str) -> Vec<String> {
    let mut all = Vec::new();
    for before in 0..3 {
        let mut bytes = vec![0; before];
        bytes.extend_from_slice(value.as_bytes());
        let whole = (bytes.len() * 8).saturating_sub(5).div_ceil(6);
        let certain = (before * 8).div_ceil(6)..whole;
        if certain.len() < SHORTEST_ENCODED {
            continue;
        }
        let first = certain.start.next_multiple_of(STEP) - certain.start;
        let widths = if before == 0 { &WIDTHS[..] } else { &[] };
        let plain = BASE64_STANDARD_NO_PAD.encode(&bytes);
        let for_addresses = BASE64_URL_SAFE_NO_PAD.encode(&bytes);
        for (text, widths) in [(plain, widths), (for_addresses, &[])] {
            let text = text.get(certain.clone()).unwrap_or_default();
            all.extend(in_parts(text, first, widths));
        }
    }
    all
}

fn in_digits(value: &str) -> Vec<String> {
    let digits = hex(value.as_bytes());
    let mut all = in_parts(&digits.to_ascii_uppercase(), 0, &[]);
    all.extend(in_parts(&digits, 0, &[WIDTH_OF_DIGITS]));
    all
}

fn in_parts(text: &str, first: usize, widths: &[usize]) -> Vec<String> {
    let rest = text.get(first..).unwrap_or_default().as_bytes();
    let parts: Vec<&[u8]> = if rest.len() > MOST_IN_WINDOWS {
        let lines = widths.iter().flat_map(|width| rest.chunks(*width));
        lines.filter(|line| line.len() >= WINDOW).collect()
    } else {
        rest.windows(WINDOW).step_by(STEP).collect()
    };
    let start = text.len().min(WINDOW);
    let end = text.len() - start;
    let edges = [
        text,
        text.get(..start).unwrap_or_default(),
        text.get(end..).unwrap_or_default(),
    ];
    parts
        .into_iter()
        .filter_map(|part| std::str::from_utf8(part).ok())
        .chain(edges)
        .map(str::to_owned)
        .collect()
}

fn in_addresses(value: &str) -> Vec<String> {
    let mut all = Vec::new();
    for kept in [UNRESERVED, IN_A_PART, IN_AN_ADDRESS] {
        let upper = utf8_percent_encode(value, kept).to_string();
        let lower: String = utf8_percent_encode(value, kept)
            .map(|part| {
                if part.starts_with('%') && part.len() == 3 {
                    part.to_ascii_lowercase()
                } else {
                    part.to_owned()
                }
            })
            .collect();
        all.extend([upper.replace("%20", "+"), lower.replace("%20", "+")]);
        all.extend([upper, lower]);
    }
    all
}

fn in_json(value: &str) -> Vec<String> {
    let quoted = serde_json::Value::from(value).to_string();
    let inner = quoted
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(&quoted);
    let for_pages = inner
        .replace('&', "\\u0026")
        .replace('<', "\\u003c")
        .replace('>', "\\u003e");
    let mut all = Vec::new();
    for text in [inner, &for_pages] {
        let mut ascii = String::new();
        for part in text.chars() {
            if part.is_ascii() {
                ascii.push(part);
                continue;
            }
            for unit in part.encode_utf16(&mut [0; 2]) {
                _ = write!(ascii, "\\u{unit:04x}");
            }
        }
        all.extend([text.replace('/', "\\/"), ascii.replace('/', "\\/")]);
        all.extend([text.to_owned(), ascii]);
    }
    all
}

fn in_shells(value: &str) -> Vec<String> {
    let after_backslashes = |special: &dyn Fn(char) -> bool| {
        let mut text = String::with_capacity(value.len());
        for part in value.chars() {
            if special(part) {
                text.push('\\');
            }
            text.push(part);
        }
        text
    };
    vec![
        value.replace('\'', r"'\''"),
        value.replace('\'', r#"'"'"'"#),
        after_backslashes(&|part| matches!(part, '\'' | '\\')),
        after_backslashes(&|part| matches!(part, '"' | '\\' | '$' | '`')),
        after_backslashes(&|part| {
            part.is_ascii() && !part.is_ascii_alphanumeric() && !"_@%+=:./-".contains(part)
        }),
        after_backslashes(&|part| {
            part.is_ascii() && !part.is_ascii_alphanumeric() && !"_@%+=:,./-".contains(part)
        }),
    ]
}

fn in_pages(value: &str) -> Vec<String> {
    let text = value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let quoted = text.replace('"', "&quot;");
    vec![
        quoted.replace('\'', "&#39;"),
        quoted.replace('\'', "&#x27;"),
        quoted.replace('\'', "&apos;"),
        quoted,
        text,
    ]
}

fn spellings(value: &str) -> BTreeSet<String> {
    let trimmed = value.trim();
    let whole = [value, trimmed];
    let is_known = is_worth_masking(trimmed);
    let encoded = [in_base64, in_digits];
    let encoded = encoded.into_iter().filter(|_| is_known);
    whole
        .into_iter()
        .filter(|_| is_known)
        .chain(value.lines().map(str::trim))
        .filter(|text| is_worth_masking(text))
        .flat_map(|text| {
            let is_known_by_its_lines = text.len() > MOST_IN_WINDOWS && text.contains('\n');
            let others = [in_addresses, in_json, in_shells, in_pages];
            let others = others
                .into_iter()
                .filter(|_| !is_known_by_its_lines)
                .flat_map(|written| written(text));
            others.chain([text.to_owned()]).collect::<Vec<_>>()
        })
        .chain(encoded.flat_map(|written| written(trimmed)))
        .collect()
}

fn joined(mut found: Vec<Range<usize>>) -> Vec<Range<usize>> {
    found.sort_by_key(|range| range.start);
    let mut all: Vec<Range<usize>> = Vec::new();
    for range in found {
        match all.last_mut() {
            Some(last) if range.start < last.end => last.end = last.end.max(range.end),
            _ => all.push(range),
        }
    }
    all
}

struct Plain {
    text: String,
    codes: Vec<Range<usize>>,
}

impl Plain {
    fn of(text: &str) -> Option<Self> {
        let codes = colors(text);
        if codes.is_empty() {
            return None;
        }
        let mut plain = String::with_capacity(text.len());
        let mut at = 0;
        for code in &codes {
            plain.push_str(text.get(at..code.start).unwrap_or_default());
            at = code.end;
        }
        plain.push_str(text.get(at..).unwrap_or_default());
        Some(Self { text: plain, codes })
    }

    fn places_in_the_colored_text(&self, found: Vec<Range<usize>>) -> Vec<Range<usize>> {
        let mut codes = self.codes.iter().peekable();
        let mut gone = 0;
        let mut place = |at: usize| {
            while let Some(code) = codes.next_if(|code| code.start <= at + gone) {
                gone += code.len();
            }
            at + gone
        };
        found
            .into_iter()
            .map(|range| place(range.start)..place(range.end - 1) + 1)
            .collect()
    }
}

fn colors(text: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    for (start, _) in text.match_indices("\u{1b}[") {
        let rest = text.as_bytes().iter().skip(start + 2);
        let numbers = rest.take_while(|byte| matches!(byte, 0x20..=0x3f)).count();
        let end = start + 2 + numbers;
        if text
            .as_bytes()
            .get(end)
            .is_some_and(|byte| matches!(byte, 0x40..=0x7e))
        {
            found.push(start..end + 1);
        }
    }
    found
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
        let ranges = |text: &str| -> Vec<Range<usize>> {
            let found = masks.find_overlapping_iter(text);
            joined(found.map(|found| found.range()).collect())
        };
        let mut hidden = ranges(text);
        let plain = Plain::of(text);
        if let Some(plain) = &plain {
            hidden.extend(plain.places_in_the_colored_text(ranges(&plain.text)));
            hidden = joined(hidden);
        }
        if hidden.is_empty() {
            return Cow::Borrowed(text);
        }
        let codes = plain.map_or_default(|plain| plain.codes);
        let mut codes = codes.into_iter().peekable();
        let mut shown = String::with_capacity(text.len());
        let mut at = 0;
        for range in hidden {
            shown.push_str(text.get(at..range.start).unwrap_or_default());
            shown.push_str(MASK);
            while let Some(code) = codes.next_if(|code| code.start < range.end) {
                if code.start >= range.start {
                    shown.push_str(text.get(code).unwrap_or_default());
                }
            }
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
    if let Some((path, name)) = gone.first().filter(|_| !is_all_set) {
        if path.is_dir() {
            bail!("{shown} reads {name}, and that is a folder; name the file in it");
        }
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
    let mut wanted = std::ffi::OsString::from(":(icase,literal)");
    wanted.push(name);
    let mut command = Command::new("git");
    for variable in crate::hooks::git::LOCAL_VARIABLES {
        _ = command.env_remove(variable);
    }
    command
        .args(["ls-files", "-z", "--"])
        .arg(wanted)
        .current_dir(folder)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .is_ok_and(|found| {
            let is_this_file = |found: &[u8]| {
                found == name.as_encoded_bytes()
                    || std::str::from_utf8(found)
                        .is_ok_and(|found| leads_to(&folder.join(found), &real))
            };
            found.stdout.split(|byte| *byte == 0).any(is_this_file)
        })
}

fn leads_to(path: &Path, real: &Path) -> bool {
    dunce::canonicalize(path).is_ok_and(|path| path == real)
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

use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::de::{Error as _, IgnoredAny};
use serde::{Deserialize, Deserializer};
use url::Url;

const FILES: [&str; 4] = [
    "lychee.toml",
    "Cargo.toml",
    "pyproject.toml",
    "package.json",
];
const IGNORE_FILE: &str = ".lycheeignore";
const LOWEST: u16 = 100;
const HIGHEST: u16 = 999;

#[derive(Debug)]
pub struct Unusable {
    file: String,
    reason: String,
}

impl fmt::Display for Unusable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cannot use {}: {}", self.file, self.reason)
    }
}

impl std::error::Error for Unusable {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Codes(Vec<RangeInclusive<u16>>);

impl Codes {
    #[must_use]
    pub fn holds(&self, code: u16) -> bool {
        self.0.iter().any(|range| range.contains(&code))
    }

    fn parse(text: &str) -> Result<Vec<RangeInclusive<u16>>, String> {
        text.split(',')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .map(|part| {
                range(part)
                    .ok_or_else(|| format!("`{part}` is no status code and no range of them"))
            })
            .collect()
    }
}

fn range(text: &str) -> Option<RangeInclusive<u16>> {
    let code = |text: &str| text.parse::<u16>().ok();
    let (first, last) = match text.split_once("..") {
        None => (code(text)?, code(text)?),
        Some((start, end)) => {
            let first = if start.is_empty() {
                LOWEST
            } else {
                code(start)?
            };
            let last = match end.strip_prefix('=') {
                Some(end) => code(end)?,
                None if end.is_empty() => HIGHEST,
                None => code(end)?.checked_sub(1)?,
            };
            (first, last)
        }
    };
    (LOWEST <= first && first <= last && last <= HIGHEST).then_some(first..=last)
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Code {
    Number(u16),
    Text(String),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum OneOrMany {
    Many(Vec<Code>),
    One(Code),
}

impl<'de> Deserialize<'de> for Codes {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let given = match OneOrMany::deserialize(deserializer)? {
            OneOrMany::Many(given) => given,
            OneOrMany::One(given) => vec![given],
        };
        let mut ranges = Vec::new();
        for code in given {
            let text = match code {
                Code::Number(number) => number.to_string(),
                Code::Text(text) => text,
            };
            ranges.extend(Self::parse(&text).map_err(D::Error::custom)?);
        }
        Ok(Self(ranges))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fragments {
    pub anchors: bool,
    pub text: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Tls {
    #[serde(rename = "TLSv1_0")]
    V10,
    #[serde(rename = "TLSv1_1")]
    V11,
    #[serde(rename = "TLSv1_2")]
    V12,
    #[serde(rename = "TLSv1_3")]
    V13,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum FragmentMode {
    Switch(bool),
    Name(String),
}

impl<'de> Deserialize<'de> for Fragments {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let (anchors, text) = match FragmentMode::deserialize(deserializer)? {
            FragmentMode::Switch(anchors) => (anchors, false),
            FragmentMode::Name(name) => match name.as_str() {
                "none" => (false, false),
                "anchor-only" => (true, false),
                "text-only" => (false, true),
                "full" => (true, true),
                _ => {
                    return Err(D::Error::custom(format!(
                        "`{name}` is not one of none, anchor-only, text-only and full"
                    )));
                }
            },
        };
        Ok(Self { anchors, text })
    }
}

fn unit(name: &str) -> Option<f64> {
    Some(match name {
        "nsec" | "ns" => 1e-9,
        "usec" | "us" | "\u{b5}s" => 1e-6,
        "msec" | "ms" | "millis" => 1e-3,
        "seconds" | "second" | "secs" | "sec" | "s" => 1.0,
        "minutes" | "minute" | "mins" | "min" | "m" => 60.0,
        "hours" | "hour" | "hrs" | "hr" | "h" => 3_600.0,
        "days" | "day" | "d" => 86_400.0,
        "weeks" | "week" | "wks" | "wk" | "w" => 604_800.0,
        "months" | "month" | "M" => 2_630_016.0,
        "years" | "year" | "yrs" | "yr" | "y" => 31_557_600.0,
        _ => return None,
    })
}

const LONGEST: f64 = 3_153_600_000.0;

#[must_use]
pub fn duration(text: &str) -> Option<Duration> {
    let mut rest = text.trim();
    if rest == "0" {
        return Some(Duration::ZERO);
    }
    let mut seconds = 0.0;
    if rest.is_empty() {
        return None;
    }
    while !rest.is_empty() {
        let digits = rest.find(|c: char| !c.is_ascii_digit() && c != '.')?;
        let (number, tail) = rest.split_at_checked(digits)?;
        let tail = tail.trim_start();
        let end = tail
            .find(|c: char| c.is_ascii_digit() || c.is_whitespace())
            .unwrap_or(tail.len());
        let (name, tail) = tail.split_at_checked(end)?;
        seconds += number.parse::<f64>().ok()? * unit(name)?;
        rest = tail.trim_start();
    }
    Duration::try_from_secs_f64(seconds.min(LONGEST)).ok()
}

fn time<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Duration>, D::Error> {
    let text = String::deserialize(deserializer)?;
    duration(&text).map(Some).ok_or_else(|| {
        D::Error::custom(format!("`{text}` is no length of time such as 1d or 50ms"))
    })
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Host {
    pub concurrency: Option<usize>,
    #[serde(default, deserialize_with = "time")]
    pub request_interval: Option<Duration>,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Command {
    pub command: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Settings {
    pub accept: Option<Codes>,
    pub accept_timeouts: Option<bool>,
    #[serde(alias = "base")]
    pub base_url: Option<String>,
    pub basic_auth: Option<Vec<String>>,
    pub cache: Option<bool>,
    pub cache_exclude_status: Option<Codes>,
    pub exclude: Vec<String>,
    pub exclude_all_private: Option<bool>,
    pub exclude_file: Vec<String>,
    pub exclude_link_local: Option<bool>,
    pub exclude_loopback: Option<bool>,
    pub exclude_path: Vec<String>,
    pub exclude_private: Option<bool>,
    pub extensions: Option<Vec<String>>,
    pub fallback_extensions: Vec<String>,
    pub github_token: Option<String>,
    pub header: BTreeMap<String, String>,
    pub host_concurrency: Option<usize>,
    #[serde(deserialize_with = "time")]
    pub host_request_interval: Option<Duration>,
    pub hosts: BTreeMap<String, Host>,
    pub include: Vec<String>,
    pub include_fragments: Option<Fragments>,
    pub include_mail: Option<bool>,
    pub include_verbatim: Option<bool>,
    pub include_wikilinks: Option<bool>,
    pub index_files: Option<Vec<String>>,
    pub insecure: Option<bool>,
    #[serde(deserialize_with = "time")]
    pub max_cache_age: Option<Duration>,
    pub max_concurrency: Option<usize>,
    pub max_redirects: Option<usize>,
    pub max_retries: Option<u32>,
    pub method: Option<String>,
    pub min_tls: Option<Tls>,
    pub offline: Option<bool>,
    pub preprocess: Option<Command>,
    pub remap: Vec<String>,
    pub require_https: Option<bool>,
    pub retry_wait_time: Option<u64>,
    pub root_dir: Option<PathBuf>,
    pub scheme: Vec<String>,
    pub timeout: Option<u64>,
    pub user_agent: Option<String>,

    archive: Option<IgnoredAny>,
    cookie_jar: Option<IgnoredAny>,
    default_extension: Option<IgnoredAny>,
    dump: Option<bool>,
    dump_inputs: Option<bool>,
    files_from: Option<IgnoredAny>,
    format: Option<IgnoredAny>,
    generate: Option<IgnoredAny>,
    glob_ignore_case: Option<bool>,
    hidden: Option<bool>,
    host_stats: Option<bool>,
    no_ignore: Option<bool>,
    output: Option<IgnoredAny>,
    skip_missing: Option<bool>,
    suggest: Option<bool>,
    pub mode: Option<IgnoredAny>,
    pub no_progress: Option<IgnoredAny>,
    pub threads: Option<IgnoredAny>,
    pub verbose: Option<IgnoredAny>,

    #[serde(skip)]
    pub private_hosts: Vec<String>,
    #[serde(skip)]
    file: Option<&'static str>,
    #[serde(skip)]
    sources: String,
}

#[derive(Deserialize)]
struct Metadata {
    lychee: Option<Settings>,
}

#[derive(Deserialize)]
struct Section {
    metadata: Option<Metadata>,
}

#[derive(Deserialize)]
struct Cargo {
    package: Option<Section>,
    workspace: Option<Section>,
}

#[derive(Deserialize)]
struct Pyproject {
    tool: Option<Metadata>,
}

fn parse(file: &str, text: &str) -> Result<Option<Settings>, String> {
    if file != "lychee.toml" && !text.contains("lychee") {
        return Ok(None);
    }
    let toml = |error: toml::de::Error| error.to_string().trim_end().to_owned();
    match file {
        "Cargo.toml" => {
            let cargo: Cargo = toml::from_str(text).map_err(toml)?;
            let mut sections = [cargo.package, cargo.workspace].into_iter().flatten();
            Ok(sections.find_map(|section| section.metadata?.lychee))
        }
        "pyproject.toml" => {
            let project: Pyproject = toml::from_str(text).map_err(toml)?;
            Ok(project.tool.and_then(|tool| tool.lychee))
        }
        "package.json" => {
            let text = text.strip_prefix('\u{feff}').unwrap_or(text);
            let package: Metadata =
                serde_json::from_str(text).map_err(|error| error.to_string())?;
            Ok(package.lychee)
        }
        _ => toml::from_str(text).map(Some).map_err(toml),
    }
}

pub(crate) fn host_of(address: &str) -> Option<String> {
    let (scheme, rest) = address.trim().split_once("://")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, _) = rest.split_at(end);
    let authority = authority.rsplit('@').next().unwrap_or_default();
    let authority = authority.split('$').next().unwrap_or_default();
    let name = match authority.rsplit_once(':') {
        Some((name, port)) if !port.ends_with(']') => name,
        _ => authority,
    };
    let url = Url::parse(&format!("{scheme}://{name}/")).ok()?;
    url.host_str().map(str::to_owned)
}

#[must_use]
pub fn host_name(name: &str) -> Option<String> {
    if name.contains('*') {
        return None;
    }
    let host = url::Host::parse(name).or_else(|_| url::Host::parse(&format!("[{name}]")));
    host.ok().map(|host| host.to_string())
}

fn patterns(text: &str) -> impl Iterator<Item = String> {
    text.lines()
        .filter(|line| !line.is_empty() && !line.trim_start().starts_with('#'))
        .map(str::to_owned)
}

impl Settings {
    pub fn read(root: &Path) -> Result<Self, Unusable> {
        let unusable = |file: &str, reason: String| Unusable {
            file: file.to_owned(),
            reason,
        };
        let mut settings = Self::default();
        for file in FILES {
            let path = root.join(file);
            if !path.is_file() {
                continue;
            }
            let text = rasp_write::read(&path)
                .map_err(|error| unusable(file, error.to_string()))
                .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())?;
            if let Some(found) = parse(file, &text).map_err(|reason| unusable(file, reason))? {
                settings = found;
                settings.file = Some(file);
                settings.sources = text;
                break;
            }
        }
        let ignored = root.join(IGNORE_FILE);
        let ignored = ignored.is_file().then_some(PathBuf::from(IGNORE_FILE));
        let named = settings.exclude_file.iter().map(PathBuf::from);
        for file in ignored.into_iter().chain(named).collect::<Vec<_>>() {
            let text = rasp_write::read(&root.join(&file))
                .map_err(|error| unusable(&file.to_string_lossy(), error.to_string()))
                .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())?;
            settings.exclude.extend(patterns(&text));
            settings.sources.push_str(&text);
        }
        Ok(settings)
    }

    #[must_use]
    pub fn accepted(&self) -> Codes {
        let usual = || Codes(vec![100..=103, 200..=299]);
        self.accept.clone().unwrap_or_else(usual)
    }

    #[must_use]
    pub fn fragments(&self) -> Fragments {
        self.include_fragments.unwrap_or(Fragments {
            anchors: true,
            text: false,
        })
    }

    pub(crate) fn named_hosts(&self) -> HashSet<String> {
        let remaps = self.remap.iter().filter_map(|rule| {
            let (_, to) = rule.trim().split_once(char::is_whitespace)?;
            host_of(to)
        });
        let base = self.base_url.as_deref().and_then(host_of);
        let hosts = self.hosts.keys().filter_map(|name| host_name(name));
        let private = self.private_hosts.iter().cloned();
        hosts.chain(private).chain(base).chain(remaps).collect()
    }

    #[must_use]
    pub fn sources(&self) -> &str {
        &self.sources
    }

    #[must_use]
    pub fn file(&self) -> &'static str {
        self.file.unwrap_or("lychee.toml")
    }

    #[must_use]
    pub fn without_effect(&self) -> Vec<&'static str> {
        let on = |switch: Option<bool>| switch == Some(true);
        let old_tls = matches!(self.min_tls, Some(Tls::V10 | Tls::V11));
        [
            ("archive", self.archive.is_some()),
            ("cookie_jar", self.cookie_jar.is_some()),
            ("default_extension", self.default_extension.is_some()),
            ("dump", on(self.dump)),
            ("dump_inputs", on(self.dump_inputs)),
            ("extensions", self.extensions.is_some()),
            ("files_from", self.files_from.is_some()),
            ("format", self.format.is_some()),
            ("generate", self.generate.is_some()),
            ("glob_ignore_case", on(self.glob_ignore_case)),
            ("hidden", on(self.hidden)),
            ("host_stats", on(self.host_stats)),
            ("min_tls", old_tls),
            ("no_ignore", on(self.no_ignore)),
            ("output", self.output.is_some()),
            ("skip_missing", on(self.skip_missing)),
            ("suggest", on(self.suggest)),
        ]
        .into_iter()
        .filter_map(|(name, is_set)| is_set.then_some(name))
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(files: &[(&str, &str)]) -> Result<Settings, Unusable> {
        let folder = tempfile::tempdir().unwrap();
        for (name, text) in files {
            std::fs::write(folder.path().join(name), text).unwrap();
        }
        Settings::read(folder.path())
    }

    #[test]
    fn codes_are_numbers_and_ranges() {
        for (given, held, others) in [
            ("accept = 200", &[200][..], &[201, 199][..]),
            ("accept = \"200..=204, 429\"", &[200, 204, 429], &[205, 428]),
            ("accept = [\"200..205\", 500]", &[204, 500], &[205]),
            ("accept = \"..=102,999..\"", &[100, 102, 999], &[103, 998]),
        ] {
            let codes = read(&[("lychee.toml", given)]).unwrap().accept.unwrap();
            assert!(held.iter().all(|code| codes.holds(*code)), "{given}");
            assert!(!others.iter().any(|code| codes.holds(*code)), "{given}");
        }
        for wrong in ["\"x\"", "\"300..200\"", "[\"1\"]", "1200"] {
            assert!(read(&[("lychee.toml", &format!("accept = {wrong}"))]).is_err());
        }
    }

    #[test]
    fn times_are_read_as_lychee_reads_them() {
        for (text, wanted) in [
            ("0", Some(0)),
            ("50ms", Some(50)),
            ("1d", Some(86_400_000)),
            ("1h 30m", Some(5_400_000)),
            ("2days 3s", Some(172_803_000)),
            ("5", None),
            ("", None),
            ("3 parsecs", None),
        ] {
            assert_eq!(duration(text), wanted.map(Duration::from_millis), "{text}");
        }
    }

    #[test]
    fn the_first_file_with_settings_counts() {
        let cargo = "[package]\nname = \"a\"\n[workspace.metadata.lychee]\ntimeout = 3\n";
        let python = "[tool.lychee]\ntimeout = 4\n";
        let package = "{\"lychee\":{\"timeout\":5}}";
        let plain = "{\"name\":\"lychee-user\"}";
        for (files, timeout, file) in [
            (
                &[("Cargo.toml", cargo), ("lychee.toml", "timeout = 2")][..],
                2,
                "lychee.toml",
            ),
            (
                &[("pyproject.toml", python), ("Cargo.toml", cargo)],
                3,
                "Cargo.toml",
            ),
            (
                &[("pyproject.toml", python), ("package.json", package)],
                4,
                "pyproject.toml",
            ),
            (
                &[
                    ("Cargo.toml", "[package]\nname = \"a\"\n"),
                    ("package.json", package),
                ],
                5,
                "package.json",
            ),
        ] {
            let settings = read(files).unwrap();
            assert_eq!((settings.timeout, settings.file()), (Some(timeout), file));
        }
        assert_eq!(read(&[("package.json", plain)]).unwrap().timeout, None);
    }

    #[test]
    fn hosts_are_named_by_settings() {
        let text = "base_url = \"http://docs.corp/x\"\nremap = [\"https://a.dev/(.*) http://localhost:3000/$1\", \"b http://$1.dev/\", \"c http://127.0.0.1:$1/\", \"d http://[::1]:80/\", \"e http://me:pw@side.corp$1\"]\n[hosts.\"Wiki.Corp\"]\n";
        let mut settings = read(&[("lychee.toml", text)]).unwrap();
        settings.private_hosts.push("10.0.0.1".to_owned());
        let mut named: Vec<String> = settings.named_hosts().into_iter().collect();
        named.sort();
        assert_eq!(
            named,
            [
                "10.0.0.1",
                "127.0.0.1",
                "[::1]",
                "docs.corp",
                "localhost",
                "side.corp",
                "wiki.corp"
            ]
        );
    }

    #[test]
    fn a_host_is_a_name_or_an_address() {
        for (given, wanted) in [
            ("Wiki.Corp", Some("wiki.corp")),
            ("127.0.0.1", Some("127.0.0.1")),
            ("::1", Some("[::1]")),
            ("[::1]", Some("[::1]")),
            ("localhost:3000", None),
            ("http://localhost", None),
            ("a/b", None),
            ("*.corp", None),
            ("", None),
        ] {
            assert_eq!(host_name(given).as_deref(), wanted, "{given}");
        }
    }

    #[test]
    fn ignore_files_add_patterns() {
        let settings = read(&[
            (
                "lychee.toml",
                "exclude = [\"a\"]\nexclude_file = [\"more\"]\n",
            ),
            (".lycheeignore", "# note\n\nb\n"),
            ("more", "c\n"),
        ])
        .unwrap();
        assert_eq!(settings.exclude, ["a", "b", "c"]);
    }

    #[test]
    fn settings_without_effect_are_named_and_unknown_ones_refused() {
        let text = "verbose = \"info\"\nno_progress = true\nformat = \"json\"\ncookie_jar = \"a\"\nhidden = false\nsuggest = true\nmin_tls = \"TLSv1_0\"\n";
        let settings = read(&[("lychee.toml", text)]).unwrap();
        assert_eq!(
            settings.without_effect(),
            ["cookie_jar", "format", "min_tls", "suggest"]
        );
        let error = read(&[("lychee.toml", "min_tls = \"TLSv1.3\"\n")])
            .unwrap_err()
            .to_string();
        assert!(error.contains("TLSv1_3"), "{error}");
        let error = read(&[("lychee.toml", "time_out = 3\n")])
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("lychee.toml") && error.contains("time_out"),
            "{error}"
        );
    }

    #[test]
    fn older_names_and_values_are_read() {
        let settings = read(&[(
            "lychee.toml",
            "include_fragments = true\nbase = \"https://a.dev/\"\n",
        )])
        .unwrap();
        let anchors = Fragments {
            anchors: true,
            text: false,
        };
        assert_eq!(settings.include_fragments, Some(anchors));
        assert_eq!(settings.base_url.as_deref(), Some("https://a.dev/"));
    }

    #[test]
    fn the_whole_example_of_lychee_is_understood() {
        let settings =
            read(&[("lychee.toml", include_str!("../tests/lychee.example.toml"))]).unwrap();
        assert_eq!(settings.host_concurrency, Some(5));
        assert_eq!(settings.max_cache_age, Some(Duration::from_hours(48)));
        assert_eq!(settings.hosts.len(), 1);
    }
}

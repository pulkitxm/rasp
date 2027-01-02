use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::SystemTime;

use anyhow::{Result, bail};
use regex::Regex;
use serde::Deserialize;

use super::lint_cache::{Dependency, Linted};
use super::managed::{Archive, Asset, Tool};
use super::{Found, run_tool_with};
#[derive(Debug, Clone, serde::Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
pub(crate) enum Setting {
    Text(String),
    Integer(i64),
    Float(f64),
}

impl std::fmt::Display for Setting {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Text(text) => f.write_str(text),
            Self::Integer(number) => write!(f, "{number}"),
            Self::Float(number) => write!(f, "{number}"),
        }
    }
}

#[derive(Debug, Clone, Default, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct LinksLint {
    #[serde(default)]
    online: bool,
    max_cache_age: Option<Setting>,
    max_concurrency: Option<Setting>,
    host_concurrency: Option<Setting>,
    host_request_interval: Option<Setting>,
    max_retries: Option<Setting>,
    timeout: Option<Setting>,
}
use crate::diagnostic::Severity;
use crate::text::Text;

impl LinksLint {
    pub(crate) const fn online(&self) -> bool {
        self.online
    }
}

pub(crate) static LYCHEE: Tool = Tool {
    name: "lychee",
    version: "0.24.2",
    env: "RASP_LYCHEE",
    assets: &[
        Asset {
            target: "linux-x86_64",
            url: "https://github.com/lycheeverse/lychee/releases/download/lychee-v0.24.2/lychee-x86_64-unknown-linux-musl.tar.gz",
            sha256: "73657a111819a30c47c08352896796f23d64e4eb2b3ed39b6d32149241566fc5",
            archive: Archive::TarGz,
            member: "lychee-x86_64-unknown-linux-musl/lychee",
        },
        Asset {
            target: "linux-aarch64",
            url: "https://github.com/lycheeverse/lychee/releases/download/lychee-v0.24.2/lychee-aarch64-unknown-linux-musl.tar.gz",
            sha256: "5d0b0e3aeab240f41920c633a6eaf97599be6eedda034b36e858ede7dba5e535",
            archive: Archive::TarGz,
            member: "lychee-aarch64-unknown-linux-musl/lychee",
        },
        Asset {
            target: "macos-x86_64",
            url: "https://github.com/lycheeverse/lychee/releases/download/lychee-v0.24.2/lychee-x86_64-apple-darwin.tar.gz",
            sha256: "887503a9cff667d322b8d0892b40bf49976eb9507af8483220a3706cdad55978",
            archive: Archive::TarGz,
            member: "lychee-x86_64-apple-darwin/lychee",
        },
        Asset {
            target: "macos-aarch64",
            url: "https://github.com/lycheeverse/lychee/releases/download/lychee-v0.24.2/lychee-aarch64-apple-darwin.tar.gz",
            sha256: "c9d3740ea2d891854d37116c9fba840f37b6e7c89d330e7db84ac333631c4977",
            archive: Archive::TarGz,
            member: "lychee-aarch64-apple-darwin/lychee",
        },
        Asset {
            target: "windows-x86_64",
            url: "https://github.com/lycheeverse/lychee/releases/download/lychee-v0.24.2/lychee-x86_64-pc-windows-msvc.zip",
            sha256: "32975d1493ee1a975d6bb41e4fb56fe419cb442ded628bb772ba2e614acfacad",
            archive: Archive::Zip,
            member: "lychee-x86_64-pc-windows-msvc/lychee.exe",
        },
    ],
};

pub(crate) fn is_markdown(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| matches!(ext, "md" | "markdown" | "mdx"))
}

#[derive(Deserialize)]
#[expect(
    clippy::struct_field_names,
    reason = "the names are lychee's JSON keys"
)]
struct Report {
    #[serde(default)]
    success_map: BTreeMap<String, Vec<Entry>>,
    error_map: BTreeMap<String, Vec<Entry>>,
    #[serde(default)]
    timeout_map: BTreeMap<String, Vec<Entry>>,
}

impl Report {
    fn note_targets(&self, root: &Path, targets: &mut BTreeMap<String, BTreeSet<Target>>) {
        let good = self.success_map.iter().map(|page| (page, true));
        let bad = self.error_map.iter().map(|page| (page, false));
        for ((input, entries), is_good) in good.chain(bad) {
            let checked = targets
                .entry(crate::engine::relative(root, &root.join(input)))
                .or_default();
            checked.extend(entries.iter().filter_map(|entry| {
                let url = url::Url::parse(&entry.url).ok()?;
                let path = url.to_file_path().ok()?;
                let is_there = match rule(&entry.status.text) {
                    "links/missing-file" => Some(false),
                    "links/missing-fragment" => Some(true),
                    _ => is_good.then_some(true),
                };
                if url.fragment().is_some() && path.is_dir() {
                    let page = path.join("README.md");
                    let is_there = Some(page.is_file());
                    return Some((page, true, is_there));
                }
                Some((path, url.fragment().is_some(), is_there))
            }));
        }
    }
}

#[derive(Deserialize)]
struct Entry {
    url: String,
    status: Status,
    span: Option<Span>,
}

#[derive(Deserialize)]
struct Status {
    text: String,
}

#[derive(Deserialize)]
struct Span {
    line: usize,
    column: usize,
}

const NEEDS_SITE_ROOT: &str = "Cannot resolve root-relative link";

fn rule(status: &str) -> &'static str {
    if status.starts_with("File not found") {
        "links/missing-file"
    } else if status.starts_with("Cannot find fragment") {
        "links/missing-fragment"
    } else {
        "links/broken"
    }
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&byte) = bytes.get(i) {
        let hex = bytes
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        if let (b'%', Some(value)) = (byte, hex) {
            out.push(value);
            i += 3;
        } else {
            out.push(byte);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn target(root: &Path, url: &str) -> String {
    url.strip_prefix("file://").map_or_else(
        || url.to_owned(),
        |path| {
            let path = decode(path.trim_start_matches('/'));
            let path = if cfg!(windows) {
                PathBuf::from(path)
            } else {
                PathBuf::from(format!("/{path}"))
            };
            crate::engine::relative(root, &path)
        },
    )
}

static NAMED_IN_COMMENT: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\{\s*/\*\s*#?([^\s*]+)\s*\*/\s*\}").ok());

static ANCHOR: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r#"(?i)<[a-z][a-z0-9]*\b(?:[^<>"']|"[^"]*"|'[^']*')*?\s(?:id|name)\s*=\s*(?:"([^"<>]+)"|'([^'<>]+)')"#).ok()
});

static MARKUP: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\[([^\]]*)\]\([^)]*\)|<[^>]*>|\{[^}]*\}").ok());

fn heading_ids(text: &str, every: bool) -> HashSet<String> {
    let mut ids = HashSet::new();
    let mut slugs = HashMap::new();
    let mut fence: Option<&str> = None;
    for line in text.lines() {
        let line = line.trim_start();
        let ticks = line.len() - line.trim_start_matches(['`', '~']).len();
        if let Some(open) = fence {
            if line.starts_with(open) {
                fence = None;
            }
            continue;
        }
        if ticks >= 3 {
            fence = line.get(..ticks);
            continue;
        }
        if every && let Some(anchor) = ANCHOR.as_ref().filter(|_| line.contains('<')) {
            let named = anchor.captures_iter(line);
            let named = named.filter_map(|found| found.get(1).or_else(|| found.get(2)));
            ids.extend(named.map(|id| id.as_str().to_lowercase()));
        }
        let title = line.trim_start_matches('#');
        if title.len() == line.len() || !title.starts_with([' ', '\t']) {
            continue;
        }
        if let Some(named) = NAMED_IN_COMMENT
            .as_ref()
            .and_then(|regex| regex.captures(title))
            .and_then(|found| found.get(1))
        {
            _ = ids.insert(named.as_str().to_lowercase());
        } else if every && let Some(markup) = MARKUP.as_ref() {
            let slug: String = markup
                .replace_all(title, "$1")
                .trim()
                .trim_end_matches('#')
                .trim_end()
                .to_lowercase()
                .chars()
                .filter_map(|c| match c {
                    ' ' => Some('-'),
                    '-' | '_' => Some(c),
                    _ => c.is_alphanumeric().then_some(c),
                })
                .collect();
            let count = slugs.entry(slug.clone()).or_insert(0_usize);
            _ = ids.insert(if *count == 0 {
                slug
            } else {
                format!("{slug}-{count}")
            });
            *count += 1;
        }
    }
    ids
}

fn is_heading(url: &str, known: &mut HashMap<(PathBuf, bool), HashSet<String>>) -> bool {
    let Some((path, fragment)) = url::Url::parse(url).ok().and_then(|url| {
        Some((
            url.to_file_path().ok()?,
            decode(url.fragment()?).to_lowercase(),
        ))
    }) else {
        return false;
    };
    let on_github = fragment.strip_prefix("user-content-");
    let ids =
        known
            .entry((path, on_github.is_some()))
            .or_insert_with_key(|(path, is_on_github)| {
                let is_folder = path.is_dir();
                let text = if is_folder {
                    rasp_write::own_utf8(&path.join("README.md"))
                } else {
                    rasp_write::own_utf8(path)
                };
                let text = text.unwrap_or_default();
                let marked = text.strip_prefix('\u{feff}');
                let every = *is_on_github
                    || is_folder
                    || marked.is_some()
                    || path.extension().is_some_and(|ext| ext == "mdx");
                heading_ids(marked.unwrap_or(&text), every)
            });
    ids.contains(&fragment) || on_github.is_some_and(|id| ids.contains(id))
}

const TEMPLATE_MARKS: &[&str] = &["{{", "{%", "<%", "${"];

const SITE_MARKS: &[&str] = &[
    ".vitepress",
    ".vuepress",
    "_sidebar.md",
    "_toctree.yml",
    "astro.config.js",
    "astro.config.mjs",
    "astro.config.ts",
    "docusaurus.config.js",
    "docusaurus.config.mjs",
    "docusaurus.config.ts",
    "mint.json",
];

const MARKS_OF_PAGES_IN_HTML: &[&str] = &[
    "_bookdown.yml",
    "_config.yaml",
    "_config.yml",
    "_quarto.yml",
    "book.toml",
    "conf.py",
    "docfx.json",
    "mkdocs.yaml",
    "mkdocs.yml",
];

fn is_filled_in_later(url: &str) -> bool {
    let url = decode(url);
    TEMPLATE_MARKS.iter().any(|mark| url.contains(mark))
}

const PAGES_OF_A_REPOSITORY: &[&str] = &[
    "actions",
    "archive",
    "blob",
    "branches",
    "commit",
    "commits",
    "compare",
    "contributors",
    "discussions",
    "fork",
    "forks",
    "graphs",
    "issues",
    "labels",
    "milestones",
    "network",
    "packages",
    "projects",
    "pull",
    "pulls",
    "raw",
    "releases",
    "security",
    "stargazers",
    "tags",
    "tree",
    "wiki",
];

fn is_a_page_of_the_host(root: &Path, path: &Path) -> bool {
    let top = root
        .ancestors()
        .find(|folder| folder.join(".git").exists())
        .unwrap_or(root);
    let Some(beside) = top.parent() else {
        return false;
    };
    beside
        .parent()
        .and_then(|above| path.strip_prefix(above).ok())
        .and_then(|rest| rest.components().next()?.as_os_str().to_str())
        .is_some_and(|name| PAGES_OF_A_REPOSITORY.contains(&name))
        && !path.starts_with(beside)
}

const ENDINGS_OF_FILES: &[&str] = &[
    "avif", "bmp", "css", "gif", "htm", "html", "ico", "jpeg", "jpg", "js", "json", "markdown",
    "md", "mdx", "mp4", "pdf", "png", "svg", "tif", "tiff", "ts", "txt", "webm", "webp", "xml",
    "yaml", "yml",
];

fn is_a_mail_address_after_other_letters(path: &Path) -> bool {
    let name = path.file_name().and_then(std::ffi::OsStr::to_str);
    let Some((before, host)) = name.and_then(|name| name.split_once('@')) else {
        return false;
    };
    let name = before.trim_start_matches(|c: char| !c.is_ascii());
    let is_inside = before.contains(|c: char| !c.is_ascii());
    let host = host
        .split(|c: char| !c.is_ascii())
        .next()
        .unwrap_or_default();
    let ending = host.rsplit_once('.').map(|(_, ending)| ending);
    is_inside
        && !name.is_empty()
        && ending.is_some_and(|ending| {
            let ending = ending.to_ascii_lowercase();
            !ENDINGS_OF_FILES.contains(&ending.as_str())
        })
}

fn is_not_on_this_disk(root: &Path, url: &str) -> bool {
    let Ok(url) = url::Url::parse(url) else {
        return false;
    };
    if url.scheme() == "file" && url.host_str().is_some_and(|host| !host.is_empty()) {
        return true;
    }
    url.to_file_path().is_ok_and(|path| {
        is_a_page_of_the_host(root, &path) || is_a_mail_address_after_other_letters(&path)
    })
}

fn page_it_is_built_from(
    root: &Path,
    input: &str,
    url: &str,
    looked_up: &mut BTreeSet<Target>,
) -> Option<PathBuf> {
    let path = url::Url::parse(url).ok()?.to_file_path().ok()?;
    let mut look = |path: PathBuf| {
        let is_there = path.exists();
        _ = looked_up.insert((path.clone(), false, Some(is_there)));
        is_there.then_some(path)
    };
    let name = path.file_name()?.to_str()?;
    let stem = name.strip_suffix(".html");
    let source = stem.unwrap_or(name);
    let page = look(path.with_file_name(format!("{source}.md")))
        .or_else(|| look(path.with_file_name(format!("{source}.mdx"))))
        .or_else(|| {
            (stem == Some("index"))
                .then(|| look(path.with_file_name("README.md")))
                .flatten()
        })?;
    let marks = if stem.is_some() {
        MARKS_OF_PAGES_IN_HTML
    } else {
        &[]
    };
    root.join(input)
        .ancestors()
        .skip(1)
        .take_while(|folder| folder.starts_with(root))
        .any(|folder| {
            let mut marks = SITE_MARKS.iter().chain(marks);
            marks.any(|mark| look(folder.join(mark)).is_some())
        })
        .then_some(page)
}

static NAMED_PLACE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r#"\{[^}\n]*?#([\w:.-]+)|\b(?:id|name)\s*=\s*["']?([\w:.-]+)"#).ok()
});

const TAKES_IN_MORE_TEXT: &[&str] = &["{{", "{%", "--8<--", "@include"];

fn may_have_the_place(text: &str, fragment: &str) -> bool {
    let plain = |text: &str| -> String {
        let letters = text.chars().filter(|c| c.is_alphanumeric());
        letters.flat_map(char::to_lowercase).collect()
    };
    let wanted = plain(fragment);
    let counted = fragment.trim_end_matches(|c: char| c.is_ascii_digit());
    let without_count = plain(counted);
    let is_it = |found: &str| {
        let found = plain(found);
        found == wanted || found == without_count
    };
    let named = NAMED_PLACE.as_ref();
    let markup = MARKUP.as_ref();
    without_count.is_empty()
        || TAKES_IN_MORE_TEXT.iter().any(|mark| text.contains(mark))
        || text.lines().any(|line| {
            let title = markup.map_or(Cow::Borrowed(line), |markup| markup.replace_all(line, "$1"));
            let is_spelled_in_another_way =
                fragment.is_ascii() && line.starts_with('#') && !plain(&title).is_ascii();
            is_spelled_in_another_way || is_it(&title)
        })
        || named.is_some_and(|named| {
            let places = named.captures_iter(text);
            places
                .filter_map(|found| found.get(1).or_else(|| found.get(2)))
                .any(|place| is_it(place.as_str()))
        })
}

fn lacks_the_place(page: &Path, url: &str) -> bool {
    let fragment = url::Url::parse(url)
        .ok()
        .and_then(|url| Some(decode(url.fragment()?)));
    fragment.is_some_and(|fragment| {
        rasp_write::own_utf8(page).is_some_and(|text| !may_have_the_place(&text, &fragment))
    })
}

fn broken_rule(
    root: &Path,
    input: &str,
    entry: &Entry,
    headings: &mut HashMap<(PathBuf, bool), HashSet<String>>,
    targets: &mut BTreeMap<String, BTreeSet<Target>>,
) -> Option<&'static str> {
    let url = entry.url.as_str();
    let rule = rule(&entry.status.text);
    if rule == "links/missing-fragment" && is_heading(url, headings) {
        return None;
    }
    if rule != "links/missing-file" {
        return Some(rule);
    }
    if is_filled_in_later(url) || is_not_on_this_disk(root, url) {
        return None;
    }
    let looked_up = targets.entry(input.to_owned()).or_default();
    let Some(page) = page_it_is_built_from(root, input, url, looked_up) else {
        return Some(rule);
    };
    _ = looked_up.insert((page.clone(), true, Some(true)));
    lacks_the_place(&page, url).then_some("links/missing-fragment")
}

fn message(root: &Path, entry: &Entry, rule: &str) -> String {
    let status = entry.status.text.as_str();
    if rule == "links/missing-fragment" && !status.starts_with("Cannot find fragment") {
        return format!("Cannot find fragment: {}", target(root, &entry.url));
    }
    if status.contains("Empty URL found") {
        return "The link is empty".to_owned();
    }
    format!(
        "{}: {}",
        status.trim_end_matches('.'),
        target(root, &entry.url)
    )
}

pub(crate) fn lychee_args(options: &LinksLint, online: bool) -> Vec<String> {
    let mut args = Vec::new();
    if online || options.online {
        args.push("--cache".to_owned());
        let settings = [
            ("max-cache-age", &options.max_cache_age, "1d"),
            ("max-concurrency", &options.max_concurrency, "16"),
            ("host-concurrency", &options.host_concurrency, "4"),
            (
                "host-request-interval",
                &options.host_request_interval,
                "100ms",
            ),
            ("max-retries", &options.max_retries, "2"),
            ("timeout", &options.timeout, "20"),
        ];
        for (flag, value, default) in settings {
            let value = value
                .as_ref()
                .map_or_else(|| default.to_owned(), ToString::to_string);
            args.push(format!("--{flag}={value}"));
        }
    } else {
        args.push("--offline".to_owned());
    }
    args.extend(["--include-fragments", "--no-progress", "--format", "json"].map(str::to_owned));
    args
}

type Target = (PathBuf, bool, Option<bool>);

pub(crate) fn lint(
    root: &Path,
    files: &[PathBuf],
    options: &LinksLint,
    online: bool,
    track: bool,
) -> Result<Linted> {
    let mut base = lychee_args(options, online);
    if track {
        base.push("--verbose".to_owned());
    }
    let reports = crate::crash::folder()?;
    let roots = crate::schema::fetch::root_file(reports.path())?;
    let settings: Vec<_> = roots
        .iter()
        .map(|file| ("SSL_CERT_FILE", file.as_path()))
        .collect();
    let mut found = Vec::new();
    let mut headings = HashMap::new();
    let started = SystemTime::now();
    let mut targets: BTreeMap<String, BTreeSet<Target>> = BTreeMap::new();
    let written = reports.path().join("report.json");
    base.push(format!("--output={}", written.display()));
    for chunk in files.chunks(256) {
        let mut args = base.clone();
        args.extend(
            chunk
                .iter()
                .map(|p| super::argument(&globset::escape(&crate::engine::relative(root, p)))),
        );
        let output = run_tool_with(
            &LYCHEE,
            &args,
            &settings,
            None,
            Some(root),
            crate::child::Limits::per_file(chunk.len()),
        )?;
        let report = rasp_write::read(&written)
            .ok()
            .and_then(|json| serde_json::from_slice::<Report>(&json).ok());
        let Some(report) = report else {
            bail!("lychee failed: {}", super::reason(&output));
        };
        std::fs::remove_file(&written)?;
        report.note_targets(root, &mut targets);
        for (input, entries) in report.error_map.into_iter().chain(report.timeout_map) {
            let path = crate::engine::relative(root, &root.join(&input));
            for entry in entries {
                let Some(rule) = broken_rule(root, &path, &entry, &mut headings, &mut targets)
                else {
                    continue;
                };
                let (line, column) = entry
                    .span
                    .as_ref()
                    .map_or((1, 1), |span| (span.line, span.column));
                if entry.status.text.contains(NEEDS_SITE_ROOT) {
                    found.push(super::unchecked::site_link(path.clone(), line, column));
                    continue;
                }
                found.push(Found {
                    rule: rule.into(),
                    severity: Severity::Error,
                    path: Text::from(&path),
                    line,
                    column,
                    end_line: line,
                    end_column: column,
                    message: message(root, &entry, rule).into(),
                    has_fix: false,
                    fixes: Vec::new(),
                });
            }
        }
    }
    let mut seen: HashMap<Target, Dependency> = HashMap::new();
    let deps = targets
        .into_iter()
        .map(|(input, checked)| {
            let observed = checked
                .into_iter()
                .map(|target| {
                    seen.entry(target)
                        .or_insert_with_key(|(path, content, is_there)| {
                            Dependency::linted(path.clone(), *content, *is_there, started)
                        })
                        .clone()
                })
                .collect();
            (input, observed)
        })
        .collect();
    Ok(Linted {
        found,
        deps,
        ..Linted::default()
    })
}

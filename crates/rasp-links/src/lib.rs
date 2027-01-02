mod cache;
mod charset;
mod exchange;
mod extract;
mod files;
mod filter;
mod fragments;
mod guard;
mod html;
mod logins;
mod mail;
mod markdown;
mod quirks;
mod resolve;
mod settings;
mod web;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use rayon::prelude::*;
use regex::Regex;
use url::Url;

use crate::cache::Cache;
use crate::extract::{Kind, Reads};
use crate::files::Files;
use crate::filter::Filter;
use crate::resolve::Bases;
pub use crate::settings::{Codes, Fragments, Host, Settings, Tls, Unusable, duration, host_name};
pub use crate::web::Net;
use crate::web::Web;

pub const ENGINE: &str = "lychee";

const DAY: Duration = Duration::from_hours(24);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skip {
    Busy,
    Slow,
    Private,
    Closed,
}

impl Skip {
    const fn reason(self) -> &'static str {
        match self {
            Self::Busy => "asks for fewer requests",
            Self::Slow => "took too much time",
            Self::Private => "is in a private network and no setting names it",
            Self::Closed => "turns programs away",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    NoFile,
    NoIndex,
    NoAnchor,
    NoSiteRoot,
    NoHost(String),
    NotAsked(Skip, String),
    Other(String),
}

impl fmt::Display for Why {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoFile => "File not found. Check if file exists and path is correct",
            Self::NoIndex => "Cannot find index file within directory",
            Self::NoAnchor => "Cannot find fragment",
            Self::NoSiteRoot => "Cannot resolve root-relative link",
            Self::NotAsked(skip, host) => {
                let reason = skip.reason();
                return write!(f, "{host} {reason}, so the link was not checked");
            }
            Self::NoHost(reason) | Self::Other(reason) => reason,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Fine,
    LeftOut,
    Broken(Why),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub target: String,
    pub line: usize,
    pub column: usize,
    pub outcome: Outcome,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Seen {
    pub path: PathBuf,
    pub is_read: bool,
    pub is_there: bool,
}

#[derive(Debug)]
pub struct Page {
    pub path: PathBuf,
    pub links: Vec<Link>,
    pub seen: BTreeSet<Seen>,
}

struct Lines<'a> {
    text: &'a str,
    starts: Vec<usize>,
}

impl<'a> Lines<'a> {
    fn new(text: &'a str) -> Self {
        let starts = text.match_indices('\n').map(|(at, _)| at + 1);
        Self {
            text,
            starts: std::iter::once(0).chain(starts).collect(),
        }
    }

    fn place(&self, at: usize) -> (usize, usize) {
        let line = self.starts.partition_point(|start| *start <= at);
        let start = self.starts.get(line.saturating_sub(1)).copied();
        let at = self.text.floor_char_boundary(at);
        let before = self.text.get(start.unwrap_or_default()..at);
        (line, before.map_or(0, |before| before.chars().count()) + 1)
    }
}

struct Checker<'a> {
    root: &'a Path,
    settings: &'a Settings,
    bases: Bases,
    filter: Filter,
    files: Files,
    left_paths: Vec<Regex>,
}

fn leaves(pattern: &Regex, path: &str) -> bool {
    let is_named = pattern.is_match(path);
    let path = path.replace(std::path::MAIN_SEPARATOR, "/");
    let whole = format!("./{path}");
    let given = pattern.as_str().trim_start_matches('^');
    let names_it = ["./", r"\./"].iter().any(|here| given.starts_with(here));
    let (_, ending) = path.rsplit_once('.').unwrap_or_default();
    let fits_any = ["./\u{1}.", "./\u{1}/\u{1}.", "./zqxj.", "./zqxj/zqxj."]
        .iter()
        .any(|other| pattern.is_match(&format!("{other}{ending}")));
    is_named
        || pattern.is_match(&path)
        || pattern.find_iter(&whole).any(|found| match found.start() {
            0 => (names_it || !fits_any) && found.end() > "./".len(),
            at => at < "./".len(),
        })
}

impl<'a> Checker<'a> {
    fn new(root: &'a Path, settings: &'a Settings, is_online: bool) -> Result<Self, String> {
        let bases = Bases::new(
            root,
            settings.base_url.as_deref(),
            settings.root_dir.as_deref(),
        )?;
        let wiki = if settings.include_wikilinks == Some(true) {
            let folder = bases
                .folder()
                .ok_or("`include_wikilinks` needs a `base_url` that is a folder")?;
            Some(files::names_below(&folder))
        } else {
            None
        };
        Ok(Self {
            root,
            settings,
            bases,
            filter: Filter::new(settings, is_online)?,
            files: Files::new(
                settings.fallback_extensions.clone(),
                settings.index_files.clone(),
                settings.fragments(),
                wiki,
            ),
            left_paths: filter::patterns("exclude_path", &settings.exclude_path)?
                .patterns()
                .iter()
                .filter_map(|pattern| Regex::new(pattern).ok())
                .collect(),
        })
    }

    fn text(&self, path: &Path) -> Result<Option<String>, String> {
        let Some(command) = &self.settings.preprocess else {
            return Ok(rasp_write::own_file(path)
                .map(|bytes| String::from_utf8_lossy(&bytes).into_owned()));
        };
        let name = &command.command;
        let failed = |reason: String| format!("the `preprocess` command `{name}` failed: {reason}");
        let output = Command::new(name)
            .arg(path)
            .current_dir(self.root)
            .output()
            .map_err(|error| failed(error.to_string()))?;
        if output.status.success() {
            Ok(Some(String::from_utf8_lossy(&output.stdout).into_owned()))
        } else {
            let said = String::from_utf8_lossy(&output.stderr);
            Err(failed(format!("{}: {}", output.status, said.trim())))
        }
    }

    fn page(&self, path: &Path) -> Result<Page, String> {
        let mut page = Page {
            path: path.to_owned(),
            links: Vec::new(),
            seen: BTreeSet::new(),
        };
        let _working = rasp_crash::working(ENGINE, path);
        let shown = path.strip_prefix(self.root).unwrap_or(path);
        let shown = shown.to_string_lossy();
        if self
            .left_paths
            .iter()
            .any(|pattern| leaves(pattern, &shown))
        {
            return Ok(page);
        }
        let (Some(text), Ok(base)) = (self.text(path)?, Url::from_file_path(path)) else {
            return Ok(page);
        };
        let lines = Lines::new(&text);
        let reads = Reads {
            verbatim: self.settings.include_verbatim == Some(true),
            wikilinks: self.settings.include_wikilinks == Some(true),
        };
        for raw in extract::links(Kind::of(path), &text, reads) {
            let (line, column) = lines.place(raw.at);
            let (target, outcome) = self.link(&base, &raw.text, &mut page.seen);
            page.links.push(Link {
                target,
                line,
                column,
                outcome,
            });
        }
        Ok(page)
    }

    fn link(&self, page: &Url, text: &str, seen: &mut BTreeSet<Seen>) -> (String, Outcome) {
        let mut url = match self.bases.resolve(page, text) {
            Ok(url) => url,
            Err(why) => return (text.trim().to_owned(), Outcome::Broken(why)),
        };
        match self.filter.remapped(&url) {
            Ok(Some(new)) => url = new,
            Ok(None) => {}
            Err(reason) => return (url.into(), Outcome::Broken(Why::Other(reason))),
        }
        if self.filter.leaves_out(&url) {
            return (url.into(), Outcome::LeftOut);
        }
        let outcome = match url.scheme() {
            "file" => match self.files.check(&url, seen) {
                Ok(()) => Outcome::Fine,
                Err(why) => Outcome::Broken(why),
            },
            _ => Outcome::Fine,
        };
        (url.into(), outcome)
    }
}

fn ask(root: &Path, settings: &Settings, net: Net, pages: &mut [Page]) -> Result<(), String> {
    let mut places: BTreeMap<String, Vec<(usize, usize)>> = BTreeMap::new();
    for (index, page) in pages.iter().enumerate() {
        for (place, link) in page.links.iter().enumerate() {
            if link.outcome == Outcome::Fine && !link.target.starts_with("file:") {
                places
                    .entry(link.target.clone())
                    .or_default()
                    .push((index, place));
            }
        }
    }
    let accept = settings.accepted();
    let is_cached = settings.cache != Some(false);
    let mut cache = if is_cached {
        let most = settings.max_cache_age.unwrap_or(DAY);
        Cache::read(root, most, |code| accept.holds(code))
    } else {
        Cache::default()
    };
    let fragments = settings.fragments();
    let needs_its_anchor = |target: &str| {
        let url = Url::parse(target)
            .ok()
            .filter(|url| url.scheme() != "mailto");
        url.is_some_and(|url| fragments::is_asked(&quirks::asked(&url), fragments))
    };
    let is_known = |target: &str| cache.holds(target) && !needs_its_anchor(target);
    let mut urls = Vec::new();
    let mut mails = Vec::new();
    for target in places.keys().filter(|target| !is_known(target)) {
        match Url::parse(target) {
            Ok(url) if matches!(url.scheme(), "http" | "https") => urls.push(url),
            Ok(url) if url.scheme() == "mailto" => mails.push(url),
            _ => {
                for (page, link) in places.get(target).into_iter().flatten() {
                    settle(pages, *page, *link, &Outcome::LeftOut);
                }
            }
        }
    }
    let told = net.told;
    let web = Web::new(net, settings)?;
    let mut answers = web::check(&web, &urls);
    answers.extend(
        mail::check(&mails)
            .into_iter()
            .map(|answer| answer.map(|()| 0)),
    );
    let kept_out = |code| {
        let codes = settings.cache_exclude_status.as_ref();
        code == 0 || codes.is_some_and(|codes| codes.holds(code))
    };
    for (url, answer) in urls.iter().chain(&mails).zip(answers) {
        let outcome = match answer {
            Ok(code) => {
                if is_cached && !kept_out(code) {
                    cache.add(url.as_str(), code);
                }
                continue;
            }
            Err(why) => Outcome::Broken(why),
        };
        for (page, link) in places.get(url.as_str()).into_iter().flatten() {
            settle(pages, *page, *link, &outcome);
        }
    }
    if let Err(error) = cache.save() {
        told(format!(
            "cannot write .lycheecache, so the next run asks for every web link again: {error}"
        ));
    }
    Ok(())
}

fn settle(pages: &mut [Page], page: usize, link: usize, outcome: &Outcome) {
    let link = pages
        .get_mut(page)
        .and_then(|page| page.links.get_mut(link));
    if let Some(link) = link {
        link.outcome = outcome.clone();
    }
}

#[must_use]
pub fn has_anchors(path: &Path) -> bool {
    matches!(Kind::of(path), Kind::Markdown | Kind::Html)
}

pub fn check(
    root: &Path,
    files: &[PathBuf],
    settings: &Settings,
    net: Option<Net>,
) -> Result<Vec<Page>, String> {
    let checker = Checker::new(root, settings, net.is_some())?;
    let mut pages = files
        .par_iter()
        .map(|path| checker.page(path))
        .collect::<Result<Vec<_>, _>>()?;
    if let Some(net) = net {
        ask(root, settings, net, &mut pages)?;
    }
    Ok(pages)
}

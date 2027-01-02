use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use anyhow::{Result, anyhow};
use rasp_links::{Link, Net, Outcome, Page, Settings, Why};

use super::lint_cache::{Dependency, Linted};
use super::{Found, unchecked};
use crate::diagnostic::Severity;
use crate::text::Text;

#[derive(Debug, Clone, serde::Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
pub(crate) enum Setting {
    Text(String),
    Integer(u32),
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
    root_dir: Option<String>,
    #[serde(default)]
    private_hosts: Vec<String>,
}

impl LinksLint {
    pub(crate) const fn online(&self) -> bool {
        self.online
    }

    fn fill(&self, settings: &mut Settings) -> Result<()> {
        for given in &self.private_hosts {
            let host = rasp_links::host_name(given).ok_or_else(|| {
                anyhow!("`private_hosts` in [lint.links] has `{given}`, but needs the name of a host without a port, such as `localhost`")
            })?;
            settings.private_hosts.push(host);
        }
        if let Some(folder) = &self.root_dir {
            settings.root_dir = Some(PathBuf::from(folder));
        }
        put(
            &mut settings.max_cache_age,
            "max_cache_age",
            self.max_cache_age.as_ref(),
            time,
        )?;
        put(
            &mut settings.host_request_interval,
            "host_request_interval",
            self.host_request_interval.as_ref(),
            time,
        )?;
        put(
            &mut settings.max_concurrency,
            "max_concurrency",
            self.max_concurrency.as_ref(),
            number,
        )?;
        put(
            &mut settings.host_concurrency,
            "host_concurrency",
            self.host_concurrency.as_ref(),
            number,
        )?;
        put(
            &mut settings.max_retries,
            "max_retries",
            self.max_retries.as_ref(),
            number,
        )?;
        put(
            &mut settings.timeout,
            "timeout",
            self.timeout.as_ref(),
            number,
        )
    }
}

fn number<T: std::str::FromStr>(setting: &Setting) -> Option<T> {
    match setting {
        Setting::Text(text) => text.trim().parse().ok(),
        Setting::Integer(number) => number.to_string().parse().ok(),
    }
}

fn time(setting: &Setting) -> Option<Duration> {
    match setting {
        Setting::Text(text) => rasp_links::duration(text),
        Setting::Integer(number) => rasp_links::duration(&number.to_string()),
    }
}

fn put<T>(
    place: &mut Option<T>,
    name: &str,
    given: Option<&Setting>,
    read: impl Fn(&Setting) -> Option<T>,
) -> Result<()> {
    if let Some(given) = given {
        let value = read(given).ok_or_else(|| {
            let given = match given {
                Setting::Text(text) => format!("`{text}`"),
                Setting::Integer(number) => format!("`{number}`"),
            };
            anyhow!("`{name}` in [lint.links] is {given}, which rasp cannot read")
        })?;
        *place = Some(value);
    }
    Ok(())
}

const PATIENCE: Duration = Duration::from_mins(5);

static NOTES: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

pub(crate) fn take_notes() -> BTreeSet<String> {
    std::mem::take(&mut *NOTES.lock().unwrap_or_else(PoisonError::into_inner))
}

fn note(text: String) {
    _ = NOTES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(text);
}

pub(crate) fn is_markdown(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| matches!(ext, "md" | "markdown" | "mdx"))
}

#[derive(Debug, Default)]
pub(crate) struct Named {
    pub(crate) excludes: Vec<PathBuf>,
    pub(crate) index_files: Vec<String>,
}

pub(crate) fn named(root: &Path) -> Named {
    Settings::read(root).map_or_else(
        |_| Named::default(),
        |settings| Named {
            excludes: settings
                .exclude_file
                .iter()
                .map(|name| root.join(name))
                .collect(),
            index_files: settings.index_files.unwrap_or_default(),
        },
    )
}

pub(crate) fn may_hold_settings(path: &Path) -> bool {
    let is_one = path.file_name().is_some_and(|name| {
        ["Cargo.toml", "pyproject.toml", "package.json"]
            .iter()
            .any(|known| name == *known)
    });
    is_one && rasp_write::own_text(path).is_some_and(|text| text.contains("lychee"))
}

fn note_unused(settings: &Settings) {
    let unused = settings.without_effect();
    if !unused.is_empty() {
        note(format!(
            "rasp does not use {} of {}: it picks the files and prints the findings itself, and it keeps no cookies",
            unused.join(", "),
            settings.file()
        ));
    }
}

fn note_no_folder(root: &Path, options: &LinksLint, settings: &Settings) {
    let (folder, place) = match (&options.root_dir, &settings.root_dir) {
        (Some(folder), _) => (
            Path::new(folder),
            "under [lint.links] in rasp.toml".to_owned(),
        ),
        (None, Some(folder)) => (folder.as_path(), format!("in {}", settings.file())),
        (None, None) => return,
    };
    if !root.join(folder).is_dir() {
        let shown = folder.strip_prefix(root).unwrap_or(folder).display();
        note(format!(
            "`root_dir` {place} is `{shown}`, which is no folder, so every link that starts with / counts as broken"
        ));
    }
}

pub(crate) fn settings_key(root: &Path, options: &LinksLint) -> Option<String> {
    let settings = Settings::read(root).ok()?;
    note_unused(&settings);
    note_no_folder(root, options, &settings);
    let is_plain = settings.preprocess.is_none() && settings.include_wikilinks != Some(true);
    is_plain.then(|| settings.sources().to_owned())
}

fn net(wants: bool) -> Option<Net> {
    if !wants {
        return None;
    }
    if crate::variables::is_offline() {
        note("RASP_OFFLINE is set, so only links to files were checked".to_owned());
        return None;
    }
    let (api, token) = crate::github::access();
    Some(Net {
        roots: crate::schema::fetch::roots(),
        resolver: Arc::new(crate::schema::resolve::InTime),
        agent: concat!("rasp/", env!("CARGO_PKG_VERSION")).to_owned(),
        token,
        api,
        patience: PATIENCE,
        told: note,
    })
}

const fn rule(why: &Why) -> &'static str {
    match why {
        Why::NoFile => "links/missing-file",
        Why::NoAnchor => "links/missing-fragment",
        _ => "links/broken",
    }
}

fn target(root: &Path, link: &Link) -> String {
    let file = url::Url::parse(&link.target)
        .ok()
        .filter(|url| url.scheme() == "file");
    let Some((path, url)) = file.and_then(|url| Some((url.to_file_path().ok()?, url))) else {
        return link.target.clone();
    };
    let rest = &url[url::Position::AfterPath..];
    let rest = percent_encoding::percent_decode_str(rest).decode_utf8_lossy();
    format!("{}{rest}", crate::engine::relative(root, &path))
}

fn found(root: &Path, path: &str, link: &Link, why: &Why) -> Found {
    match why {
        Why::NoSiteRoot => return unchecked::site_link(path.to_owned(), link.line, link.column),
        Why::NotAsked(skip, host) => {
            return unchecked::host(*skip, host, path.to_owned(), link.line, link.column);
        }
        _ => {}
    }
    let target = target(root, link);
    let message = if target.is_empty() {
        why.to_string()
    } else {
        format!("{why}: {target}")
    };
    Found {
        rule: rule(why).into(),
        severity: Severity::Error,
        path: Text::from(path),
        line: link.line,
        column: link.column,
        end_line: link.line,
        end_column: link.column,
        message: message.into(),
        has_fix: false,
        fixes: Vec::new(),
    }
}

fn dependencies(page: Page, started: SystemTime) -> Vec<Dependency> {
    page.seen
        .into_iter()
        .map(|seen| Dependency::linted(seen.path, seen.is_read, Some(seen.is_there), started))
        .collect()
}

pub(crate) fn lint(
    root: &Path,
    files: &[PathBuf],
    options: &LinksLint,
    online: bool,
    track: bool,
) -> Result<Linted> {
    let mut settings = Settings::read(root)?;
    note_unused(&settings);
    note_no_folder(root, options, &settings);
    options.fill(&mut settings)?;
    let mut linted = Linted::default();
    let mut checked = Vec::new();
    for file in files {
        match super::begin(rasp_links::ENGINE, root, file) {
            Ok(_) => checked.push(file.clone()),
            Err(failure) => {
                linted.unlinted.push(failure.path.clone());
                linted.failed.push(failure);
            }
        }
    }
    let started = SystemTime::now();
    let net = net(online || options.online);
    if net.is_some() {
        crate::skipped::tell_that_it_waits();
    }
    let pages = rasp_links::check(root, &checked, &settings, net)
        .map_err(|reason| anyhow!("cannot use {}: {reason}", settings.file()))?;
    for page in pages {
        let path = crate::engine::relative(root, &page.path);
        for link in &page.links {
            if let Outcome::Broken(why) = &link.outcome {
                linted.found.push(found(root, &path, link, why));
            }
        }
        if track {
            drop(linted.deps.insert(path, dependencies(page, started)));
        }
    }
    Ok(linted)
}

pub(crate) const SETTING: &str = "setting for links ";

fn of_the_web(root: &Path, files: &[PathBuf], options: &LinksLint) -> Result<Vec<String>> {
    let Some(first) = files.first() else {
        return Ok(Vec::new());
    };
    let mut settings = Settings::read(root)?;
    options.fill(&mut settings)?;
    let first = crate::engine::relative(root, first);
    let time = |time: Option<Duration>| time.map(|time| format!("{time:?}"));
    let given = [
        ("max_cache_age", time(settings.max_cache_age)),
        (
            "host_request_interval",
            time(settings.host_request_interval),
        ),
        ("timeout", settings.timeout.map(|it| it.to_string())),
        ("max_retries", settings.max_retries.map(|it| it.to_string())),
        (
            "max_concurrency",
            settings.max_concurrency.map(|it| it.to_string()),
        ),
        (
            "host_concurrency",
            settings.host_concurrency.map(|it| it.to_string()),
        ),
    ];
    let given = given
        .into_iter()
        .filter_map(|(name, value)| Some((name, value?)));
    Ok(given
        .map(|(name, value)| format!("{SETTING}in {first}: {name} = {value}"))
        .collect())
}

pub(crate) fn broken(root: &Path) -> Result<BTreeSet<String>> {
    let pages = crate::engine::walk(&[root.to_owned()], true)
        .into_iter()
        .filter(|entry| !entry.is_dir)
        .map(|entry| entry.path)
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(is_markdown)
        })
        .collect();
    let tree = crate::config::Tree::new(root, None)?;
    let mut rows = BTreeSet::new();
    for group in tree.groups(pages)? {
        let options = LinksLint {
            online: false,
            ..group.home.config.lint.links.clone()
        };
        let linted = lint(root, &group.files, &options, false, false)?;
        rows.extend(of_the_web(root, &group.files, &options)?);
        rows.extend(linted.found.iter().map(|found| {
            format!(
                "{}:{}:{} {} {}",
                found.path, found.line, found.column, found.rule, found.message
            )
        }));
    }
    drop(take_notes());
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_settled(before: Option<&str>, after: Option<&str>) -> bool {
        let folder = tempfile::tempdir().unwrap();
        let there = folder.path().join("x.md");
        let page = folder.path().join("a.md");
        std::fs::write(&page, "[x](x.md#there)\n").unwrap();
        if let Some(text) = before {
            std::fs::write(&there, text).unwrap();
        }
        let started = SystemTime::now();
        let settings = Settings::default();
        let mut pages = rasp_links::check(folder.path(), &[page], &settings, None).unwrap();
        match after {
            Some(text) => std::fs::write(&there, text).unwrap(),
            None => std::fs::remove_file(&there).unwrap(),
        }
        let dependencies = dependencies(pages.remove(0), started);
        dependencies.iter().all(|one| !one.is_unsure())
    }

    #[test]
    fn a_link_target_that_changed_during_the_check_is_looked_at_again() {
        for (before, after) in [
            (None, Some("# There\n")),
            (Some("# There\n"), None),
            (Some("# Other\n"), Some("# There\n")),
            (Some("# There\n"), Some("# Other\n")),
        ] {
            assert!(!is_settled(before, after), "{before:?} {after:?}");
        }
    }

    fn filled(given: &str) -> Result<Settings> {
        let mut settings = Settings::default();
        toml::from_str::<LinksLint>(given)?.fill(&mut settings)?;
        Ok(settings)
    }

    #[test]
    fn settings_of_rasp_are_numbers_and_times() {
        let given = "max_cache_age = \"2h\"\nhost_concurrency = \"3\"\ntimeout = 5\n";
        let settings = filled(given).unwrap();
        assert_eq!(settings.max_cache_age, Some(Duration::from_hours(2)));
        assert_eq!(
            (settings.host_concurrency, settings.timeout),
            (Some(3), Some(5))
        );
        let settings = filled("private_hosts = [\"Wiki.Corp\", \"::1\"]").unwrap();
        assert_eq!(settings.private_hosts, ["wiki.corp", "[::1]"]);
        for wrong in [
            "timeout = \"soon\"",
            "host_request_interval = \"5 parsecs\"",
            "private_hosts = [\"localhost:3000\"]",
        ] {
            assert!(filled(wrong).is_err(), "{wrong}");
        }
    }
}

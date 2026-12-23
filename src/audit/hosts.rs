use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use anyhow::Result;
use url::Url;

use super::discover::public_origins;
use super::live::{self, AnotherSite, Headers, NoAnswer, REQUEST_WITHIN, Status, same_site};
use super::markup;
use super::sitemap::{Crawl, Entry, Files, LIMITS, Listed, Source, listed, long, short, unpacked};
use crate::style::plural;

const MOST_NAMED: usize = 10;

struct Elsewhere {
    named: Url,
    has_own: bool,
}

struct Unread {
    named: Url,
    has_own: bool,
    reason: String,
    damaged: bool,
}

type Opened = (Vec<u8>, Listed);

pub(crate) struct Sitemaps<'a> {
    origin: &'a Url,
    headers: &'a Headers,
    asked: Option<&'a Url>,
    silent: RefCell<BTreeMap<String, String>>,
    read_own: RefCell<BTreeSet<Url>>,
    direct: RefCell<BTreeSet<Url>>,
    named: RefCell<Vec<Url>>,
    copies: RefCell<BTreeSet<Url>>,
    doubted: RefCell<BTreeSet<Url>>,
    paired: RefCell<BTreeSet<Url>>,
    elsewhere: RefCell<Vec<Elsewhere>>,
    mixed: RefCell<Vec<Url>>,
    unread: RefCell<Vec<Unread>>,
    unread_own: RefCell<BTreeMap<Url, String>>,
}

impl<'a> Sitemaps<'a> {
    pub(crate) fn new(origin: &'a Url, headers: &'a Headers, asked: Option<&'a Url>) -> Self {
        Self {
            origin,
            headers,
            asked,
            silent: RefCell::default(),
            read_own: RefCell::default(),
            direct: RefCell::default(),
            named: RefCell::default(),
            copies: RefCell::default(),
            doubted: RefCell::default(),
            paired: RefCell::default(),
            elsewhere: RefCell::default(),
            mixed: RefCell::default(),
            unread: RefCell::default(),
            unread_own: RefCell::default(),
        }
    }

    fn read(&self, url: &Url, left: Duration) -> Result<Vec<u8>> {
        live::get(url, self.headers, LIMITS.bytes, left.min(REQUEST_WITHIN))
    }

    fn found(&self, url: &Url, left: Duration) -> Result<Opened> {
        let bytes = unpacked(self.read(url, left)?, LIMITS.bytes)?;
        if markup::is_html(&bytes) {
            return Err(NoSitemap("it answers with a web page".to_owned()).into());
        }
        let listed = listed(&bytes, url).map_err(|error| NoSitemap(format!("{error:#}")))?;
        Ok((bytes, listed))
    }

    fn own_file(&self, own: &Url, left: Duration) -> Result<Option<Opened>> {
        let error = match self.found(own, left) {
            Ok(found) => return Ok(Some(found)),
            Err(error) => error,
        };
        if let Some(status) = error.downcast_ref::<Status>()
            && matches!(status.0, 400..500)
            && !matches!(status.0, 408 | 425 | 429)
        {
            if !matches!(status.0, 403 | 404 | 410) {
                drop(
                    self.unread_own
                        .borrow_mut()
                        .insert(own.clone(), format!("{error:#}")),
                );
            }
            return Ok(None);
        }
        if error.is::<NoSitemap>() || error.is::<AnotherSite>() {
            return Ok(None);
        }
        Err(error)
    }

    fn other_file(&self, url: &Url, left: Duration) -> Result<Opened> {
        let host = live::origin(url);
        if let Some(reason) = self.silent.borrow().get(&host) {
            return Err(NoAnswer {
                reason: format!("{host} did not answer before: {reason}"),
                silent: true,
            }
            .into());
        }
        let answer = self.found(url, left);
        if let Err(error) = &answer
            && error
                .downcast_ref::<NoAnswer>()
                .is_some_and(|answer| answer.silent)
        {
            drop(self.silent.borrow_mut().insert(host, format!("{error:#}")));
        }
        answer
    }

    fn once(&self, own: &Url, bytes: Vec<u8>) -> Files {
        if self.read_own.borrow_mut().insert(own.clone()) {
            vec![(own.clone(), bytes)]
        } else {
            Vec::new()
        }
    }

    fn here(&self, url: &Url, own: Url, left: Duration) -> Result<Files> {
        _ = self.direct.borrow_mut().insert(own.clone());
        if self.read_own.borrow().contains(&own) {
            return Ok(Vec::new());
        }
        let as_written = matches!(url.scheme(), "http" | "https")
            && self
                .asked
                .is_some_and(|asked| live::origin(asked) == live::origin(url));
        let at = if as_written { url } else { &own };
        let files = vec![(at.clone(), self.read(at, left)?)];
        _ = self.read_own.borrow_mut().insert(own);
        Ok(files)
    }

    fn sitemap(&self, url: &Url, left: Duration) -> Result<Files> {
        let started = Instant::now();
        let left = || left.saturating_sub(started.elapsed());
        let own = on(self.origin, url);
        if same_site(self.origin, url) || !matches!(url.scheme(), "http" | "https") {
            return self.here(url, own, left());
        }
        if self.asked.is_some_and(|asked| same_site(asked, url)) {
            return Ok(vec![(url.clone(), self.read(url, left())?)]);
        }
        let there = |other: &Url| same_site(other, url);
        let doubted = self.doubted.borrow().contains(url);
        let mine = self.own_file(&own, left())?;
        if !doubted {
            self.named.borrow_mut().push(url.clone());
        }
        let has_own = mine.is_some();
        let mut files = Vec::new();
        if let Some((bytes, listed)) = mine {
            files = self.once(&own, bytes);
            if !doubted
                && !listed.children.contains(url)
                && listed.pages.iter().chain(&listed.children).any(there)
            {
                _ = self.copies.borrow_mut().insert(url.clone());
                return Ok(files);
            }
        }
        match self.other_file(url, left()) {
            Err(error) => self.unread.borrow_mut().push(Unread {
                named: url.clone(),
                has_own,
                reason: format!("{error:#}"),
                damaged: !(error.is::<Status>()
                    || error.is::<NoAnswer>()
                    || error.is::<NoSitemap>()
                    || error.is::<AnotherSite>()),
            }),
            Ok((_, listed)) if !listed.pages.is_empty() && listed.pages.iter().all(there) => {
                self.elsewhere.borrow_mut().push(Elsewhere {
                    named: url.clone(),
                    has_own,
                });
            }
            Ok((bytes, listed)) => {
                if has_own {
                    _ = self.paired.borrow_mut().insert(url.clone());
                } else if listed.pages.iter().any(there) {
                    self.mixed.borrow_mut().push(url.clone());
                }
                files.push((url.clone(), bytes));
            }
        }
        Ok(files)
    }

    fn beside(&self, crawl: &Crawl, url: &Url, levels: usize) -> bool {
        crawl.parents.get(url).is_some_and(|parents| {
            levels > 0
                && parents.iter().all(|parent| {
                    parent.as_ref().is_some_and(|parent| {
                        self.paired.borrow().contains(parent)
                            || self.beside(crawl, parent, levels - 1)
                    })
                })
        })
    }

    pub(crate) fn settle(&self, crawl: &mut Crawl, public: &Url) {
        let facts = self.facts(crawl, public);
        let mut told = Told::default();
        for copy in &facts.copies {
            told.instead.entry(live::origin(copy)).or_default().0 += 1;
        }
        self.judge_read(crawl, &facts, &mut told);
        self.judge_unread(crawl, &facts, &mut told);
        self.tell_own(crawl, &facts);
        for (host, urls) in &told.left {
            crawl.notes.push(match urls.as_slice() {
                [only] => format!("left out {}", of_that_site(only)),
                more => format!(
                    "left out {} sitemaps of {host}, which list the pages of that site: {}{}",
                    more.len(),
                    more.iter()
                        .take(MOST_NAMED)
                        .map(|url| short(url.as_str()))
                        .collect::<Vec<_>>()
                        .join(", "),
                    if more.len() > MOST_NAMED { ", ..." } else { "" }
                ),
            });
        }
        for (host, (count, reason)) in &told.instead {
            crawl.notes.push(format!(
                "read {} of {host} from {} instead, the audited site{}",
                plural(*count, "sitemap"),
                live::origin(self.origin),
                reason
                    .as_ref()
                    .map_or_else(String::new, |reason| format!(": {}", long(reason)))
            ));
        }
        told.lost.sort();
        for text in told.lost {
            crawl.lost(text);
        }
        crawl.finish();
    }

    fn facts<'b>(&self, crawl: &Crawl, public: &'b Url) -> Facts<'b> {
        let direct = self.direct.borrow();
        let own_pages: BTreeSet<&str> = crawl
            .entries
            .iter()
            .filter(|entry| same_site(&entry.url, self.origin))
            .map(|entry| &*entry.sitemap)
            .collect();
        Facts {
            public,
            copies: self
                .copies
                .borrow()
                .difference(&self.doubted.borrow())
                .cloned()
                .collect(),
            names_itself: own_pages
                .into_iter()
                .filter_map(|sitemap| Url::parse(sitemap).ok())
                .any(|sitemap| {
                    direct.contains(&on(self.origin, &sitemap))
                        && self.asked_for(crawl, &sitemap, LIMITS.depth)
                }),
        }
    }

    fn asked_for(&self, crawl: &Crawl, url: &Url, levels: usize) -> bool {
        crawl.parents.get(url).is_none_or(|parents| {
            parents.iter().any(|parent| {
                parent.as_ref().is_none_or(|parent| {
                    !same_site(parent, self.origin)
                        || (levels > 0
                            && self.direct.borrow().contains(&on(self.origin, parent))
                            && self.asked_for(crawl, parent, levels - 1))
                })
            })
        })
    }

    fn sibling(&self, url: &Url, with_own: bool) -> bool {
        self.elsewhere
            .borrow()
            .iter()
            .any(|other| (other.has_own || !with_own) && same_site(&other.named, url))
    }

    fn judge_read(&self, crawl: &Crawl, facts: &Facts<'_>, told: &mut Told) {
        let only_there = |url: &Url| {
            let stands_for =
                facts.has_copies(url) || (facts.copies.is_empty() && self.sibling(url, true));
            (facts.is_public(url) || (stands_for && !facts.names_itself))
                && !self.beside(crawl, url, LIMITS.depth)
        };
        let no_copy = |url: &Url| {
            format!(
                "{} does not have its own copy of {}",
                live::origin(self.origin),
                of_that_site(url)
            )
        };
        for one in self.elsewhere.borrow().iter() {
            let host = live::origin(&one.named);
            if one.has_own && facts.is_public(&one.named) {
                told.instead.entry(host).or_default().0 += 1;
            } else if !one.has_own && only_there(&one.named) {
                told.lost.push(no_copy(&one.named));
            } else {
                told.left.entry(host).or_default().push(one.named.clone());
            }
        }
        let mixed = self.mixed.borrow();
        told.lost.extend(
            mixed
                .iter()
                .filter(|url| facts.is_public(url) && !self.beside(crawl, url, LIMITS.depth))
                .map(no_copy),
        );
    }

    fn judge_unread(&self, crawl: &mut Crawl, facts: &Facts<'_>, told: &mut Told) {
        let direct = self.direct.borrow();
        let of_a_site =
            |url: &Url| facts.is_public(url) || facts.has_copies(url) || self.sibling(url, false);
        for one in self.unread.borrow().iter() {
            let named = &one.named;
            let own = on(self.origin, named);
            let another =
                direct.contains(&own)
                    || self.doubted.borrow().contains(named)
                    || (!facts.has_copies(named)
                        && self.named.borrow().iter().any(|other| {
                            on(self.origin, other) == own && !same_site(other, named)
                        }));
            let only_a_site_names_it = !one.has_own
                && self.beside(crawl, named, LIMITS.depth)
                && crawl
                    .parents
                    .get(named)
                    .is_some_and(|parents| parents.iter().flatten().all(of_a_site));
            let shown = short(named.as_str());
            let reason = long(&one.reason);
            if one.damaged {
                told.lost
                    .push(format!("the sitemap {shown} arrived damaged: {reason}"));
            } else if only_a_site_names_it {
                crawl.notes.push(format!(
                    "left out the sitemap {shown}, which only the sitemaps of another site name: {reason}"
                ));
            } else if !one.has_own {
                told.lost.push(format!(
                    "cannot use the sitemap {shown}: {} has no such file, and {reason}",
                    live::origin(self.origin)
                ));
            } else if another {
                told.lost.push(format!(
                    "the sitemap {shown} cannot be read, and {} is another sitemap: {reason}",
                    short(own.as_str())
                ));
            } else {
                let host = told.instead.entry(live::origin(named)).or_default();
                host.0 += 1;
                _ = host.1.get_or_insert_with(|| one.reason.clone());
            }
        }
    }

    fn tell_own(&self, crawl: &mut Crawl, facts: &Facts<'_>) {
        let direct = self.direct.borrow();
        let elsewhere = self.elsewhere.borrow();
        let siblings = elsewhere
            .iter()
            .filter(|one| one.has_own && !facts.is_public(&one.named))
            .map(|one| &one.named);
        let also: BTreeSet<Url> = self
            .paired
            .borrow()
            .iter()
            .chain(siblings)
            .map(|named| on(self.origin, named))
            .filter(|own| !direct.contains(own))
            .collect();
        if let Some(first) = also.first() {
            crawl.notes.push(format!(
                "also read {} of {} at the same path as one that is named on another host, such as {}",
                plural(also.len(), "sitemap"),
                live::origin(self.origin),
                short(first.as_str())
            ));
        }
        for (own, reason) in self.unread_own.borrow().iter() {
            crawl.notes.push(format!(
                "{} cannot be read, so only the sitemaps of other hosts at that path count: {}",
                short(own.as_str()),
                long(reason)
            ));
        }
    }
}

struct Facts<'a> {
    public: &'a Url,
    copies: Vec<Url>,
    names_itself: bool,
}

impl Facts<'_> {
    fn has_copies(&self, url: &Url) -> bool {
        self.copies.iter().any(|copy| same_site(copy, url))
    }

    fn is_public(&self, url: &Url) -> bool {
        same_site(url, self.public)
    }
}

#[derive(Default)]
struct Told {
    instead: BTreeMap<String, (usize, Option<String>)>,
    left: BTreeMap<String, Vec<Url>>,
    lost: Vec<String>,
}

fn of_that_site(url: &Url) -> String {
    format!(
        "the sitemap {}, which lists the pages of that site",
        short(url.as_str())
    )
}

impl Source for Sitemaps<'_> {
    fn files(&self, url: &Url, left: Duration) -> Result<Files> {
        self.sitemap(url, left)
    }

    fn more(&self, entries: &[Entry]) -> Vec<Url> {
        let public = public_origins(entries, Some(self.origin));
        let known = |url: &Url| matches!(public.as_slice(), [only] if same_site(url, only));
        let direct = self.direct.borrow();
        let copies = self.copies.borrow();
        let own = |url: &Url| on(self.origin, url);
        copies
            .iter()
            .filter(|copy| !known(copy))
            .filter(|copy| {
                direct.contains(&own(copy))
                    || copies
                        .iter()
                        .any(|other| own(other) == own(copy) && !same_site(other, copy))
            })
            .filter(|copy| self.doubted.borrow_mut().insert((*copy).clone()))
            .cloned()
            .collect()
    }
}

#[derive(Debug)]
struct NoSitemap(String);

impl std::fmt::Display for NoSitemap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NoSitemap {}

fn on(origin: &Url, url: &Url) -> Url {
    let mut moved = origin.clone();
    moved.set_path(url.path());
    moved.set_query(url.query());
    moved
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use url::Url;

    use super::Sitemaps;
    use crate::audit::live::Headers;

    #[test]
    fn a_sitemap_given_with_or_without_www_is_known_as_the_file_of_the_site() {
        let url = |text: &str| Url::parse(text).unwrap();
        let origin = url("http://shop.localhost:9/");
        let own = url("http://shop.localhost:9/s.xml");
        let headers = Headers::default();
        for asked in [
            "http://www.shop.localhost:9/s.xml",
            "http://shop.localhost:9/s.xml",
        ] {
            let asked = url(asked);
            let sitemaps = Sitemaps::new(&origin, &headers, Some(&asked));
            drop(
                sitemaps
                    .sitemap(&asked, Duration::from_secs(1))
                    .unwrap_err(),
            );
            assert!(sitemaps.direct.borrow().contains(&own), "{asked}");
        }
    }
}

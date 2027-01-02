use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use super::edit::{Change, Edit, Taken, apply, edit, in_order, runs_as_code};
use super::names::is_in_the_source;
use super::origin::Nature;
use super::page::Page;
use super::pictures::{self, Swap};
use super::remedies::{Advice, FIXES, Kind, Step, already};
use super::site::Site;
use super::sources::{
    Elements, Located, Place, SourceFile, Sources, Wanted, fits, generated, installed, key_of,
    keys_apply, same_value,
};
use super::tags::{self, Dialect, Tag, Value};
use super::words::{in_head, says_caption};
use crate::audit::discover::relative;
use crate::audit::store::digest;
use crate::hooks::git;

pub(crate) type Files = BTreeMap<PathBuf, String>;
type Order = (usize, PathBuf, usize, usize);
type Element = (usize, usize);

const NOT_FOUND: &str = "rasp did not find its source";
const EXPORTED: &str = "Next.js writes it from the `metadata` or `viewport` export of a layout or a page, so it belongs there";

type Owners = HashMap<Element, Option<Element>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Fix {
    pub(crate) rule: &'static str,
    pub(crate) kind: Kind,
    pub(crate) file: String,
    pub(crate) line: usize,
    pub(crate) message: String,
    pub(crate) pages: usize,
}

impl Fix {
    fn keep(&self, page: usize, about: usize, reason: &str) -> Kept {
        Kept {
            fix: self.rule,
            page: Some(page),
            about: Some(about),
            reason: reason.to_owned(),
            places: vec![Place {
                file: self.file.clone(),
                line: self.line,
            }],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Cure {
    Pages(BTreeMap<String, usize>),
    Font(String),
    Picture,
    Config,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Planned {
    pub(crate) fix: Fix,
    pub(crate) path: PathBuf,
    pub(crate) edits: Vec<Edit>,
    pub(crate) covers: BTreeSet<(usize, usize)>,
    pub(crate) cure: Cure,
    pub(crate) group: bool,
    pub(crate) why: &'static str,
    pub(crate) swap: Option<Box<Swap>>,
}

impl Planned {
    pub(crate) fn files(&self) -> impl Iterator<Item = (&PathBuf, &[Edit])> {
        let more = self.swap.iter().flat_map(|swap| &swap.more);
        std::iter::once((&self.path, self.edits.as_slice()))
            .chain(more.map(|(path, edits)| (path, edits.as_slice())))
    }

    fn touches(&self) -> impl Iterator<Item = &PathBuf> {
        let pictures = self.swap.iter().flat_map(|swap| [&swap.new, &swap.old]);
        self.files().map(|(path, _)| path).chain(pictures)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Kept {
    pub(crate) fix: &'static str,
    pub(crate) page: Option<usize>,
    pub(crate) about: Option<usize>,
    pub(crate) reason: String,
    pub(crate) places: Vec<Place>,
}

#[derive(Debug, Default)]
pub(crate) struct Plan {
    pub(crate) fixes: Vec<Planned>,
    pub(crate) kept: Vec<Kept>,
    pub(crate) texts: BTreeMap<PathBuf, String>,
    broken: BTreeSet<(usize, &'static str)>,
}

struct Blocked {
    reason: String,
    places: Vec<Place>,
}

impl Blocked {
    fn new(reason: impl Into<String>, places: Vec<Place>) -> Self {
        Self {
            reason: reason.into(),
            places,
        }
    }
}

struct Spot {
    on: usize,
    path: PathBuf,
    place: Place,
    source: Option<(usize, usize)>,
    edits: Vec<Edit>,
}

#[derive(Debug, Default)]
struct Built {
    all: Vec<(usize, usize, Wanted)>,
    keyed: HashMap<String, Vec<usize>>,
}

impl Built {
    fn like(&self, written: &Tag, ignoring: &[&str]) -> Vec<&(usize, usize, Wanted)> {
        key_of(written)
            .filter(|_| keys_apply(ignoring))
            .map_or_else(
                || self.all.iter().collect(),
                |key| {
                    self.keyed
                        .get(&key)
                        .into_iter()
                        .flatten()
                        .filter_map(|at| self.all.get(*at))
                        .collect()
                },
            )
    }
}

pub(crate) struct Planner<'a> {
    pub(crate) site: &'a Site,
    pub(crate) sources: &'a Sources,
    pub(crate) allow_unsafe: bool,
    pub(crate) measured_pages: BTreeSet<usize>,
    wanted: HashMap<String, Built>,
    belonging: RefCell<HashMap<(usize, usize), bool>>,
    last: RefCell<Option<(usize, Rc<Elements>)>>,
    twins: HashMap<usize, usize>,
    origins: HashMap<usize, usize>,
    located: RefCell<HashMap<Vec<String>, Owners>>,
}

fn touched(changes: &[Change]) -> Vec<&str> {
    changes
        .iter()
        .flat_map(|change| match change {
            Change::Set(name, _) | Change::Flag(name) | Change::Extend(name, _) => vec![*name],
            Change::Copy(_, to, _) => vec![*to],
            Change::Caption(_) => vec!["alt"],
            Change::Rename(from, to) => vec![from.as_str(), *to],
            _ => Vec::new(),
        })
        .collect()
}

fn inserted(change: &Change) -> Option<&str> {
    match change {
        Change::First(text) | Change::Last(text) | Change::Before(text) | Change::After(text) => {
            Some(text)
        }
        _ => None,
    }
}

fn has_equivalent(file: &SourceFile, text: &str) -> bool {
    if text.starts_with("<!") {
        return file.text.to_ascii_lowercase().contains("<!doctype");
    }
    let tags = tags::scan(text, Dialect::Html);
    let Some(tag) = tags.first() else {
        return false;
    };
    let same = |other: &Tag, name: &str| {
        other.attr(name).and_then(|attr| attr.value.text())
            == tag.attr(name).and_then(|attr| attr.value.text())
    };
    file.tags
        .iter()
        .filter(|other| other.name == tag.name)
        .filter(|other| {
            other
                .parent
                .and_then(|parent| file.tags.get(parent))
                .is_none_or(|parent| parent.name != "svg")
        })
        .any(|other| {
            if tag.attr("charset").is_some() {
                return other.attr("charset").is_some();
            }
            ["name", "rel", "href"].iter().all(|name| same(other, name))
        })
}

fn made_by_generator(page: &Page) -> bool {
    const GENERATORS: [&str; 37] = [
        "antora",
        "asciidoctor",
        "astro",
        "bookdown",
        "docfx",
        "docusaurus",
        "docutils",
        "doxygen",
        "eleventy",
        "gatsby",
        "ghost",
        "gitbook",
        "hexo",
        "hugo",
        "hugo blox builder",
        "source themes academic",
        "wowchemy",
        "javadoc",
        "jekyll",
        "mdbook",
        "middleman",
        "mkdocs",
        "next.js",
        "nikola",
        "nuxt",
        "org mode",
        "pandoc",
        "pelican",
        "pkgdown",
        "quarto",
        "rustdoc",
        "sphinx",
        "starlight",
        "typedoc",
        "vitepress",
        "vuepress",
        "zola",
    ];
    page.named("meta")
        .filter(|meta| {
            meta.attr("name")
                .is_some_and(|name| name.eq_ignore_ascii_case("generator"))
        })
        .filter_map(|meta| meta.attr("content"))
        .map(str::to_ascii_lowercase)
        .any(|maker| {
            GENERATORS.iter().any(|known| {
                maker.strip_prefix(known).is_some_and(|rest| {
                    !rest
                        .trim_start_matches([' ', '-'])
                        .trim_start_matches('v')
                        .starts_with(|c: char| c.is_alphabetic())
                })
            })
        })
        || signed_by_generator(&page.source)
}

fn signed_by_generator(source: &str) -> bool {
    const END: usize = 1500;
    let end = source.get(source.ceil_char_boundary(source.len().saturating_sub(END))..);
    let end = end.unwrap_or_default().to_ascii_lowercase();
    ["documentation", "page", "file", "site", "docs", "html"]
        .iter()
        .any(|what| {
            ["", " is", " was", " automatically", " was automatically"]
                .iter()
                .any(|how| {
                    ["by", "using", "with"]
                        .iter()
                        .any(|tool| end.contains(&format!("{what}{how} generated {tool} ")))
                })
        })
        || ["by", "using", "with", "on"].iter().any(|tool| {
            ["<!-- generated ", ">generated ", ">\ngenerated "]
                .iter()
                .any(|start| end.contains(&format!("{start}{tool}")))
        })
}

fn closes_voids(source: &str, tags: &[Tag]) -> bool {
    const VOID: [&str; 6] = ["br", "hr", "img", "input", "link", "meta"];
    let closed = |tag: &&Tag| {
        source
            .get(tag.span.clone())
            .is_some_and(|tag| tag.ends_with("/>"))
    };
    tags.iter().any(|tag| closed(&tag))
        && tags
            .iter()
            .filter(|tag| VOID.contains(&tag.name.as_str()))
            .all(|tag| closed(&tag))
}

fn for_dialect(change: &Change, dialect: Dialect, closes: bool) -> Change {
    if dialect != Dialect::Jsx && !closes {
        return change.clone();
    }
    let rewrite = |text: &str| {
        if text.contains("</") || text.starts_with("<!") {
            return text.to_owned();
        }
        let text = if dialect == Dialect::Jsx {
            text.replace(" charset=", " charSet=")
                .replace(" crossorigin>", " crossOrigin=\"\">")
                .replace(" fetchpriority=", " fetchPriority=")
        } else {
            text.replace(" crossorigin>", " crossorigin=\"\">")
        };
        text.strip_suffix('>')
            .map_or_else(|| text.clone(), |open| format!("{open} />"))
    };
    match change {
        Change::Head(words) if dialect != Dialect::Jsx => Change::Last(rewrite(&words.tag())),
        Change::First(text) => Change::First(rewrite(text)),
        Change::Last(text) => Change::Last(rewrite(text)),
        Change::Before(text) => Change::Before(rewrite(text)),
        Change::After(text) => Change::After(rewrite(text)),
        other => other.clone(),
    }
}

fn imported(file: &SourceFile, tag: &Tag) -> bool {
    let Some(attr) = tag.attr("src") else {
        return false;
    };
    match &attr.value {
        Value::Static(_) => true,
        Value::Empty => false,
        Value::Dynamic => attr
            .value_span
            .clone()
            .and_then(|span| file.text.get(span))
            .map(|raw| raw.trim_matches(['{', '}', '"', '\'', ' ']))
            .map(|raw| raw.strip_suffix(".src").unwrap_or(raw))
            .filter(|raw| raw.chars().all(in_a_name))
            .is_some_and(|name| {
                !name.is_empty()
                    && file.text.contains(&format!("import {name} from "))
                    && only_the_import(&file.text, name)
            }),
    }
}

fn in_a_name(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '$')
}

fn only_the_import(text: &str, name: &str) -> bool {
    const TAKES_A_NAME: [&str; 10] = [
        "as", "async", "catch", "class", "const", "function", "let", "snippet", "then", "var",
    ];
    const READS: [&str; 10] = [
        "alt", "class", "href", "id", "name", "poster", "src", "srcset", "title", "value",
    ];
    text.match_indices(name).all(|(at, _)| {
        let before = text.get(..at).unwrap_or_default();
        let after = text.get(at + name.len()..).unwrap_or_default();
        let part = before.ends_with(in_a_name) || after.starts_with(in_a_name);
        let path = before.ends_with(['/', '-'])
            || (before.ends_with('.') && !before.ends_with(".."))
            || after.starts_with(['/', '-']);
        let in_a_tag = before
            .rfind(['<', '(', ';'])
            .is_some_and(|open| before.get(open..).is_some_and(|rest| rest.starts_with('<')));
        let read = before
            .trim_end()
            .strip_suffix(['{', '"'])
            .and_then(|rest| rest.trim_end().strip_suffix('='))
            .and_then(|rest| rest.trim_end().rsplit([' ', '\n', '\t', ':']).next())
            .is_some_and(|attribute| READS.contains(&attribute))
            && after.trim_start().starts_with(['}', '"', '.']);
        let left = before.trim_end();
        let gap = before.get(left.len()..).unwrap_or_default();
        let word = left.rsplit(|c| !in_a_name(c)).next().unwrap_or_default();
        let same_line = !gap.is_empty() && !gap.contains('\n');
        let named = same_line
            && !word.is_empty()
            && !TAKES_A_NAME.contains(&word)
            && !word.starts_with(|c: char| c.is_ascii_digit());
        let more = after.trim_start();
        let ends_a_sentence = after.starts_with('.')
            && !after
                .get(1..)
                .is_some_and(|rest| rest.starts_with(in_a_name));
        let prose = named
            && (ends_a_sentence
                || more.starts_with(['<', '"', '\''])
                || (after.len() != more.len() && more.starts_with(in_a_name)));
        let given = in_a_tag
            && same_line
            && (named || left.ends_with(['"', '\'', '}']))
            && ["={", "=\""].iter().any(|open| after.starts_with(open));
        part || path || read || prose || given
    })
}

impl Plan {
    pub(crate) fn key(&self, at: usize) -> Option<String> {
        let planned = self.fixes.get(at)?;
        let line = planned
            .fix
            .line
            .checked_sub(1)
            .and_then(|line| self.texts.get(&planned.path)?.lines().nth(line))
            .unwrap_or_default();
        let mut parts = vec![planned.fix.rule, planned.fix.file.as_str(), line.trim()];
        parts.extend(planned.edits.iter().map(|edit| edit.text.as_str()));
        parts.extend(planned.swap.iter().map(|swap| swap.shown.as_str()));
        Some(digest(&parts))
    }
}

pub(super) fn takes_files(dir: &Path, known: &mut HashMap<PathBuf, bool>) -> bool {
    *known.entry(dir.to_path_buf()).or_insert_with(|| {
        tempfile::Builder::new()
            .prefix(".rasp-")
            .suffix(".tmp")
            .tempfile_in(dir)
            .is_ok()
    })
}

fn twins(site: &Site, sources: &Sources) -> HashMap<usize, usize> {
    let mut texts: HashMap<&str, Vec<usize>> = HashMap::new();
    for (at, file) in sources.files.iter().enumerate() {
        if file.dialect == Dialect::Template && file.text.contains("<html") {
            texts.entry(&file.text).or_default().push(at);
        }
    }
    let mut found = HashMap::new();
    for (page, entry) in site.pages.iter().enumerate() {
        let Some(home) = site.homes.get(entry.folder) else {
            continue;
        };
        let inside = relative(&entry.path, &home.folder.dir);
        let end = format!("/{inside}");
        let mut named = texts
            .get(entry.page.source.as_str())
            .into_iter()
            .flatten()
            .filter(|at| {
                sources
                    .files
                    .get(**at)
                    .is_some_and(|file| file.display == inside || file.display.ends_with(&end))
            });
        if let (Some(one), None) = (named.next(), named.next()) {
            _ = found.insert(page, *one);
        }
    }
    found
}

fn origins(site: &Site, sources: &Sources) -> HashMap<usize, usize> {
    let whole: BTreeMap<&str, usize> = sources
        .files
        .iter()
        .enumerate()
        .filter(|(_, file)| file.is_whole_page())
        .map(|(at, file)| (file.display.as_str(), at))
        .collect();
    let mut found = HashMap::new();
    for (index, home) in site.homes.iter().enumerate() {
        let pages: Vec<(usize, String)> = site
            .pages
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.folder == index)
            .map(|(page, entry)| (page, relative(&entry.path, &home.folder.dir)))
            .collect();
        let mut starts: HashMap<&str, usize> = HashMap::new();
        let known: HashSet<&str> = pages.iter().map(|(_, inside)| inside.as_str()).collect();
        for display in whole.keys() {
            let cuts = display.match_indices('/').map(|(at, _)| at + 1);
            for cut in std::iter::once(0).chain(cuts) {
                let (start, inside) = display.split_at(cut);
                if known.contains(inside) {
                    *starts.entry(start).or_default() += 1;
                }
            }
        }
        let mut best = starts.iter().filter(|(_, count)| **count == pages.len());
        if let (Some((start, _)), None) = (best.next(), best.next()) {
            found.extend(pages.iter().filter_map(|(page, inside)| {
                Some((*page, *whole.get(format!("{start}{inside}").as_str())?))
            }));
        }
    }
    found
}

impl<'a> Planner<'a> {
    pub(crate) fn new(site: &'a Site, sources: &'a Sources, allow_unsafe: bool) -> Self {
        let twins = twins(site, sources);
        let origins = origins(site, sources);
        sources.settle(&twins.values().chain(origins.values()).copied().collect());
        Self {
            site,
            sources,
            allow_unsafe,
            measured_pages: BTreeSet::new(),
            wanted: HashMap::new(),
            belonging: RefCell::default(),
            last: RefCell::default(),
            twins,
            origins,
            located: RefCell::default(),
        }
    }

    fn twin(&self, page: usize) -> Option<usize> {
        self.twins.get(&page).copied()
    }

    fn in_twin(&self, page: usize, tag: usize) -> Option<(Place, (usize, usize))> {
        let file = self.twin(page)?;
        let found = self.sources.files.get(file)?;
        let span = &self.site.pages.get(page)?.page.tags.get(tag)?.span;
        let at = found.tags.iter().position(|tag| tag.span == *span)?;
        Some((found.place(at), (file, at)))
    }

    fn index(&mut self, name: &str) {
        if self.wanted.contains_key(name) {
            return;
        }
        let mut found = Vec::new();
        for (index, entry) in self.site.pages.iter().enumerate() {
            if !self.site.is_built(index) {
                continue;
            }
            for element in entry.page.named(name) {
                if let Some(tag) = Page::tag_index(&element) {
                    found.push((index, tag, Wanted::of(&element)));
                }
            }
        }
        let mut keyed: HashMap<String, Vec<usize>> = HashMap::new();
        for (at, (_, _, wanted)) in found.iter().enumerate() {
            for key in wanted.keys() {
                keyed.entry(key).or_default().push(at);
            }
        }
        drop(
            self.wanted
                .insert(name.to_owned(), Built { all: found, keyed }),
        );
    }

    fn wanted_of(&self, name: &str, page: usize, tag: usize) -> Option<&Wanted> {
        let all = &self.wanted.get(name)?.all;
        let at = all
            .binary_search_by_key(&(page, tag), |(page, tag, _)| (*page, *tag))
            .ok()?;
        all.get(at).map(|(_, _, wanted)| wanted)
    }

    fn belongs(&self, file: usize, tag: usize, page: usize) -> bool {
        let whole = self
            .sources
            .get(file, tag)
            .is_some_and(|(_, written)| matches!(written.name.as_str(), "html" | "head"));
        if !whole {
            return true;
        }
        if let Some(known) = self.belonging.borrow().get(&(file, page)) {
            return *known;
        }
        let elements = self
            .last
            .borrow()
            .as_ref()
            .filter(|(known, _)| *known == page)
            .map(|(_, elements)| Rc::clone(elements));
        let elements = elements.or_else(|| {
            let found = Rc::new(Elements::of(&self.site.pages.get(page)?.page));
            drop(self.last.replace(Some((page, Rc::clone(&found)))));
            Some(found)
        });
        let found = elements.is_none_or(|page| self.sources.belongs(file, tag, &page));
        _ = self.belonging.borrow_mut().insert((file, page), found);
        found
    }

    fn locate(
        &self,
        name: &str,
        page: usize,
        tag: usize,
        ignoring: &[&str],
    ) -> Result<(Place, (usize, usize)), Blocked> {
        let sources = self.sources;
        let has_a_rival = || {
            self.wanted_of(name, page, tag)
                .is_none_or(|wanted| sources.has_a_rival(wanted, ignoring, true))
        };
        if let Some(found) = self.in_twin(page, tag)
            && !has_a_rival()
        {
            return Ok(found);
        }
        let Some(wanted) = self.wanted_of(name, page, tag) else {
            return Err(Blocked::new("the page does not write this tag", Vec::new()));
        };
        let fits_page = |file: usize, tag: usize| self.belongs(file, tag, page);
        let own = self.origins.get(&page).copied();
        match sources.locate(wanted, ignoring, own, &fits_page) {
            Located::One(file, tag) => sources
                .files
                .get(file)
                .map(|found| (found.place(tag), (file, tag)))
                .ok_or_else(|| Blocked::new("the source is unknown", Vec::new())),
            Located::Many(places) => {
                let reason = sources.closed_to(wanted).unwrap_or_else(|| {
                    "more than one tag in the source looks like this one".to_owned()
                });
                Err(Blocked::new(reason, places))
            }
            Located::Nowhere(places) => {
                let reason = sources.closed_to(wanted).unwrap_or_else(|| {
                    if places.is_empty() {
                        NOT_FOUND
                    } else {
                        "no tag in the source is certainly this one"
                    }
                    .to_owned()
                });
                Err(Blocked::new(reason, places))
            }
        }
    }

    fn on_page(&self, step: &Step, tracked: &BTreeSet<PathBuf>) -> Result<Spot, Blocked> {
        let unknown = || Blocked::new("the page does not write this tag", Vec::new());
        let entry = self.site.pages.get(step.page).ok_or_else(unknown)?;
        let path = entry.path.clone();
        let tag = entry.page.tags.get(step.on).ok_or_else(unknown)?;
        let place = Place {
            file: entry.page.display.clone(),
            line: entry.page.line_of_offset(tag.span.start),
        };
        if let Some(reason) = is_closed(self.site, step.page, tracked) {
            return Err(Blocked::new(reason, vec![place]));
        }
        let source = &entry.page.source;
        let written = source.get(tag.span.clone()).unwrap_or_default();
        if tags::front_matter_end(source) > 0
            || ["{%", "{{", "<%", "<?"]
                .iter()
                .any(|mark| written.contains(mark))
        {
            return Err(Blocked::new(
                "the file is a template, not a page",
                vec![place],
            ));
        }
        if step
            .changes
            .iter()
            .any(|change| matches!(change, Change::Head(words) if words.text.is_empty()))
        {
            return Err(Blocked::new("nothing on the page says it", vec![place]));
        }
        let mut renamed: BTreeSet<&str> = BTreeSet::new();
        let twice = step.changes.iter().any(|change| {
            matches!(change, Change::Rename(_, to) if tag.attr(to).is_some() || !renamed.insert(*to))
        });
        if twice {
            return Err(Blocked::new(TWICE, vec![place]));
        }
        let closes = entry.recall("closes voids", || closes_voids(source, &entry.page.tags));
        let mut edits = Vec::new();
        for change in &step.changes {
            let change = for_dialect(change, Dialect::Html, closes);
            match edit(&entry.page.source, Dialect::Html, tag, &change) {
                Some(edit) => edits.push(edit),
                None => return Err(Blocked::new(cannot(&change), vec![place])),
            }
        }
        Ok(Spot {
            on: step.on,
            path,
            place,
            source: None,
            edits,
        })
    }

    fn in_source(&self, step: &Step, sources: &Sources) -> Result<Spot, Blocked> {
        let entry = self.site.pages.get(step.page);
        let name = entry
            .and_then(|entry| entry.page.tags.get(step.on))
            .map_or_else(String::new, |tag| tag.name.clone());
        let ignoring = touched(&step.changes);
        let mut changes = step.changes.clone();
        let mut on = step.on;
        let found = match self.locate(&name, step.page, step.on, &ignoring) {
            Ok(found) => found,
            Err(blocked) => {
                let texts: Option<Vec<String>> = changes
                    .iter()
                    .map(|change| inserted(change).map(str::to_owned))
                    .collect();
                let head = entry.and_then(|entry| {
                    let head = entry.page.named("head").next()?;
                    Page::tag_index(&head)
                });
                let (Some(texts), Some(head)) = (texts, head) else {
                    return Err(blocked);
                };
                if texts.iter().any(|text| text.starts_with("<!")) {
                    return Err(blocked);
                }
                changes = texts.into_iter().map(Change::Last).collect();
                on = head;
                self.locate("head", step.page, head, &[])?
            }
        };
        let (place, (file, tag)) = found;
        let Some((source, written)) = sources.get(file, tag) else {
            return Err(Blocked::new("the source is unknown", vec![place]));
        };
        let built = self.wanted_of(&name, step.page, step.on);
        for change in &mut changes {
            match change {
                Change::Head(words) => {
                    *change = in_head(source, tag, words)
                        .map(Change::Last)
                        .map_err(|reason| Blocked::new(reason, vec![place.clone()]))?;
                }
                Change::Caption(text) if !says_caption(source, tag, text) => {
                    return Err(Blocked::new("the source computes the caption", vec![place]));
                }
                _ => {}
            }
        }
        let edits = source_edits(step, &changes, source, tag, written, built)
            .map_err(|reason| Blocked::new(reason, vec![place.clone()]))?;
        Ok(Spot {
            on,
            path: source.path.clone(),
            place,
            source: Some((file, tag)),
            edits,
        })
    }

    fn find(&self, step: &Step) -> Result<Spot, Blocked> {
        match self.site.home(step.page).map(|home| &home.nature) {
            Some(Nature::Itself(tracked)) => self.on_page(step, tracked),
            Some(Nature::Built) => self.in_source(step, self.sources).map_err(|blocked| {
                let exported = self
                    .site
                    .pages
                    .get(step.page)
                    .is_some_and(|entry| entry.page.source.contains("self.__next_f"))
                    && blocked.reason == NOT_FOUND
                    && matches!(
                        step.fix,
                        "document-title" | "meta-description" | "meta-viewport"
                    );
                if exported {
                    Blocked::new(EXPORTED, blocked.places)
                } else {
                    blocked
                }
            }),
            Some(Nature::Untracked) | None => Err(Blocked::new(
                "the audited folder is not in git and rasp found no source for it",
                Vec::new(),
            )),
        }
    }

    fn all_agree(&self, steps: &[(&Step, Spot)], spot: (usize, usize)) -> Result<(), String> {
        let sources = self.sources;
        let (Some((_, written)), Some((first, wanted))) =
            (sources.get(spot.0, spot.1), steps.first())
        else {
            return Ok(());
        };
        let ignoring = touched(&first.changes);
        let mut located = self.located.borrow_mut();
        let located = located
            .entry(ignoring.iter().map(|name| (*name).to_owned()).collect())
            .or_default();
        if steps.iter().any(|(_, spot)| spot.edits != wanted.edits) {
            return Err("the same source tag makes elements that need different values".to_owned());
        }
        let covered: BTreeSet<(usize, usize)> = steps
            .iter()
            .map(|(step, spot)| (step.page, spot.on))
            .collect();
        let elements = self
            .wanted
            .get(&written.name)
            .map_or_else(Vec::new, |built| built.like(written, &ignoring));
        let other = elements
            .into_iter()
            .filter(|(page, _, _)| !first.measured || self.measured_pages.contains(page))
            .filter(|(page, tag, _)| !covered.contains(&(*page, *tag)))
            .filter(|(page, _, _)| self.twin(*page).is_none_or(|file| file == spot.0))
            .find(|(page, tag, wanted)| {
                let mut from_elsewhere = || {
                    located
                        .entry((*page, *tag))
                        .or_insert_with(|| {
                            let found = self.locate(&written.name, *page, *tag, &ignoring);
                            found.ok().map(|(_, own)| own)
                        })
                        .is_some_and(|own| own != spot)
                };
                let at_home = self.origins.get(page).is_some_and(|own| *own != spot.0);
                !(at_home && from_elsewhere())
                    && fits(written, wanted, &ignoring)
                    && self.belongs(spot.0, spot.1, *page)
                    && (at_home || !from_elsewhere())
            });
        match other {
            Some((page, _, _)) => Err(format!(
                "the same source tag also makes an element on {} that this fix does not suit",
                self.site
                    .pages
                    .get(*page)
                    .map_or("another page", |entry| entry.page.display.as_str())
            )),
            None => Ok(()),
        }
    }

    fn written_at(&self, page: usize, about: Option<usize>) -> Option<Place> {
        let entry = self
            .site
            .pages
            .get(page)
            .filter(|_| !self.site.is_built(page))?;
        let tag = entry.page.tags.get(about?)?;
        Some(Place {
            file: entry.page.display.clone(),
            line: entry.page.line_of_offset(tag.span.start),
        })
    }

    pub(crate) fn plan(&mut self, mut advice: Advice) -> Plan {
        advice.steps = merged(advice.steps);
        let mut plan = Plan {
            kept: advice
                .left
                .into_iter()
                .map(|left| Kept {
                    fix: left.fix,
                    page: Some(left.page),
                    about: left.about,
                    reason: left.reason,
                    places: self.written_at(left.page, left.about).into_iter().collect(),
                })
                .collect(),
            ..Plan::default()
        };
        for step in &advice.steps {
            let name = self
                .site
                .pages
                .get(step.page)
                .filter(|_| self.site.is_built(step.page))
                .and_then(|entry| entry.page.tags.get(step.on))
                .map(|tag| tag.name.clone());
            if let Some(name) = name {
                self.index(&name);
                self.index("head");
            }
        }
        let mut spots: BTreeMap<Order, Vec<(&Step, Spot)>> = BTreeMap::new();
        let mut broken: BTreeSet<(usize, &'static str)> = BTreeSet::new();
        for step in &advice.steps {
            let order = FIXES
                .iter()
                .position(|(id, _)| *id == step.fix)
                .unwrap_or_default();
            match self.find(step) {
                Ok(spot) => {
                    let key = spot.source.unwrap_or((step.page, step.on));
                    spots
                        .entry((order, spot.path.clone(), key.0, key.1))
                        .or_default()
                        .push((step, spot));
                }
                Err(blocked) => {
                    if step.group {
                        _ = broken.insert((step.page, step.fix));
                    }
                    plan.kept.push(kept(step, blocked));
                }
            }
        }
        for steps in spots.into_values() {
            let Some((first, spot)) = steps.first() else {
                continue;
            };
            let verdict = if steps
                .iter()
                .any(|(step, _)| broken.contains(&(step.page, step.fix)))
            {
                Err(TOGETHER.to_owned())
            } else if let Some(source) = spot.source {
                self.all_agree(&steps, source)
            } else {
                Ok(())
            };
            if let Err(reason) = verdict {
                for (step, _) in &steps {
                    if step.group {
                        _ = broken.insert((step.page, step.fix));
                    }
                    plan.kept
                        .push(kept(step, Blocked::new(&reason, vec![spot.place.clone()])));
                }
                continue;
            }
            let risky = steps.iter().find(|(step, _)| step.kind == Kind::Unsafe);
            let (kind, why) = if let Some((step, _)) = risky {
                (Kind::Unsafe, step.why)
            } else if self.source_varies(first.fix, spot) {
                (Kind::Unsafe, "the source can give the image another style")
            } else {
                (Kind::Safe, "")
            };
            let mut pages: BTreeMap<String, usize> = BTreeMap::new();
            for entry in steps
                .iter()
                .filter_map(|(step, _)| self.site.pages.get(step.page))
            {
                *pages.entry(entry.page.display.clone()).or_default() += 1;
            }
            if !plan.texts.contains_key(&spot.path)
                && let Some(text) = self.text_of(first, spot)
            {
                drop(plan.texts.insert(spot.path.clone(), text));
            }
            plan.fixes.push(Planned {
                fix: Fix {
                    rule: first.fix,
                    kind,
                    file: spot.place.file.clone(),
                    line: spot.place.line,
                    message: first.note.clone(),
                    pages: pages.len(),
                },
                path: spot.path.clone(),
                edits: spot.edits.clone(),
                covers: steps
                    .iter()
                    .filter_map(|(step, _)| Some((step.page, step.about?)))
                    .collect(),
                cure: Cure::Pages(pages),
                group: first.group,
                why,
                swap: None,
            });
        }
        plan.broken = broken;
        plan.keep_groups_whole(TOGETHER);
        plan
    }

    fn text_of(&self, step: &Step, spot: &Spot) -> Option<String> {
        Some(match spot.source {
            Some((file, _)) => self.sources.files.get(file)?.text.clone(),
            None => self.site.pages.get(step.page)?.page.source.clone(),
        })
    }

    fn source_varies(&self, fix: &str, spot: &Spot) -> bool {
        let varies = spot
            .source
            .and_then(|(file, tag)| self.sources.get(file, tag))
            .is_some_and(|(file, tag)| {
                matches!(
                    file.dialect,
                    Dialect::Jsx | Dialect::Vue | Dialect::Svelte | Dialect::Angular
                ) && (tag.open_ended
                    || ["class", "style"].iter().any(|name| {
                        tag.attr(name)
                            .is_some_and(|attr| attr.value == Value::Dynamic)
                    }))
            });
        varies && fix == "image-dimensions"
    }

    pub(crate) fn settle(&self, plan: &mut Plan) {
        let allow_unsafe = self.allow_unsafe;
        let (go, held): (Vec<Planned>, Vec<Planned>) = std::mem::take(&mut plan.fixes)
            .into_iter()
            .partition(|planned| allow_unsafe || planned.fix.kind == Kind::Safe);
        for planned in &held {
            for (page, about) in &planned.covers {
                plan.kept
                    .push(planned.fix.keep(*page, *about, &needs_unsafe(planned.why)));
            }
        }
        plan.fixes = go;
    }
}

pub(crate) fn needs_unsafe(why: &str) -> String {
    if why.is_empty() {
        "this fix needs --unsafe".to_owned()
    } else {
        format!("this fix needs --unsafe, because {why}")
    }
}

fn merged(steps: Vec<Step>) -> Vec<Step> {
    let mut out: Vec<Step> = Vec::new();
    let mut at: HashMap<(&str, usize, usize), usize> = HashMap::new();
    for step in steps {
        let key = (step.fix, step.page, step.on);
        let earlier = at.get(&key).and_then(|index| out.get_mut(*index));
        let Some(earlier) = earlier else {
            _ = at.insert(key, out.len());
            out.push(step);
            continue;
        };
        for change in step.changes {
            if !earlier.changes.contains(&change) {
                earlier.changes.push(change);
                earlier.note = format!("{}, {}", earlier.note, step.note);
            }
        }
        if step.kind > earlier.kind {
            earlier.kind = step.kind;
            earlier.why = step.why;
        }
    }
    out
}

fn kept(step: &Step, blocked: Blocked) -> Kept {
    Kept {
        fix: step.fix,
        page: Some(step.page),
        about: step.about,
        reason: blocked.reason,
        places: blocked.places,
    }
}

fn source_edits(
    step: &Step,
    changes: &[Change],
    source: &SourceFile,
    tag: usize,
    written: &Tag,
    built: Option<&Wanted>,
) -> Result<Vec<Edit>, String> {
    const REBUILD: &str =
        "the source already has it, but not on this page or not since the last build";
    const CHANGED: &str = "the source has changed since the build; build the site again";
    const DEPEND_ON_THE_PAGE: [&str; 5] = [
        "html-lang",
        "document-title",
        "meta-description",
        "image-alt",
        "image-dimensions",
    ];
    if source.shared && DEPEND_ON_THE_PAGE.contains(&step.fix) {
        return Err("other packages of the project use this file too".to_owned());
    }
    if step.fix == "image-dimensions" && source.takes_attributes(tag) && !imported(source, written)
    {
        return Err("the source fills in the image, so its size belongs there too".to_owned());
    }
    let mut edits = Vec::new();
    let mut renamed: BTreeSet<&str> = BTreeSet::new();
    for change in changes {
        if let Change::Rename(_, to) = change
            && (written.attr(to).is_some() || !renamed.insert(*to))
        {
            return Err(TWICE.to_owned());
        }
        if let Change::Set(_, text) | Change::Caption(text) = change
            && runs_as_code(text, source.dialect)
        {
            return Err("its text has braces, which the source would run as code".to_owned());
        }
        if let Change::Set("aria-label", name) = change
            && !is_in_the_source(source, written, name)
        {
            return Err(
                "the source computes what it stands for, so its name belongs there too".to_owned(),
            );
        }
        if let Some(text) = inserted(change) {
            if source.dialect == Dialect::Jsx && text.starts_with("<!") {
                return Err("the framework writes the doctype".to_owned());
            }
            if has_equivalent(source, text) {
                return Err(REBUILD.to_owned());
            }
        } else {
            if !source.takes_attributes(tag) {
                return Err("Markdown cannot hold this attribute".to_owned());
            }
            let name = match change {
                Change::Rename(from, _) => from.as_str(),
                Change::Set(name, _) | Change::Flag(name) | Change::Copy(_, name, _) => name,
                Change::Caption(_) => "alt",
                _ => "",
            };
            let now = written.attr(name).map(|attr| &attr.value);
            if already(now, change) {
                return Err(if written.open_ended && now.is_none() {
                    "the source passes this attribute in from elsewhere".to_owned()
                } else {
                    REBUILD.to_owned()
                });
            }
        }
        if inserted(change).is_none() {
            for name in touched(std::slice::from_ref(change)) {
                let now = written.attr(name).map(|attr| &attr.value);
                let before = built.and_then(|built| built.attr(name));
                if now == Some(&Value::Dynamic) && !matches!(change, Change::Rename(..)) {
                    return Err("the source computes this attribute".to_owned());
                }
                let same = match (now, before) {
                    (Some(Value::Dynamic), _) | (None, None) => true,
                    (Some(value), Some(before)) => {
                        same_value(name, value.text().unwrap_or_default(), before)
                    }
                    _ => false,
                };
                if !same {
                    return Err(CHANGED.to_owned());
                }
            }
        }
        let change = for_dialect(
            change,
            source.dialect,
            closes_voids(&source.text, &source.tags),
        );
        let edit = edit(&source.text, source.dialect, written, &change)
            .ok_or_else(|| cannot(&change).to_owned())?;
        edits.push(edit);
    }
    Ok(edits)
}

pub(crate) fn is_closed(site: &Site, page: usize, tracked: &BTreeSet<PathBuf>) -> Option<String> {
    let entry = site.pages.get(page)?;
    let path = &entry.path;
    if !tracked.contains(path) {
        return Some("the file is not in git".to_owned());
    }
    let home = site.home(page);
    if let Some(reason) = home.and_then(|home| installed(path, &home.folder.dir, site.vendored)) {
        return Some(reason);
    }
    if let Some(maker) = home.and_then(|home| home.maker_of(path)) {
        return Some(format!("{maker}, so the fix belongs in its source"));
    }
    let source = &entry.page.source;
    if entry.recall("broken", || source.contains('\u{fffd}')) {
        return Some("the file is not valid UTF-8".to_owned());
    }
    entry
        .recall("generated", || {
            generated(source) || made_by_generator(&entry.page)
        })
        .then(|| "the file says it is generated".to_owned())
}

pub(crate) const TOGETHER: &str = "the scripts have to change together, and one of them cannot";
const NOT_CHOSEN: &str = "the scripts have to change together, and some of them are only on pages that you did not choose";
const TWICE: &str = "the element would have the same attribute twice";

const fn cannot(change: &Change) -> &'static str {
    match change {
        Change::Head(_) | Change::Last(_) | Change::First(_) => {
            "its <head> has no closing tag to put it before"
        }
        _ => "the source computes this attribute",
    }
}

const UNSURE: &str = "the edited file would not read back the same";

fn reads_back(path: &str, before: &str, after: &str, dialect: Dialect, edits: &[&Edit]) -> bool {
    let read = |text: &str| {
        if dialect == Dialect::Jsx {
            super::sources::jsx_tags(path, text)
        } else {
            tags::scan(text, dialect)
        }
    };
    let edits = in_order(edits);
    let mut added: Vec<Range<usize>> = Vec::new();
    let mut grown = 0;
    let mut cut = 0;
    for edit in &edits {
        let start = edit.span.start + grown - cut;
        grown += edit.text.len();
        cut += edit.span.len();
        if edit.span.is_empty() && edit.text.trim_start().starts_with('<') {
            added.push(start..start + edit.text.len());
        }
    }
    let is_edited = |span: &Range<usize>| {
        let next = edits.partition_point(|edit| edit.span.start <= span.end);
        next.checked_sub(1)
            .and_then(|last| edits.get(last))
            .is_some_and(|edit| edit.span.end >= span.start)
    };
    let (before, after) = (read(before), read(after));
    let mut same: HashMap<usize, usize> = HashMap::new();
    let mut old = before.iter().enumerate();
    for (at, tag) in after.iter().enumerate() {
        let next = added.partition_point(|span| span.start <= tag.span.start);
        let is_new = next
            .checked_sub(1)
            .and_then(|last| added.get(last))
            .is_some_and(|span| tag.span.start < span.end);
        if is_new {
            let held = tag.parent.is_none_or(|parent| {
                same.get(&parent)
                    .is_some_and(|parent| may_hold(&before, *parent))
            });
            if !held {
                return false;
            }
            continue;
        }
        let Some((index, was)) = old.next() else {
            return false;
        };
        let parent = tag.parent.map(|parent| same.get(&parent).copied());
        if was.name != tag.name
            || parent != was.parent.map(Some)
            || !kept_attributes(was, tag, &is_edited)
        {
            return false;
        }
        _ = same.insert(at, index);
    }
    !before.is_empty() && old.next().is_none()
}

fn may_hold(tags: &[Tag], index: usize) -> bool {
    const IN_HEAD: [&str; 5] = ["meta", "link", "title", "script", "style"];
    let Some(holder) = tags.get(index) else {
        return false;
    };
    let implied = holder.name.eq_ignore_ascii_case("html")
        && !tags.iter().any(|tag| tag.name.eq_ignore_ascii_case("head"));
    implied
        || holder.name.eq_ignore_ascii_case("head")
        || tags
            .iter()
            .skip(index + 1)
            .any(|tag| tag.parent == Some(index) && IN_HEAD.contains(&tag.name.as_str()))
}

fn kept_attributes(was: &Tag, now: &Tag, is_edited: &dyn Fn(&Range<usize>) -> bool) -> bool {
    let count = |tag: &Tag, name: &str| tag.attrs.iter().filter(|attr| attr.name == name).count();
    was.attrs.iter().all(|attr| {
        now.attrs
            .iter()
            .any(|other| other.name == attr.name && other.value == attr.value)
            || is_edited(&attr.span)
    }) && now.attrs.iter().all(|attr| {
        let before = count(was, &attr.name);
        count(now, &attr.name) <= before.max(1)
            && (before > 0 || !attr.name.contains(['<', '"', '\'', '=']))
    })
}

impl Plan {
    pub(crate) fn render(&self, keep: &BTreeSet<usize>) -> Files {
        let mut edits: BTreeMap<&Path, Vec<&Edit>> = BTreeMap::new();
        for (at, planned) in self.fixes.iter().enumerate() {
            for (path, edit) in planned.files() {
                let own = edits.entry(path).or_default();
                if keep.contains(&at) {
                    own.extend(edit);
                }
            }
        }
        edits
            .into_iter()
            .filter_map(|(path, edits)| {
                let before = self.texts.get(path)?;
                let after = apply(before, &edits).unwrap_or_else(|| before.clone());
                Some((path.to_path_buf(), after))
            })
            .collect()
    }

    pub(crate) fn check(&mut self) {
        let mut taken: BTreeMap<&Path, Taken<'_>> = BTreeMap::new();
        let mut clashing: BTreeSet<usize> = BTreeSet::new();
        for (at, planned) in self.fixes.iter().enumerate() {
            let has_room = planned.files().all(|(path, edits)| {
                taken
                    .get(path.as_path())
                    .is_none_or(|taken| edits.iter().all(|edit| taken.has_room_for(edit)))
            });
            if has_room {
                for (path, edits) in planned.files() {
                    let taken = taken.entry(path).or_default();
                    for edit in edits {
                        taken.add(edit);
                    }
                }
            } else {
                _ = clashing.insert(at);
            }
        }
        for (at, planned) in std::mem::take(&mut self.fixes).into_iter().enumerate() {
            if clashing.contains(&at) {
                self.keep_all(&planned, "another fix changes the same place");
            } else {
                self.fixes.push(planned);
            }
        }
        let mut marked: BTreeMap<&Path, Vec<usize>> = BTreeMap::new();
        for (at, planned) in self.fixes.iter().enumerate() {
            if planned.cure != Cure::Config {
                for (path, _) in planned.files() {
                    marked.entry(path).or_default().push(at);
                }
            }
        }
        let unsure: BTreeSet<usize> = marked
            .into_iter()
            .flat_map(|(path, fixes)| self.unsound(path, &fixes))
            .collect();
        for (at, planned) in std::mem::take(&mut self.fixes).into_iter().enumerate() {
            if unsure.contains(&at) {
                self.keep_all(&planned, UNSURE);
            } else {
                self.fixes.push(planned);
            }
        }
    }

    fn unsound(&self, path: &Path, fixes: &[usize]) -> Vec<usize> {
        let name = path.to_string_lossy();
        let (Some(dialect), Some(before)) = (Dialect::detect(&name), self.texts.get(path)) else {
            return Vec::new();
        };
        let sound = |fixes: &[usize]| {
            let edits: Vec<&Edit> = fixes
                .iter()
                .filter_map(|at| self.fixes.get(*at))
                .flat_map(Planned::files)
                .filter(|(own, _)| own.as_path() == path)
                .flat_map(|(_, edits)| edits)
                .collect();
            apply(before, &edits)
                .is_some_and(|after| reads_back(&name, before, &after, dialect, &edits))
        };
        let mut good: Vec<usize> = Vec::new();
        let mut bad = Vec::new();
        let mut left = vec![fixes.to_vec()];
        while let Some(mut group) = left.pop() {
            let more: Vec<usize> = good.iter().chain(&group).copied().collect();
            if sound(&more) {
                good = more;
            } else if group.len() > 1 {
                let half = group.split_off(group.len().div_euclid(2));
                left.push(half);
                left.push(group);
            } else {
                bad.extend(group);
            }
        }
        bad
    }

    pub(crate) fn only_on(&mut self, wanted: &dyn Fn(usize) -> bool) {
        let (keep, dropped) = std::mem::take(&mut self.fixes)
            .into_iter()
            .partition(|planned| {
                planned.covers.is_empty() || planned.covers.iter().any(|(page, _)| wanted(*page))
            });
        self.fixes = keep;
        for planned in &dropped {
            self.breaks(planned);
        }
        self.keep_groups_whole(NOT_CHOSEN);
        self.kept.retain(|kept| kept.page.is_none_or(wanted));
    }

    fn breaks(&mut self, planned: &Planned) {
        if planned.group {
            self.broken.extend(
                planned
                    .covers
                    .iter()
                    .map(|(page, _)| (*page, planned.fix.rule)),
            );
        }
    }

    pub(crate) fn keep_groups_whole(&mut self, reason: &str) {
        loop {
            let (keep, dropped): (Vec<Planned>, Vec<Planned>) = std::mem::take(&mut self.fixes)
                .into_iter()
                .partition(|planned| {
                    !planned.group
                        || !planned
                            .covers
                            .iter()
                            .any(|(page, _)| self.broken.contains(&(*page, planned.fix.rule)))
                });
            self.fixes = keep;
            if dropped.is_empty() {
                return;
            }
            for planned in &dropped {
                self.keep_all(planned, reason);
            }
        }
    }

    fn keep_all(&mut self, planned: &Planned, reason: &str) {
        self.breaks(planned);
        if let Some(swap) = &planned.swap {
            pictures::leave(self, &swap.shown, reason, None);
        } else if planned.covers.is_empty() {
            self.kept.push(Kept {
                page: None,
                about: None,
                ..planned.fix.keep(0, 0, reason)
            });
        }
        self.kept.extend(
            planned
                .covers
                .iter()
                .map(|(page, about)| planned.fix.keep(*page, *about, reason)),
        );
    }

    pub(crate) fn leave_unwritable(&mut self, root: &Path, dry_run: bool) {
        let paths: Vec<PathBuf> = self.texts.keys().cloned().collect();
        let mut dirs = HashMap::new();
        let beside: Vec<PathBuf> = self
            .fixes
            .iter()
            .filter_map(|planned| planned.swap.as_ref())
            .map(|swap| swap.old.clone())
            .collect();
        for path in beside.iter().filter(|_| !dry_run) {
            if path
                .parent()
                .is_some_and(|dir| !takes_files(dir, &mut dirs))
            {
                self.forget(path, "its folder is read-only");
            }
        }
        for path in paths {
            let Ok(about) = std::fs::symlink_metadata(&path) else {
                self.forget(&path, "the file is gone");
                continue;
            };
            if about.file_type().is_symlink() {
                self.forget(&path, "the file is a symbolic link");
            } else if is_behind_a_link(&path, root) {
                self.forget(&path, "it is in a folder that is a symbolic link");
            } else if !dry_run
                && path
                    .parent()
                    .is_some_and(|dir| !takes_files(dir, &mut dirs))
            {
                self.forget(&path, "its folder is read-only");
            } else if about.permissions().readonly() {
                self.forget(&path, "the file is read-only");
            } else if path.to_str().is_none() {
                self.forget(&path, "its path is not UTF-8");
            }
        }
        self.leave_kept();
        self.leave_ignored(root);
    }

    fn leave_kept(&mut self) {
        let every = (0..self.fixes.len()).collect();
        for (path, after) in self.render(&every) {
            let content = crate::keep::Change::Content;
            let refused = self
                .texts
                .get(&path)
                .and_then(|before| crate::keep::refused(&path, before, &after, content));
            if let Some(keep) = refused {
                self.forget(&path, &format!("the file is {}", keep.one()));
            }
        }
    }

    fn leave_ignored(&mut self, root: &Path) {
        let paths: BTreeMap<String, PathBuf> = self
            .fixes
            .iter()
            .flat_map(Planned::touches)
            .map(|path| (relative(path, root), path.clone()))
            .collect();
        if paths.is_empty() {
            return;
        }
        let shown: Vec<&str> = paths.keys().map(String::as_str).collect();
        match git::ignored(root, &shown) {
            Ok(ignored) => {
                for path in ignored.iter().filter_map(|shown| paths.get(shown)) {
                    self.forget(path, "git ignores this file");
                }
            }
            Err(error) if format!("{error:#}").contains("not a git repository") => {}
            Err(_) => {
                for (shown, path) in &paths {
                    match git::ignored(root, &[shown]) {
                        Ok(ignored) if ignored.is_empty() => {}
                        Ok(_) => self.forget(path, "git ignores this file"),
                        Err(error) => self.forget(
                            path,
                            &format!("git cannot tell whether it ignores this file: {error:#}"),
                        ),
                    }
                }
            }
        }
    }

    fn forget(&mut self, path: &Path, reason: &str) {
        let (dropped, keep): (Vec<Planned>, Vec<Planned>) = std::mem::take(&mut self.fixes)
            .into_iter()
            .partition(|planned| planned.touches().any(|own| own == path));
        self.fixes = keep;
        for planned in dropped {
            self.keep_all(&planned, reason);
        }
    }
}

pub(super) fn is_behind_a_link(path: &Path, root: &Path) -> bool {
    path.ancestors()
        .skip(1)
        .take_while(|folder| *folder != root && folder.starts_with(root))
        .any(|folder| {
            folder
                .symlink_metadata()
                .is_ok_and(|about| about.is_symlink())
        })
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::Path;

    use super::{Cure, Dialect, Edit, Fix, Kind, Plan, Planned, apply, reads_back};

    fn planned(rule: &'static str, path: &Path, edits: &[(usize, usize, &str)]) -> Planned {
        Planned {
            fix: Fix {
                rule,
                kind: Kind::Safe,
                file: path.display().to_string(),
                line: 1,
                message: String::new(),
                pages: 1,
            },
            path: path.to_path_buf(),
            edits: edits
                .iter()
                .map(|(start, end, text)| Edit {
                    span: *start..*end,
                    text: (*text).to_owned(),
                })
                .collect(),
            covers: BTreeSet::new(),
            cure: Cure::Pages(BTreeMap::new()),
            group: false,
            why: "",
            swap: None,
        }
    }

    fn plan(text: &str, fixes: Vec<Planned>) -> Plan {
        Plan {
            fixes,
            kept: Vec::new(),
            texts: BTreeMap::from([(Path::new("a.html").to_path_buf(), text.to_owned())]),
            ..Plan::default()
        }
    }

    fn rules(plan: &Plan) -> Vec<&str> {
        plan.fixes.iter().map(|planned| planned.fix.rule).collect()
    }

    #[test]
    fn a_fix_can_be_left_out_without_losing_the_others() {
        let path = Path::new("a.html");
        let plan = plan(
            "<p><b></b></p>",
            vec![
                planned("one", path, &[(2, 2, " x")]),
                planned("two", path, &[(5, 5, " y")]),
            ],
        );
        let text = |keep: &[usize]| plan.render(&keep.iter().copied().collect())[path].clone();
        assert_eq!(text(&[0, 1]), "<p x><b y></b></p>", "both");
        assert_eq!(text(&[1]), "<p><b y></b></p>", "second");
        assert_eq!(text(&[]), "<p><b></b></p>", "none");
    }

    #[test]
    fn edits_that_overlap_or_break_the_page_are_dropped() {
        let path = Path::new("a.html");
        let text = "<p class=a>x</p>";
        let mut clash = plan(
            text,
            vec![
                planned("first", path, &[(3, 10, "id=b")]),
                planned("clash", path, &[(5, 8, "z")]),
            ],
        );
        clash.check();
        assert_eq!(rules(&clash), ["first"], "overlap");
        let mut cut = plan(text, vec![planned("cut", path, &[(0, 11, "")])]);
        cut.check();
        assert!(rules(&cut).is_empty(), "a lost tag");
    }

    #[test]
    fn files_that_git_ignores_are_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let (own, ignored) = (root.join("a b[1].html"), root.join("ü.html"));
        let files = |root: &Path| {
            let mut plan = plan("", Vec::new());
            for path in [&own, &ignored] {
                std::fs::write(path, "<p>").unwrap();
                drop(plan.texts.insert(path.clone(), "<p>".to_owned()));
                plan.fixes.push(planned("x", path, &[(2, 2, " id=x")]));
            }
            drop(plan.texts.remove(Path::new("a.html")));
            plan.leave_unwritable(root, false);
            plan.fixes.len()
        };
        assert_eq!(files(root), 2, "no repository");
        std::fs::write(root.join(".gitignore"), "ü.html").unwrap();
        assert!(crate::hooks::git::succeeds(root, &["init", "-q"]), "init");
        assert_eq!(files(root), 1, "ignored");
        std::fs::remove_file(root.join(".gitignore")).unwrap();
        assert_eq!(files(root), 2, "nothing is ignored");
    }

    #[test]
    fn files_that_no_fix_may_change_are_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let (free, signed) = (root.join("a.html"), root.join("b.html"));
        std::fs::write(root.join("b.html.asc"), "-----BEGIN PGP SIGNATURE-----\n").unwrap();
        let mut plan = plan("", Vec::new());
        drop(plan.texts.remove(Path::new("a.html")));
        for path in [&free, &signed] {
            std::fs::write(path, "<p>").unwrap();
            drop(plan.texts.insert(path.clone(), "<p>".to_owned()));
            plan.fixes.push(planned("x", path, &[(2, 2, " id=x")]));
        }
        plan.leave_unwritable(&root, false);
        let paths: Vec<&Path> = plan.fixes.iter().map(|fix| fix.path.as_path()).collect();
        assert_eq!(paths, [free.as_path()]);
        assert_eq!(plan.kept.len(), 1, "{:?}", plan.kept);
    }

    #[test]
    fn a_result_reads_back_as_the_same_tags() {
        let same = |text: &str, edits: &[(usize, usize, &str)]| {
            let edits = planned("x", Path::new("a.html"), edits).edits;
            let edits: Vec<&Edit> = edits.iter().collect();
            let after = apply(text, &edits).unwrap();
            reads_back("a.html", text, &after, Dialect::Html, &edits)
        };
        let page = "<head><meta name=a></head><header><p id=y>x</p></header>";
        assert!(same(page, &[(36, 36, " class=x")]), "an attribute");
        assert!(same(page, &[(19, 19, "<title>x</title>")]), "in the head");
        assert!(!same(page, &[(47, 47, "<title>x</title>")]), "elsewhere");
        assert!(!same(page, &[(36, 36, " id=z")]), "twice");
        assert!(!same(page, &[(26, 26, "<div>")]), "another parent");
        assert!(!same(page, &[(36, 36, " <b")]), "swallowed");
        assert!(!same(page, &[(6, 19, "")]), "a lost tag");
        assert!(!same("<p id=x>", &[(8, 8, " <b>")]), "no head");
    }
}

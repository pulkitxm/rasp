use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::edit::{Change, Edit, apply, edit, overlaps};
use super::markup::{self, Dialect, Tag, Value};
use super::origin::Folder;
use super::page::Page;
use super::remedies::{Advice, FIXES, Kind, Step, already};
use super::site::Site;
use super::sources::{Located, Place, SourceFile, Sources, Wanted, fits, generated, same_value};
use crate::hooks::git;

type Order = (usize, PathBuf, usize, usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum State {
    Planned,
    Applied,
    Undone,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct Fix {
    pub(crate) rule: &'static str,
    pub(crate) kind: Kind,
    pub(crate) state: State,
    pub(crate) file: String,
    pub(crate) line: usize,
    pub(crate) message: String,
    pub(crate) pages: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) reason: Option<String>,
}

impl Fix {
    fn keep(&self, page: usize, about: usize, reason: &str) -> Kept {
        Kept {
            fix: self.rule,
            page,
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
pub(crate) enum Work {
    Text(PathBuf, Vec<Edit>),
    Bytes(PathBuf, Vec<u8>),
}

impl Work {
    pub(crate) fn path(&self) -> &Path {
        match self {
            Self::Text(path, _) | Self::Bytes(path, _) => path,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Planned {
    pub(crate) fix: Fix,
    pub(crate) work: Work,
    pub(crate) covers: BTreeSet<(usize, usize)>,
    pub(crate) group: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Kept {
    pub(crate) fix: &'static str,
    pub(crate) page: usize,
    pub(crate) about: Option<usize>,
    pub(crate) reason: String,
    pub(crate) places: Vec<Place>,
}

#[derive(Debug, Default)]
pub(crate) struct Plan {
    pub(crate) fixes: Vec<Planned>,
    pub(crate) kept: Vec<Kept>,
}

pub(crate) enum Ground<'a> {
    Pages(&'a BTreeSet<PathBuf>),
    Sources(&'a Sources),
    Nothing,
}

impl<'a> Ground<'a> {
    pub(crate) const fn of(folder: &'a Folder, sources: &'a Sources) -> Self {
        match folder {
            Folder::Itself(tracked) => Self::Pages(tracked),
            Folder::Built => Self::Sources(sources),
            Folder::Untracked => Self::Nothing,
        }
    }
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
    path: PathBuf,
    place: Place,
    source: Option<(usize, usize)>,
    edits: Vec<Edit>,
}

pub(crate) struct Planner<'a> {
    pub(crate) site: &'a Site,
    pub(crate) ground: Ground<'a>,
    pub(crate) allow_unsafe: bool,
    pub(crate) measured_pages: BTreeSet<usize>,
    wanted: HashMap<String, Vec<(usize, usize, Wanted)>>,
}

fn touched(changes: &[Change]) -> Vec<&str> {
    changes
        .iter()
        .flat_map(|change| match change {
            Change::Set(name, _) | Change::Flag(name) | Change::Remove(name) => vec![*name],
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
    let tags = markup::scan(text, Dialect::Html);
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
        .any(|other| {
            if tag.attr("charset").is_some() {
                return other.attr("charset").is_some();
            }
            ["name", "rel", "href"].iter().all(|name| same(other, name))
        })
}

fn for_dialect(change: &Change, dialect: Dialect) -> Change {
    if dialect != Dialect::Jsx {
        return change.clone();
    }
    let rewrite = |text: &str| {
        text.replace(" charset=", " charSet=")
            .replace(" crossorigin>", " crossOrigin=\"\">")
            .replace(" fetchpriority=", " fetchPriority=")
            .strip_suffix('>')
            .map_or_else(|| text.to_owned(), |open| format!("{open} />"))
    };
    match change {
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
            .filter(|raw| {
                raw.chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '_' | '$'))
            })
            .is_some_and(|name| {
                !name.is_empty() && file.text.contains(&format!("import {name} from "))
            }),
    }
}

impl<'a> Planner<'a> {
    pub(crate) fn new(site: &'a Site, ground: Ground<'a>, allow_unsafe: bool) -> Self {
        Self {
            site,
            ground,
            allow_unsafe,
            measured_pages: BTreeSet::new(),
            wanted: HashMap::new(),
        }
    }

    fn index(&mut self, name: &str) {
        if self.wanted.contains_key(name) {
            return;
        }
        let mut found = Vec::new();
        for (index, entry) in self.site.pages.iter().enumerate() {
            for element in entry.page.named(name) {
                if let Some(tag) = Page::tag_index(&element) {
                    found.push((index, tag, Wanted::of(&element)));
                }
            }
        }
        drop(self.wanted.insert(name.to_owned(), found));
    }

    fn wanted_of(&self, name: &str, page: usize, tag: usize) -> Option<&Wanted> {
        let all = self.wanted.get(name)?;
        let at = all
            .binary_search_by_key(&(page, tag), |(page, tag, _)| (*page, *tag))
            .ok()?;
        all.get(at).map(|(_, _, wanted)| wanted)
    }

    pub(crate) fn whereabouts(&mut self, page: usize, tag: usize) -> Result<Place, Vec<Place>> {
        let Some(entry) = self.site.pages.get(page) else {
            return Err(Vec::new());
        };
        let Some(found) = entry.page.tags.get(tag) else {
            return Err(Vec::new());
        };
        match &self.ground {
            Ground::Pages(_) => Ok(Place {
                file: entry.page.display.clone(),
                line: entry.page.line_of_offset(found.span.start),
            }),
            Ground::Nothing => Err(Vec::new()),
            Ground::Sources(_) => {
                self.index(&found.name);
                match self.locate(&found.name, page, tag, &[]) {
                    Ok((file, _)) => Ok(file),
                    Err(blocked) => Err(blocked.places),
                }
            }
        }
    }

    fn locate(
        &self,
        name: &str,
        page: usize,
        tag: usize,
        ignoring: &[&str],
    ) -> Result<(Place, (usize, usize)), Blocked> {
        let Ground::Sources(sources) = &self.ground else {
            return Err(Blocked::new("the source is unknown", Vec::new()));
        };
        let Some(wanted) = self.wanted_of(name, page, tag) else {
            return Err(Blocked::new("the page does not write this tag", Vec::new()));
        };
        let entry = self.site.pages.get(page);
        let fits_page = |file: usize, tag: usize| {
            entry.is_none_or(|entry| sources.belongs(file, tag, &entry.page))
        };
        match sources.locate(wanted, ignoring, &fits_page) {
            Located::One(file, tag) => sources
                .files
                .get(file)
                .map(|found| (found.place(tag), (file, tag)))
                .ok_or_else(|| Blocked::new("the source is unknown", Vec::new())),
            Located::Many(places) => Err(Blocked::new(
                "more than one tag in the source looks like this one",
                places,
            )),
            Located::Nowhere(places) if places.is_empty() => {
                Err(Blocked::new("rasp did not find its source", places))
            }
            Located::Nowhere(places) => Err(Blocked::new(
                "no tag in the source is certainly this one",
                places,
            )),
        }
    }

    fn on_page(&self, step: &Step, tracked: &BTreeSet<PathBuf>) -> Result<Spot, Blocked> {
        let unknown = || Blocked::new("the page does not write this tag", Vec::new());
        let entry = self.site.pages.get(step.page).ok_or_else(unknown)?;
        let path = entry.path.clone().ok_or_else(unknown)?;
        let tag = entry.page.tags.get(step.on).ok_or_else(unknown)?;
        let place = Place {
            file: entry.page.display.clone(),
            line: entry.page.line_of_offset(tag.span.start),
        };
        if !tracked.contains(&path) {
            return Err(Blocked::new("the file is not in git", vec![place]));
        }
        let source = &entry.page.source;
        if source.contains('\u{fffd}') {
            return Err(Blocked::new("the file is not valid UTF-8", vec![place]));
        }
        if generated(source) {
            return Err(Blocked::new("the file says it is generated", vec![place]));
        }
        let written = source.get(tag.span.clone()).unwrap_or_default();
        if markup::front_matter_end(source) > 0
            || ["{%", "{{", "<%", "<?"]
                .iter()
                .any(|mark| written.contains(mark))
        {
            return Err(Blocked::new(
                "the file is a template, not a page",
                vec![place],
            ));
        }
        let edits: Option<Vec<Edit>> = step
            .changes
            .iter()
            .map(|change| edit(&entry.page.source, Dialect::Html, tag, change))
            .collect();
        match edits {
            Some(edits) => Ok(Spot {
                path,
                place,
                source: None,
                edits,
            }),
            None => Err(Blocked::new("the attribute cannot be edited", vec![place])),
        }
    }

    fn in_source(&self, step: &Step, sources: &Sources) -> Result<Spot, Blocked> {
        let entry = self.site.pages.get(step.page);
        let name = entry
            .and_then(|entry| entry.page.tags.get(step.on))
            .map_or_else(String::new, |tag| tag.name.clone());
        let ignoring = touched(&step.changes);
        let mut changes = step.changes.clone();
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
                self.locate("head", step.page, head, &[])?
            }
        };
        let (place, (file, tag)) = found;
        let Some((source, written)) = sources.get(file, tag) else {
            return Err(Blocked::new("the source is unknown", vec![place]));
        };
        let built = self.wanted_of(&name, step.page, step.on);
        let edits = source_edits(step, &changes, source, tag, written, built)
            .map_err(|reason| Blocked::new(reason, vec![place.clone()]))?;
        Ok(Spot {
            path: source.path.clone(),
            place,
            source: Some((file, tag)),
            edits,
        })
    }

    fn find(&self, step: &Step) -> Result<Spot, Blocked> {
        match &self.ground {
            Ground::Pages(tracked) => self.on_page(step, tracked),
            Ground::Sources(sources) => self.in_source(step, sources),
            Ground::Nothing => Err(Blocked::new(
                "the audited folder is not in git and rasp found no source for it",
                Vec::new(),
            )),
        }
    }

    fn all_agree(&self, steps: &[(usize, &Step)], spot: (usize, usize)) -> Result<(), String> {
        let Ground::Sources(sources) = &self.ground else {
            return Ok(());
        };
        let (Some((_, written)), Some((_, first))) = (sources.get(spot.0, spot.1), steps.first())
        else {
            return Ok(());
        };
        let ignoring = touched(&first.changes);
        if steps.iter().any(|(_, step)| step.changes != first.changes) {
            return Err("the same source tag makes elements that need different values".to_owned());
        }
        let covered: BTreeSet<(usize, usize)> =
            steps.iter().map(|(_, step)| (step.page, step.on)).collect();
        let other = self
            .wanted
            .get(&written.name)
            .into_iter()
            .flatten()
            .filter(|(page, _, _)| !first.measured || self.measured_pages.contains(page))
            .filter(|(page, tag, _)| !covered.contains(&(*page, *tag)))
            .find(|(page, _, wanted)| {
                fits(written, wanted, &ignoring)
                    && self
                        .site
                        .pages
                        .get(*page)
                        .is_some_and(|entry| sources.belongs(spot.0, spot.1, &entry.page))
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

    pub(crate) fn plan(&mut self, mut advice: Advice) -> Plan {
        advice.steps = merged(advice.steps);
        let mut plan = Plan {
            kept: advice
                .left
                .into_iter()
                .map(|left| Kept {
                    fix: left.fix,
                    page: left.page,
                    about: left.about,
                    reason: left.reason,
                    places: Vec::new(),
                })
                .collect(),
            ..Plan::default()
        };
        if matches!(self.ground, Ground::Sources(_)) {
            for step in &advice.steps {
                let name = self
                    .site
                    .pages
                    .get(step.page)
                    .and_then(|entry| entry.page.tags.get(step.on))
                    .map(|tag| tag.name.clone());
                if let Some(name) = name {
                    self.index(&name);
                }
            }
            self.index("head");
        }
        let mut spots: BTreeMap<Order, Vec<(usize, &Step)>> = BTreeMap::new();
        let mut found: HashMap<usize, Spot> = HashMap::new();
        let mut broken: BTreeSet<(usize, &str)> = BTreeSet::new();
        for (at, step) in advice.steps.iter().enumerate() {
            let order = FIXES
                .iter()
                .position(|(id, _, _)| *id == step.fix)
                .unwrap_or_default();
            match self.find(step) {
                Ok(spot) => {
                    let key = spot.source.unwrap_or((step.page, step.on));
                    spots
                        .entry((order, spot.path.clone(), key.0, key.1))
                        .or_default()
                        .push((at, step));
                    drop(found.insert(at, spot));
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
            let Some((at, first)) = steps.first() else {
                continue;
            };
            let Some(spot) = found.remove(at) else {
                continue;
            };
            let verdict = if steps
                .iter()
                .any(|(_, step)| broken.contains(&(step.page, step.fix)))
            {
                Err("the scripts have to change together, and one of them cannot".to_owned())
            } else if let Some(source) = spot.source {
                self.all_agree(&steps, source)
            } else {
                Ok(())
            };
            if let Err(reason) = verdict {
                for (_, step) in &steps {
                    if step.group {
                        _ = broken.insert((step.page, step.fix));
                    }
                    plan.kept
                        .push(kept(step, Blocked::new(&reason, vec![spot.place.clone()])));
                }
                continue;
            }
            let kind = steps
                .iter()
                .map(|(_, step)| step.kind)
                .chain([self.source_kind(first.fix, &spot)])
                .max()
                .unwrap_or(Kind::Unsafe);
            let pages: BTreeSet<usize> = steps.iter().map(|(_, step)| step.page).collect();
            plan.fixes.push(Planned {
                fix: Fix {
                    rule: first.fix,
                    kind,
                    state: State::Planned,
                    file: spot.place.file,
                    line: spot.place.line,
                    message: first.note.clone(),
                    pages: pages.len(),
                    reason: None,
                },
                work: Work::Text(spot.path, spot.edits),
                covers: steps
                    .iter()
                    .filter_map(|(_, step)| Some((step.page, step.about?)))
                    .collect(),
                group: first.group,
            });
        }
        Self::drop_broken_groups(&mut plan, &broken);
        plan
    }

    fn drop_broken_groups(plan: &mut Plan, broken: &BTreeSet<(usize, &str)>) {
        let (keep, dropped): (Vec<Planned>, Vec<Planned>) = std::mem::take(&mut plan.fixes)
            .into_iter()
            .partition(|planned| {
                !planned.group
                    || !planned
                        .covers
                        .iter()
                        .any(|(page, _)| broken.contains(&(*page, planned.fix.rule)))
            });
        plan.fixes = keep;
        for planned in dropped {
            for &(page, about) in &planned.covers {
                plan.kept.push(planned.fix.keep(
                    page,
                    about,
                    "the scripts have to change together, and one of them cannot",
                ));
            }
        }
    }

    fn source_kind(&self, fix: &str, spot: &Spot) -> Kind {
        let Ground::Sources(sources) = &self.ground else {
            return Kind::Safe;
        };
        let drawn_later = spot
            .source
            .and_then(|(file, _)| sources.files.get(file))
            .is_some_and(|file| {
                matches!(
                    file.dialect,
                    Dialect::Jsx | Dialect::Vue | Dialect::Svelte | Dialect::Angular
                )
            });
        if drawn_later && matches!(fix, "button-type" | "duplicate-id" | "image-dimensions") {
            Kind::Unsafe
        } else {
            Kind::Safe
        }
    }

    pub(crate) fn settle(&self, plan: &mut Plan) {
        let allow_unsafe = self.allow_unsafe;
        let (go, held): (Vec<Planned>, Vec<Planned>) = std::mem::take(&mut plan.fixes)
            .into_iter()
            .partition(|planned| allow_unsafe || planned.fix.kind == Kind::Safe);
        for planned in &held {
            for (page, about) in &planned.covers {
                plan.kept.push(
                    planned
                        .fix
                        .keep(*page, *about, "this fix needs --fix --unsafe"),
                );
            }
        }
        plan.fixes = go;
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
        earlier.kind = earlier.kind.max(step.kind);
    }
    out
}

fn kept(step: &Step, blocked: Blocked) -> Kept {
    Kept {
        fix: step.fix,
        page: step.page,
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
    const REBUILD: &str = "the source already has it; build the site again";
    const CHANGED: &str = "the source has changed since the build; build the site again";
    if step.fix == "image-dimensions" && source.takes_attributes(tag) && !imported(source, written)
    {
        return Err("the source fills in the image, so its size belongs there too".to_owned());
    }
    let mut edits = Vec::new();
    for change in changes {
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
                Change::Set(name, _) | Change::Flag(name) | Change::Remove(name) => name,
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
        let change = for_dialect(change, source.dialect);
        let edit = edit(&source.text, source.dialect, written, &change)
            .ok_or_else(|| "the source computes this attribute".to_owned())?;
        edits.push(edit);
    }
    Ok(edits)
}

const UNSURE: &str = "the edited file would not read back the same";

fn reads_back(path: &str, before: &str, after: &str, dialect: Dialect, added: usize) -> bool {
    let names = |text: &str| -> Option<Vec<String>> {
        let tags = if dialect == Dialect::Jsx {
            super::sources::jsx_tags(path, text)
        } else {
            markup::scan(text, dialect)
        };
        (!tags.is_empty()).then(|| tags.into_iter().map(|tag| tag.name).collect())
    };
    let (Some(before), Some(after)) = (names(before), names(after)) else {
        return false;
    };
    let mut rest = after.iter();
    after.len() == before.len() + added && before.iter().all(|name| rest.any(|other| other == name))
}

impl Plan {
    pub(crate) fn render(
        &self,
        originals: &BTreeMap<PathBuf, Vec<u8>>,
        without: &BTreeSet<&str>,
    ) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut out = originals.clone();
        let mut edits: BTreeMap<&Path, Vec<&Edit>> = BTreeMap::new();
        for planned in &self.fixes {
            if without.contains(planned.fix.rule) {
                continue;
            }
            match &planned.work {
                Work::Text(path, more) => edits.entry(path).or_default().extend(more),
                Work::Bytes(path, bytes) => {
                    drop(out.insert(path.clone(), bytes.clone()));
                }
            }
        }
        for (path, edits) in edits {
            let text = originals
                .get(path)
                .and_then(|bytes| std::str::from_utf8(bytes).ok())
                .and_then(|text| apply(text, &edits));
            if let Some(text) = text {
                drop(out.insert(path.to_path_buf(), text.into_bytes()));
            }
        }
        out
    }

    pub(crate) fn check(&mut self) {
        let mut taken: BTreeMap<PathBuf, Vec<Edit>> = BTreeMap::new();
        let mut clashing = Vec::new();
        for (at, planned) in self.fixes.iter().enumerate() {
            let Work::Text(path, edits) = &planned.work else {
                continue;
            };
            let taken = taken.entry(path.clone()).or_default();
            if edits
                .iter()
                .any(|edit| taken.iter().any(|other| overlaps(edit, other)))
            {
                clashing.push(at);
            } else {
                taken.extend(edits.iter().cloned());
            }
        }
        for at in clashing.into_iter().rev() {
            drop(self.fixes.remove(at));
        }
        let paths: BTreeSet<PathBuf> = self
            .fixes
            .iter()
            .map(|planned| planned.work.path().to_path_buf())
            .collect();
        for path in paths {
            let Ok(bytes) = std::fs::read(&path) else {
                self.forget(&path, UNSURE);
                continue;
            };
            let Ok(before) = String::from_utf8(bytes) else {
                if Dialect::detect(&path.to_string_lossy()).is_some() {
                    self.forget(&path, UNSURE);
                }
                continue;
            };
            let name = path.to_string_lossy().into_owned();
            let Some(dialect) = Dialect::detect(&name) else {
                continue;
            };
            let edits: Vec<&Edit> = self
                .fixes
                .iter()
                .filter_map(|planned| match &planned.work {
                    Work::Text(of, edits) if *of == path => Some(edits),
                    _ => None,
                })
                .flatten()
                .collect();
            let added: BTreeSet<(usize, &str)> = edits
                .iter()
                .map(|edit| (edit.span.start, edit.text.trim_start()))
                .filter(|(_, text)| text.starts_with('<') && !text.starts_with("<!"))
                .collect();
            let good = apply(&before, &edits)
                .is_some_and(|after| reads_back(&name, &before, &after, dialect, added.len()));
            if !good {
                self.forget(&path, UNSURE);
            }
        }
    }

    pub(crate) fn leave_ignored(&mut self, root: &Path) {
        const AT_ONCE: usize = 200;
        let paths: Vec<String> = self
            .fixes
            .iter()
            .map(|planned| planned.work.path().to_string_lossy().into_owned())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        for some in paths.chunks(AT_ONCE) {
            let mut args = vec!["-c", "core.quotePath=false", "check-ignore", "--"];
            args.extend(some.iter().map(String::as_str));
            for path in git::text(root, &args).unwrap_or_default().lines() {
                self.forget(Path::new(path), "git ignores this file");
            }
        }
    }

    fn forget(&mut self, path: &Path, reason: &str) {
        let (dropped, keep): (Vec<Planned>, Vec<Planned>) = std::mem::take(&mut self.fixes)
            .into_iter()
            .partition(|planned| planned.work.path() == path);
        self.fixes = keep;
        for planned in dropped {
            for &(page, about) in &planned.covers {
                self.kept.push(planned.fix.keep(page, about, reason));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::Path;

    use super::{Dialect, Edit, Fix, Kind, Plan, Planned, State, Work, reads_back};

    fn planned(rule: &'static str, path: &Path, edits: &[(usize, usize, &str)]) -> Planned {
        Planned {
            fix: Fix {
                rule,
                kind: Kind::Safe,
                state: State::Planned,
                file: path.display().to_string(),
                line: 1,
                message: String::new(),
                pages: 1,
                reason: None,
            },
            work: Work::Text(
                path.to_path_buf(),
                edits
                    .iter()
                    .map(|(start, end, text)| Edit {
                        span: *start..*end,
                        text: (*text).to_owned(),
                    })
                    .collect(),
            ),
            covers: BTreeSet::new(),
            group: false,
        }
    }

    fn rules(plan: &Plan) -> Vec<&str> {
        plan.fixes.iter().map(|planned| planned.fix.rule).collect()
    }

    #[test]
    fn a_fix_can_be_left_out_without_losing_the_others() {
        let path = Path::new("a.html");
        let plan = Plan {
            fixes: vec![
                planned("one", path, &[(2, 2, " x")]),
                planned("two", path, &[(6, 6, " y")]),
            ],
            kept: Vec::new(),
        };
        let before = BTreeMap::from([(path.to_path_buf(), b"<p><b></b></p>".to_vec())]);
        let text = |without: &[&str]| {
            let after = plan.render(&before, &without.iter().copied().collect());
            String::from_utf8(after[path].clone()).unwrap()
        };
        assert_eq!(text(&[]), "<p x><b> y</b></p>", "both");
        assert_eq!(text(&["one"]), "<p><b> y</b></p>", "second");
        assert_eq!(text(&["one", "two"]), "<p><b></b></p>", "none");
    }

    #[test]
    fn edits_that_overlap_or_break_the_page_are_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.html");
        std::fs::write(&path, "<p class=a>x</p>").unwrap();
        let mut plan = Plan {
            fixes: vec![
                planned("first", &path, &[(3, 10, "id=b")]),
                planned("clash", &path, &[(5, 8, "z")]),
            ],
            kept: Vec::new(),
        };
        plan.check();
        assert_eq!(rules(&plan), ["first"], "overlap");
        let mut plan = Plan {
            fixes: vec![planned("cut", &path, &[(0, 11, "")])],
            kept: Vec::new(),
        };
        plan.check();
        assert!(rules(&plan).is_empty(), "a lost tag");
    }

    #[test]
    fn a_file_in_another_encoding_keeps_no_fix() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.html");
        std::fs::write(&path, b"<p>x\xe9</p>").unwrap();
        let mut plan = Plan {
            fixes: vec![planned("one", &path, &[(2, 2, " x")])],
            kept: Vec::new(),
        };
        plan.check();
        assert!(rules(&plan).is_empty(), "latin 1");
    }

    #[test]
    fn a_result_reads_back_as_the_same_tags() {
        let same = |before: &str, after: &str, added: usize| {
            reads_back("a.html", before, after, Dialect::Html, added)
        };
        assert!(same("<p><b></b></p>", "<p id=x><b></b></p>", 0), "same");
        assert!(same("<p></p>", "<meta><p></p>", 1), "one more");
        assert!(!same("<p><b></b></p>", "<p <b></b></p>", 0), "swallowed");
        assert!(!same("<p></p>", "<meta><p></p>", 0), "unexpected");
    }
}

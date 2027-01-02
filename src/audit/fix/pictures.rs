use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::{Path, PathBuf};

use percent_encoding::{AsciiSet, CONTROLS, percent_decode_str, utf8_percent_encode};
use rayon::prelude::*;
use scraper::ElementRef;

use super::assets::{is_style_source, only_styles, without_comments};
use super::edit::Edit;
use super::journal::{is_committed, read_file};
use super::origin::Nature;
use super::page::local_target;
use super::plan::{Cure, Fix, Kept, Plan, Planned, is_behind_a_link, is_closed, needs_unsafe};
use super::remedies::{Kind, candidates, shown_by_scripts};
use super::site::{Home, Site, SitePage};
use super::sources::{Place, Projects, SourceFile, Sources, generated, installed, stand_in};
use super::tags::{Dialect, Tag, Value};
use super::webp::{Made, as_webp};
use crate::audit::discover::{Folder, relative};
use crate::audit::static_audit::human_bytes;
use crate::audit::summary::Report;
use crate::diagnostic::LineIndex;

pub(crate) const RULE: &str = "large-asset";

const LOSSY: &str = "a JPEG becomes smaller only by losing detail, so save it again yourself, as WebP or AVIF and no larger than it is shown";
const FAINT: &str =
    "a browser may draw its half transparent colours one step of 255 lighter or darker";
const UNUSED: &str = "no image tag or style that rasp can change shows it";

const ENCODED: &AsciiSet = &CONTROLS.add(b' ').add(b'"').add(b'%').add(b'<').add(b'>');

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Swap {
    pub(crate) shown: String,
    pub(crate) new: PathBuf,
    pub(crate) made: Vec<u8>,
    pub(crate) old: PathBuf,
    pub(crate) before: Vec<u8>,
    pub(crate) goes: bool,
    pub(crate) more: Vec<(PathBuf, Vec<Edit>)>,
    pub(crate) texts: Vec<PathBuf>,
}

pub(crate) struct Pictures<'a> {
    pub(crate) site: &'a Site,
    pub(crate) sources: &'a Sources,
    pub(crate) root: &'a Path,
    pub(crate) only: Option<(&'a BTreeSet<String>, &'a BTreeSet<PathBuf>)>,
    pub(crate) allow_unsafe: bool,
}

struct Heavy<'a> {
    shown: &'a str,
    seen: PathBuf,
    home: &'a Home,
    old: PathBuf,
    name: String,
    before: Vec<u8>,
}

impl Heavy<'_> {
    fn is_at(&self, path: &Path) -> bool {
        [&self.old, &self.seen]
            .iter()
            .any(|own| own.as_os_str().eq_ignore_ascii_case(path))
    }
}

struct Text {
    path: PathBuf,
    shown: String,
    content: String,
    open: Vec<Range<usize>>,
    page: Option<usize>,
}

struct Use {
    edits: Vec<(usize, Vec<Edit>)>,
    named: Option<Place>,
    built: Option<Place>,
    pages: usize,
    risky: Option<&'static str>,
}

fn is_picture(path: &Path, kinds: &[&str]) -> bool {
    path.extension()
        .is_some_and(|own| kinds.iter().any(|kind| own.eq_ignore_ascii_case(kind)))
}

fn holds_no_text(path: &Path) -> bool {
    is_picture(
        path,
        &[
            "avif", "bmp", "eot", "gif", "gz", "ico", "jpeg", "jpg", "mov", "mp3", "mp4", "otf",
            "png", "tar", "tif", "ttf", "wasm", "webm", "webp", "woff", "woff2", "zip",
        ],
    )
}

const fn in_a_name(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'@' | b'_') || byte >= 0x80
}

fn spellings(name: &str) -> Vec<String> {
    let encoded = utf8_percent_encode(name, ENCODED)
        .to_string()
        .to_ascii_lowercase();
    let mut all = vec![name.to_owned()];
    if encoded != name {
        all.push(encoded);
    }
    all
}

fn mentions(text: &str, name: &str) -> Vec<Range<usize>> {
    let lower = text.to_ascii_lowercase();
    let bytes = text.as_bytes();
    spellings(&name.to_ascii_lowercase())
        .iter()
        .flat_map(|name| {
            lower
                .match_indices(name.as_str())
                .map(|(at, found)| at..at + found.len())
        })
        .filter(|found| {
            let before = found.start.checked_sub(1).and_then(|at| bytes.get(at));
            let after = bytes.get(found.end);
            !before.copied().is_some_and(in_a_name) && !after.is_some_and(u8::is_ascii_alphanumeric)
        })
        .collect()
}

fn may_build_a_name(shown: &str, text: &str) -> Option<usize> {
    const ABOUT_FILES: [&str; 6] = [
        ".dockerignore",
        ".editorconfig",
        ".gitattributes",
        ".gitignore",
        ".npmignore",
        ".prettierignore",
    ];
    let name = shown.rsplit('/').next().unwrap_or(shown);
    if ABOUT_FILES.contains(&name) {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let joined = lower.match_indices(".png").map(|(at, _)| at).find(|at| {
        at.checked_sub(1)
            .and_then(|before| bytes.get(before))
            .is_some_and(|before| b"\"'`}*)+]%>".contains(before))
    });
    joined.or_else(|| {
        ["\"png\"", "'png'", "`png`"]
            .iter()
            .find_map(|word| lower.find(word))
    })
}

fn css_urls(css: &str) -> Vec<Range<usize>> {
    let css = without_comments(css);
    let lower = css.to_ascii_lowercase();
    let mut found = Vec::new();
    for (at, open) in lower.match_indices("url(") {
        let before = lower.get(..at).unwrap_or_default();
        let declared = before
            .rsplit([';', '{', '}'])
            .next()
            .and_then(|line| line.split_once(':'))
            .map(|(name, _)| name.trim());
        if declared.is_none_or(|name| matches!(name, "src" | "cursor") || name.starts_with("--")) {
            continue;
        }
        let start = at + open.len();
        let Some(rest) = css.get(start..).and_then(|rest| rest.split_once(')')) else {
            continue;
        };
        let (inside, after) = rest;
        let marks: &[char] = &['"', '\'', ' ', '\t', '\n', '\r'];
        let url = inside.trim_matches(marks);
        let typed = ["type(", "format("]
            .iter()
            .any(|word| after.trim_start().starts_with(word));
        if url.is_empty() || typed || url.contains(['$', '#', '{', '\\', '@']) {
            continue;
        }
        let from = start + inside.len() - inside.trim_start_matches(marks).len();
        found.push(from..from + url.len());
    }
    found
}

fn srcset_urls(srcset: &str) -> Vec<Range<usize>> {
    let mut from = 0;
    candidates(srcset)
        .into_iter()
        .filter_map(|url| {
            let at = from + srcset.get(from..)?.find(url)?;
            from = at + url.len();
            Some(at..from)
        })
        .collect()
}

fn tag_urls(tag: &Tag, text: &str) -> Vec<Range<usize>> {
    let fixed = |name: &str| tag.attr(name).and_then(|attr| attr.value.text());
    let name = stand_in(&tag.name)
        .filter(|name| *name == "img")
        .unwrap_or(&tag.name);
    let mut found = Vec::new();
    let whole = text.get(tag.span.clone()).unwrap_or_default();
    if ["{{", "{%", "{#", "<%", "<?"]
        .iter()
        .any(|mark| whole.contains(mark))
    {
        return found;
    }
    for attr in &tag.attrs {
        let (Value::Static(_), Some(span)) = (&attr.value, attr.value_span.clone()) else {
            continue;
        };
        let marks: &[char] = &['"', '\''];
        let Some(raw) = text.get(span.clone()) else {
            continue;
        };
        let inner = raw.trim_matches(marks);
        let start = span.start + raw.len() - raw.trim_start_matches(marks).len();
        if raw.starts_with('{') {
            continue;
        }
        let whole = || {
            let lead = inner.len() - inner.trim_start().len();
            std::iter::once(lead..lead + inner.trim().len()).collect::<Vec<_>>()
        };
        let urls = match (name, attr.name.to_ascii_lowercase().as_str()) {
            ("img", "src") | ("video", "poster") => whole(),
            ("img", "srcset") => srcset_urls(inner),
            ("source", "srcset") if tag.attr("type").is_none() => srcset_urls(inner),
            ("link", "href")
                if fixed("rel").is_some_and(|rel| rel.eq_ignore_ascii_case("preload"))
                    && fixed("as").is_some_and(|what| what.eq_ignore_ascii_case("image"))
                    && tag.attr("type").is_none()
                    && tag.attr("integrity").is_none() =>
            {
                whole()
            }
            (_, "style") => css_urls(inner),
            _ => Vec::new(),
        };
        found.extend(
            urls.into_iter()
                .map(|url| start + url.start..start + url.end),
        );
    }
    found
}

fn extension_of(url: &str, name: &str) -> Option<Range<usize>> {
    let clean = url.split(['?', '#']).next()?;
    let last = clean.rsplit('/').next()?;
    let decoded = percent_decode_str(last).decode_utf8().ok()?;
    let dot = clean.rfind('.')?;
    (decoded == name).then_some(dot + 1..clean.len())
}

fn token_around(text: &str, mention: &Range<usize>) -> Range<usize> {
    let ends = |c: char| c.is_whitespace() || "\"'`()[]<>=,;|{}".contains(c);
    let start = text
        .get(..mention.start)
        .and_then(|before| before.rfind(ends))
        .map_or(0, |at| {
            at + text
                .get(at..)
                .and_then(|rest| rest.chars().next())
                .map_or(1, char::len_utf8)
        });
    start..mention.end
}

pub(crate) fn showing<'a>(site: &Site, entry: &'a SitePage, seen: &Path) -> Vec<ElementRef<'a>> {
    let leads_there = |url| site.local(entry, url).is_some_and(|target| target == seen);
    entry
        .page
        .named("img")
        .filter(|image| {
            let sets = image.attr("srcset").map_or_default(candidates);
            image.attr("src").into_iter().chain(sets).any(leads_there)
        })
        .collect()
}

pub(crate) fn is_named_in(text: &str, name: &str) -> bool {
    !mentions(text, name).is_empty()
}

impl Pictures<'_> {
    fn heavy<'b>(
        &'b self,
        report: &'b Report,
        files: &[PathBuf],
        plan: &mut Plan,
    ) -> Vec<Heavy<'b>> {
        let mut found = Vec::new();
        for finding in &report.static_findings {
            let shown: &str = &finding.path;
            if finding.rule != RULE || !is_picture(Path::new(shown), &["jpeg", "jpg", "png"]) {
                continue;
            }
            match self.one(shown, files) {
                Ok(heavy) => found.push(heavy),
                Err(reason) => leave(plan, shown, &reason, None),
            }
        }
        found
    }

    fn one<'b>(&'b self, shown: &'b str, files: &[PathBuf]) -> Result<Heavy<'b>, String> {
        let seen = super::journal::below(self.root, shown);
        if is_picture(&seen, &["jpeg", "jpg"]) {
            return Err(LOSSY.to_owned());
        }
        let home = self
            .site
            .homes
            .iter()
            .filter(|home| seen.starts_with(&home.folder.dir))
            .max_by_key(|home| home.folder.dir.as_os_str().len())
            .ok_or("it is in no folder that rasp audits")?;
        let before = read_file(&seen)
            .ok()
            .flatten()
            .ok_or("rasp cannot read it")?;
        let old = match &home.nature {
            Nature::Itself(tracked) if tracked.contains(&seen) => seen.clone(),
            Nature::Built if self.only.is_some() => {
                return Err(
                    "it may be on pages that you did not choose, so audit every page".to_owned(),
                );
            }
            Nature::Built => {
                let same = |path: &&PathBuf| {
                    is_picture(path, &["png"])
                        && std::fs::metadata(path).is_ok_and(|about| {
                            usize::try_from(about.len()).is_ok_and(|size| size == before.len())
                        })
                        && read_file(path).is_ok_and(|found| found.as_ref() == Some(&before))
                };
                let mut twins = files.iter().filter(same);
                match (twins.next(), twins.next()) {
                    (Some(twin), None) => twin.clone(),
                    (None, _) => {
                        return Err("rasp did not find the file it is built from".to_owned());
                    }
                    _ => {
                        return Err(
                            "more than one file of the project holds this picture".to_owned()
                        );
                    }
                }
            }
            _ => return Err("the file is not in git".to_owned()),
        };
        if let Some(reason) = installed(&old, &home.folder.dir, self.site.vendored).or_else(|| {
            home.maker_of(&old)
                .map(|maker| format!("{maker}, so the fix belongs in its source"))
        }) {
            return Err(reason);
        }
        let name = old
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.contains(['&', '\'', '"', '\\', '<', '>']))
            .ok_or("its name has characters that are written in more than one way")?
            .to_owned();
        let is_a_link = std::fs::symlink_metadata(&old).is_ok_and(|about| about.is_symlink());
        if is_a_link || is_behind_a_link(&old, self.root) {
            return Err("it is behind a symbolic link".to_owned());
        }
        if std::fs::symlink_metadata(old.with_extension("webp")).is_ok() {
            return Err(
                "a WebP of the same name is already there, so point the page at it if it shows the same"
                    .to_owned(),
            );
        }
        Ok(Heavy {
            shown,
            seen,
            home,
            old,
            name,
            before,
        })
    }

    fn files(&self) -> Vec<PathBuf> {
        let built: Vec<&Path> = self
            .site
            .homes
            .iter()
            .filter(|home| home.nature == Nature::Built)
            .map(|home| home.folder.dir.as_path())
            .collect();
        crate::engine::walk_with(&[self.root.to_path_buf()], &[], true, false, true)
            .into_iter()
            .filter(|entry| !entry.is_dir)
            .map(|entry| entry.path)
            .filter(|path| !built.iter().any(|dir| path.starts_with(dir)))
            .filter(|path| {
                !path
                    .strip_prefix(self.root)
                    .is_ok_and(|inside| inside.starts_with(".git") || inside.starts_with(".rasp"))
            })
            .collect()
    }

    fn texts(&self, files: &[PathBuf]) -> Vec<Text> {
        let homes = self.site.homes.iter();
        let folders: Vec<&Path> = homes.map(|home| home.folder.dir.as_path()).collect();
        let projects = Projects::of(self.root, &folders, files);
        let pages: BTreeMap<&Path, usize> = self
            .site
            .pages
            .iter()
            .enumerate()
            .map(|(at, entry)| (entry.path.as_path(), at))
            .collect();
        let sources: BTreeMap<&Path, &SourceFile> = self
            .sources
            .files
            .iter()
            .filter(|file| !file.shared)
            .map(|file| (file.path.as_path(), file))
            .collect();
        let pinned = self.site.pinned();
        let read: Vec<(&PathBuf, Vec<u8>)> = files
            .par_iter()
            .filter(|path| !holds_no_text(path))
            .filter_map(|path| Some((path, rasp_write::read_disk(path).ok()?)))
            .filter(|(_, bytes)| {
                memchr::memmem::find(bytes, b"png").is_some()
                    || memchr::memmem::find(bytes, b"PNG").is_some()
            })
            .collect();
        read.into_iter()
            .map(|(path, bytes)| {
                let page = pages.get(path.as_path()).copied();
                let (text, whole) = match String::from_utf8(bytes) {
                    Ok(text) => (text, true),
                    Err(broken) => (
                        String::from_utf8_lossy(broken.as_bytes()).into_owned(),
                        false,
                    ),
                };
                let open = if whole {
                    self.open(
                        path,
                        &text,
                        page,
                        sources.get(path.as_path()).copied(),
                        (&projects, pinned.contains(path)),
                    )
                } else {
                    Vec::new()
                };
                Text {
                    shown: relative(path, self.root),
                    path: path.clone(),
                    content: text,
                    open,
                    page,
                }
            })
            .collect()
    }

    fn open(
        &self,
        path: &Path,
        text: &str,
        page: Option<usize>,
        source: Option<&SourceFile>,
        (projects, is_pinned): (&Projects, bool),
    ) -> Vec<Range<usize>> {
        let of_tags = |tags: &[Tag]| -> Vec<Range<usize>> {
            tags.iter().flat_map(|tag| tag_urls(tag, text)).collect()
        };
        let of_styles = || {
            if is_pinned {
                Vec::new()
            } else {
                css_urls(&only_styles(path, text))
            }
        };
        if let Some(index) = page {
            let Some(entry) = self.site.pages.get(index) else {
                return Vec::new();
            };
            let nature = self.site.home(index).map(|home| &home.nature);
            let Some(Nature::Itself(tracked)) = nature else {
                return Vec::new();
            };
            let chosen = self
                .only
                .is_none_or(|(pages, _)| pages.contains(&entry.page.display));
            if !entry.examined
                || !chosen
                || entry.page.source != text
                || is_closed(self.site, index, tracked).is_some()
            {
                return Vec::new();
            }
            let mut found = of_tags(&entry.page.tags);
            found.extend(of_styles());
            return found;
        }
        if let Some(source) = source.filter(|source| source.text == text) {
            let mut found = of_tags(&source.tags);
            if source.dialect != Dialect::Jsx && is_style_source(path) {
                found.extend(of_styles());
            }
            return found;
        }
        let home = self
            .site
            .homes
            .iter()
            .filter(|home| path.starts_with(&home.folder.dir))
            .max_by_key(|home| home.folder.dir.as_os_str().len());
        let is_ours = match home.map(|home| (home, &home.nature)) {
            Some((home, Nature::Itself(tracked))) => {
                tracked.contains(path)
                    && self.site.stylesheets.contains(path)
                    && self.only.is_none_or(|(_, sheets)| sheets.contains(path))
                    && home.maker_of(path).is_none()
                    && installed(path, &home.folder.dir, self.site.vendored).is_none()
            }
            Some(_) => false,
            None => projects.has(path) && self.only.is_none(),
        };
        let is_css = is_style_source(path) && Dialect::detect(&path.to_string_lossy()).is_none();
        if is_ours && is_css && !generated(text) {
            of_styles()
        } else {
            Vec::new()
        }
    }

    fn target(&self, file: &Text, home: &Home, url: &str) -> Option<PathBuf> {
        if let Some(entry) = file.page.and_then(|page| self.site.pages.get(page)) {
            return self.site.local(entry, url);
        }
        if url.trim().starts_with('/') {
            return local_target(&home.folder, &file.path, url);
        }
        let beside = Folder {
            dir: file.path.parent()?.to_path_buf(),
            mount: String::new(),
        };
        local_target(&beside, &file.path, url)
    }

    fn leads_to(&self, file: &Text, heavy: &Heavy<'_>, url: &str, files: &[PathBuf]) -> bool {
        if let Some(target) = self.target(file, heavy.home, url) {
            return target == heavy.old || target == heavy.seen;
        }
        if heavy.home.nature != Nature::Built || url.contains(':') || url.starts_with("//") {
            return false;
        }
        let clean = url.split(['?', '#']).next().unwrap_or_default();
        let clean = percent_decode_str(clean).decode_utf8_lossy();
        let inside: PathBuf = clean
            .split('/')
            .skip_while(|part| matches!(*part, "" | "." | ".." | "@" | "~" | "~@" | "$lib"))
            .collect();
        let is_only = files
            .iter()
            .filter(|path| path.file_name() == heavy.old.file_name())
            .count()
            == 1;
        is_only && (heavy.old.ends_with(&inside) || heavy.seen.ends_with(&inside))
    }

    fn uses(&self, heavy: &Heavy<'_>, texts: &[Text], files: &[PathBuf]) -> Use {
        let mut found = Use {
            edits: Vec::new(),
            named: None,
            built: None,
            pages: 0,
            risky: None,
        };
        for (index, file) in texts.iter().enumerate() {
            let place = |at: usize| Place {
                file: file.shown.clone(),
                line: LineIndex::new(&file.content).line_of(at) + 1,
            };
            let mut edits = Vec::new();
            let mut done: Vec<&Range<usize>> = Vec::new();
            for span in &file.open {
                let Some(url) = file.content.get(span.clone()) else {
                    continue;
                };
                if let Some(extension) = extension_of(url, &heavy.name)
                    && self.leads_to(file, heavy, url, files)
                {
                    done.push(span);
                    edits.push(Edit {
                        span: span.start + extension.start..span.start + extension.end,
                        text: "webp".to_owned(),
                    });
                }
            }
            if !edits.is_empty() {
                found.edits.push((index, edits));
            }
            if found.named.is_none() {
                let other = mentions(&file.content, &heavy.name)
                    .into_iter()
                    .find(|mention| {
                        !done
                            .iter()
                            .any(|span| span.start <= mention.start && mention.end <= span.end)
                            && file
                                .content
                                .get(token_around(&file.content, mention))
                                .and_then(|url| self.target(file, heavy.home, url))
                                .is_none_or(|target| heavy.is_at(&target))
                    });
                found.named = other.map(|mention| place(mention.start));
            }
            if found.built.is_none() {
                found.built = may_build_a_name(&file.shown, &file.content).map(place);
            }
        }
        for entry in &self.site.pages {
            let images = showing(self.site, entry, &heavy.seen);
            found.pages += usize::from(!images.is_empty());
            found.risky = found.risky.or_else(|| {
                images
                    .iter()
                    .find_map(|image| shown_by_scripts(entry, image))
            });
        }
        found
    }

    pub(crate) fn lighten(&self, report: &Report, plan: &mut Plan) {
        let is_heavy = |found: &crate::diagnostic::Diagnostic| {
            found.rule == RULE
                && is_picture(Path::new(found.path.as_str()), &["jpeg", "jpg", "png"])
        };
        if !report.static_findings.iter().any(is_heavy) {
            return;
        }
        let files = self.files();
        let heavy = self.heavy(report, &files, plan);
        if heavy.is_empty() {
            return;
        }
        let texts = self.texts(&files);
        let mut shown = Vec::new();
        for heavy in heavy {
            let found = self.uses(&heavy, &texts, &files);
            if found.edits.is_empty() {
                leave(plan, heavy.shown, UNUSED, found.named);
            } else if let Some(risky) = found.risky.filter(|_| !self.allow_unsafe) {
                leave(plan, heavy.shown, &needs_unsafe(risky), None);
            } else {
                shown.push((heavy, found));
            }
        }
        let made: Vec<Result<Made, &'static str>> = shown
            .par_iter()
            .map(|(heavy, _)| as_webp(&heavy.before))
            .collect();
        for ((heavy, mut found), made) in shown.into_iter().zip(made) {
            match made {
                Ok(made) if !made.is_drawn_the_same && !self.allow_unsafe => {
                    leave(plan, heavy.shown, &needs_unsafe(FAINT), None);
                }
                Ok(made) => {
                    if !made.is_drawn_the_same {
                        found.risky = found.risky.or(Some(FAINT));
                    }
                    self.add(plan, heavy, found, made.bytes, &texts);
                }
                Err(reason) => leave(plan, heavy.shown, reason, None),
            }
        }
    }

    fn add(&self, plan: &mut Plan, heavy: Heavy<'_>, found: Use, made: Vec<u8>, texts: &[Text]) {
        let old_name = relative(&heavy.old, self.root);
        let stays = found
            .named
            .map(|place| format!("{}:{} names it", place.file, place.line))
            .or_else(|| {
                found
                    .built
                    .map(|place| format!("{}:{} may put its name together", place.file, place.line))
            })
            .or_else(|| {
                (!is_committed(self.root, &old_name)).then(|| "git has no copy of it".to_owned())
            });
        let new = heavy.old.with_extension("webp");
        let mut edits = found
            .edits
            .into_iter()
            .filter_map(|(at, edits)| Some((texts.get(at)?, edits)));
        let Some((first, own)) = edits.next() else {
            return;
        };
        let line = own.first().map_or(1, |edit| {
            LineIndex::new(&first.content).line_of(edit.span.start) + 1
        });
        let mut more = Vec::new();
        _ = plan
            .texts
            .entry(first.path.clone())
            .or_insert_with(|| first.content.clone());
        for (file, edits) in edits {
            _ = plan
                .texts
                .entry(file.path.clone())
                .or_insert_with(|| file.content.clone());
            more.push((file.path.clone(), edits));
        }
        let mut texts: Vec<PathBuf> = more.iter().map(|(path, _)| path.clone()).collect();
        texts.push(first.path.clone());
        let size = |bytes: &[u8]| human_bytes(u64::try_from(bytes.len()).unwrap_or(u64::MAX));
        plan.fixes.push(Planned {
            fix: Fix {
                rule: RULE,
                kind: if found.risky.is_some() {
                    Kind::Unsafe
                } else {
                    Kind::Safe
                },
                file: first.shown.clone(),
                line,
                message: format!(
                    "save {old_name} as WebP with the same pixels, {} instead of {}, and {}",
                    size(&made),
                    size(&heavy.before),
                    stays.as_ref().map_or_else(
                        || "delete the PNG".to_owned(),
                        |why| format!("keep the PNG, because {why}"),
                    ),
                ),
                pages: found.pages,
            },
            path: first.path.clone(),
            edits: own,
            covers: BTreeSet::new(),
            cure: Cure::Picture,
            group: false,
            why: found.risky.unwrap_or_default(),
            swap: Some(Box::new(Swap {
                shown: heavy.shown.to_owned(),
                new,
                made,
                old: heavy.old,
                before: heavy.before,
                goes: stays.is_none(),
                more,
                texts,
            })),
        });
    }
}

pub(crate) fn leave(plan: &mut Plan, shown: &str, reason: &str, named: Option<Place>) {
    let own = Place {
        file: shown.to_owned(),
        line: 1,
    };
    plan.kept.push(Kept {
        fix: RULE,
        page: None,
        about: None,
        reason: reason.to_owned(),
        places: std::iter::once(own).chain(named).collect(),
    });
}

#[cfg(test)]
mod tests {
    use super::{css_urls, extension_of, may_build_a_name, mentions, srcset_urls, tag_urls};
    use crate::audit::fix::tags::{Dialect, scan};

    fn cut<'a>(text: &'a str, spans: &[std::ops::Range<usize>]) -> Vec<&'a str> {
        spans
            .iter()
            .map(|span| text.get(span.clone()).unwrap())
            .collect()
    }

    #[test]
    fn a_name_is_found_as_it_may_be_written() {
        for (text, count) in [
            ("src=\"img/a b.png\"", 1),
            ("src=\"img/a%20b.png?v=2\"", 1),
            ("src=\"img/maa b.png\"", 0),
            ("src=\"img/a b.pngx\"", 0),
            ("It shows a b.png.", 1),
            ("src=\"IMG/A B.PNG\"", 1),
        ] {
            assert_eq!(mentions(text, "a b.png").len(), count, "{text}");
        }
        assert_eq!(extension_of("img/a%20b.png?v=2", "a b.png"), Some(10..13));
        assert_eq!(extension_of("img/b.png", "a b.png"), None);
    }

    #[test]
    fn a_name_that_a_program_puts_together_is_seen() {
        for text in [
            "`/img/${name}.png`",
            "'/img/' + name + '.png'",
            "{{ name }}.png",
            "glob('img/*.png')",
            "path(name, 'png')",
        ] {
            assert!(may_build_a_name("a.js", text).is_some(), "{text}");
        }
        for text in ["/img/a.png", "see a.png and b.PNG", "image/png"] {
            assert!(may_build_a_name("a.js", text).is_none(), "{text}");
        }
        assert!(may_build_a_name(".gitattributes", "*.png binary").is_none());
    }

    #[test]
    fn only_addresses_that_show_a_picture_are_open() {
        let css = ".a{background:#fff url( 'a.png' ) no-repeat}/* .b{background:url(b.png)} */.c{cursor:url(c.png),auto}.d{background:image-set(url(d.png) type(\"image/png\"))}.e{--x:url(e.png)}";
        assert_eq!(cut(css, &css_urls(css)), ["a.png"]);
        let set = "a.png 1x, sub/a.png 2x";
        assert_eq!(cut(set, &srcset_urls(set)), ["a.png", "sub/a.png"]);
        let page = "<a href=\"a.png\"><img src=\" b.png \" srcset=\"c.png 2x\" data-src=\"d.png\"></a><source type=\"image/png\" srcset=\"e.png\"><source srcset=f.png><meta content=\"g.png\"><p style=\"background:url(h.png)\"><img src=\"{{ i }}.png\"><link rel=preload as=image href=j.png><link rel=icon href=k.png>";
        let found: Vec<_> = scan(page, Dialect::Html)
            .iter()
            .flat_map(|tag| tag_urls(tag, page))
            .collect();
        assert_eq!(
            cut(page, &found),
            ["b.png", "c.png", "f.png", "h.png", "j.png"]
        );
    }
}

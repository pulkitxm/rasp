use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::OnceLock;

use rayon::prelude::*;
use regex::Regex;
use scraper::ElementRef;
use serde::Serialize;

use super::page::{Page, attributes};
use super::tags::{self, Attr, Dialect, Tag, Text, Value};
use crate::diagnostic::LineIndex;
use crate::fmt::depth::{Syntax, is_too_deep};

pub(crate) const SIZE_LIMIT: u64 = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub(crate) struct Place {
    pub(crate) file: String,
    pub(crate) line: usize,
}

#[derive(Debug)]
pub(crate) struct SourceFile {
    pub(crate) path: PathBuf,
    pub(crate) display: String,
    pub(crate) text: String,
    bare: Option<String>,
    pub(crate) dialect: Dialect,
    pub(crate) tags: Vec<Tag>,
    pub(crate) shared: bool,
    written_as_markdown: BTreeSet<usize>,
    lines: LineIndex,
}

#[derive(Debug)]
struct Unread {
    display: String,
    closed: Option<&'static str>,
    script: bool,
    text: String,
}

#[derive(Debug, Default)]
pub(crate) struct Sources {
    pub(crate) files: Vec<SourceFile>,
    unread: Vec<Unread>,
    by_name: HashMap<String, Shelf>,
    guesses: Cell<usize>,
    strangers: OnceCell<HashMap<String, Shelf>>,
    homes: OnceCell<HashMap<usize, HashMap<String, Shelf>>>,
    talkers: RefCell<HashMap<String, Rc<Talkers>>>,
    located: RefCell<HashMap<(Wanted, Vec<String>), Located>>,
    signs: RefCell<HashMap<usize, Rc<Signs>>>,
}

#[derive(Debug, Default)]
struct Signs {
    must: Vec<usize>,
    keyed: Vec<(String, usize)>,
    loose: Vec<usize>,
}

impl Signs {
    fn of(source: &SourceFile) -> Self {
        let head = source.tags.iter().position(|tag| tag.name == "head");
        let bundled = |tag: &Tag| {
            tag.attrs
                .iter()
                .find(|attr| attr.name == "rel")
                .and_then(|attr| attr.value.text())
                .is_some_and(|rel| {
                    rel.contains("stylesheet") || rel.contains("preload") || rel.contains("icon")
                })
        };
        let certain = |tag: &Tag| {
            matches!(tag.name.as_str(), "meta" | "link")
                && !bundled(tag)
                && !tag.attrs.is_empty()
                && tag.attrs.iter().all(|attr| attr.value != Value::Dynamic)
        };
        let mut found = Self::default();
        for (index, tag) in source.tags.iter().enumerate() {
            if head.is_some() && tag.parent == head && certain(tag) {
                found.must.push(index);
            }
            match key_of(tag) {
                Some(key) => found.keyed.push((key, index)),
                None => found.loose.push(index),
            }
        }
        found
    }
}

#[derive(Debug, Default)]
pub(crate) struct Elements {
    all: Vec<Wanted>,
    by_name: HashMap<String, Vec<usize>>,
    by_key: HashMap<String, Vec<usize>>,
}

impl Elements {
    pub(crate) fn of(page: &Page) -> Self {
        let mut found = Self::default();
        for element in page.elements() {
            let wanted = Wanted::of(&element);
            let index = found.all.len();
            for key in wanted.keys() {
                found.by_key.entry(key).or_default().push(index);
            }
            found
                .by_name
                .entry(wanted.name.clone())
                .or_default()
                .push(index);
            found.all.push(wanted);
        }
        found
    }

    fn at<'a>(&'a self, places: Option<&'a Vec<usize>>) -> impl Iterator<Item = &'a Wanted> {
        places
            .into_iter()
            .flatten()
            .filter_map(|index| self.all.get(*index))
    }

    fn named(&self, name: &str) -> impl Iterator<Item = &Wanted> {
        self.at(self.by_name.get(name))
    }

    fn keyed<'a>(&'a self, name: &'a str, key: &str) -> impl Iterator<Item = &'a Wanted> {
        self.at(self.by_key.get(key))
            .filter(move |wanted| wanted.name == name)
    }
}

#[derive(Debug, Default)]
struct Talkers {
    files: Vec<usize>,
    unread: Vec<usize>,
}

#[derive(Debug, Default)]
struct Shelf {
    all: Vec<(usize, usize)>,
    loose: Vec<(usize, usize)>,
    keyed: HashMap<String, Vec<(usize, usize)>>,
}

impl Shelf {
    fn put(&mut self, at: (usize, usize), tag: &Tag) {
        self.all.push(at);
        match key_of(tag) {
            Some(key) => self.keyed.entry(key).or_default().push(at),
            None => self.loose.push(at),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Located {
    One(usize, usize),
    Many(Vec<Place>),
    Nowhere(Vec<Place>),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Wanted {
    pub(crate) name: String,
    pub(crate) attrs: Vec<(String, String)>,
    pub(crate) text: String,
}

pub(crate) fn generated(text: &str) -> bool {
    let head = text
        .chars()
        .take(600)
        .collect::<String>()
        .to_ascii_lowercase();
    let head: String = head
        .split('<')
        .enumerate()
        .filter(|(at, part)| *at == 0 || !(part.starts_with("meta") || part.starts_with("title")))
        .map(|(_, part)| part)
        .collect::<Vec<_>>()
        .join("<");
    [
        "@generated",
        "do not edit",
        "do not modify",
        "autogenerated",
        "auto-generated",
        "automatically generated",
        "generated by",
    ]
    .iter()
    .any(|mark| head.contains(mark))
}

fn about_the_project(rel: &str) -> bool {
    let lower = rel.to_ascii_lowercase();
    let name = lower.rsplit('/').next().unwrap_or_default();
    let stem = name.split('.').next().unwrap_or_default();
    matches!(
        stem,
        "readme"
            | "changelog"
            | "changes"
            | "history"
            | "contributing"
            | "security"
            | "license"
            | "code_of_conduct"
    )
}

pub(super) fn only_for_tests(rel: &str) -> bool {
    let lower = rel.to_ascii_lowercase();
    let name = lower.rsplit('/').next().unwrap_or_default();
    [
        ".test.",
        ".spec.",
        ".stories.",
        ".story.",
        ".min.",
        ".bundle.",
    ]
    .iter()
    .any(|part| name.contains(part))
        || lower.split('/').any(|part| {
            matches!(
                part,
                "__tests__" | "__mocks__" | "__fixtures__" | "fixtures" | "test" | "tests" | "e2e"
            )
        })
}

fn markdown_tags(text: &str, tags: &mut Vec<Tag>) -> BTreeSet<usize> {
    static LINK: OnceLock<Option<Regex>> = OnceLock::new();
    let mut written = BTreeSet::new();
    let pattern = LINK.get_or_init(|| {
        Regex::new(r#"(!?)\[([^\[\]\n]*)\]\(\s*<?([^\s()<>]+)>?(?:\s+["'][^"'\n]*["'])?\s*\)"#).ok()
    });
    let Some(pattern) = pattern else {
        return written;
    };
    let start = tags::front_matter_end(text);
    for found in pattern.captures_iter(text) {
        let (Some(whole), Some(label), Some(url)) = (found.get(0), found.get(2), found.get(3))
        else {
            continue;
        };
        if whole.start() < start {
            continue;
        }
        let image = found.get(1).is_some_and(|mark| !mark.is_empty());
        let attr = |name: &str, span: std::ops::Range<usize>, value: &str| Attr {
            name: name.to_owned(),
            name_span: span.clone(),
            value: Value::Static(value.to_owned()),
            value_span: Some(span.clone()),
            span,
        };
        let mut words = Text::default();
        let attrs = if image {
            vec![
                attr("src", url.range(), url.as_str()),
                attr("alt", label.range(), label.as_str()),
            ]
        } else {
            if label
                .as_str()
                .contains(['*', '_', '`', '<', '\\', '&', '!'])
            {
                words.dynamic = true;
            } else {
                words.push(label.as_str());
            }
            vec![attr("href", url.range(), url.as_str())]
        };
        _ = written.insert(tags.len());
        tags.push(Tag {
            name: if image { "img" } else { "a" }.to_owned(),
            span: whole.range(),
            name_end: whole.start(),
            attrs,
            open_ended: true,
            conditional: false,
            text: words,
            parent: None,
            close: None,
        });
    }
    written
}

#[cfg(feature = "js")]
pub(crate) fn jsx_tags(path: &str, text: &str) -> Vec<Tag> {
    super::jsx::scan(path, text)
}

#[cfg(feature = "js")]
fn without_comments(path: &str, text: &str) -> Option<String> {
    super::jsx::without_comments(path, text)
}

#[cfg(not(feature = "js"))]
const fn without_comments(_: &str, _: &str) -> Option<String> {
    None
}

#[cfg(feature = "js")]
fn parses(path: &str, text: &str) -> bool {
    super::jsx::with_program(path, text, |_| ()).is_some()
}

#[cfg(not(feature = "js"))]
const fn parses(_: &str, _: &str) -> bool {
    false
}

#[cfg(not(feature = "js"))]
pub(crate) const fn jsx_tags(_: &str, _: &str) -> Vec<Tag> {
    Vec::new()
}

fn bare_front_matter(text: &str) -> Option<String> {
    let front = text.get(..tags::front_matter_end(text))?;
    let from = front.find("---")? + 3;
    let to = front.rfind("---").filter(|to| *to >= from)?;
    let code = without_comments("front.ts", front.get(from..to)?)?;
    Some(format!("{}{code}{}", front.get(..from)?, front.get(to..)?))
}

impl SourceFile {
    pub(crate) fn new(path: PathBuf, display: String, text: String, dialect: Dialect) -> Self {
        let mut tags = if dialect == Dialect::Jsx {
            jsx_tags(&display, &text)
        } else {
            tags::scan(&text, dialect)
        };
        let written_as_markdown = if dialect == Dialect::Markdown {
            markdown_tags(&text, &mut tags)
        } else {
            BTreeSet::new()
        };
        let bare = match dialect {
            Dialect::Jsx if !tags.is_empty() => without_comments(&display, &text),
            Dialect::Astro => bare_front_matter(&text),
            _ => None,
        };
        Self {
            bare,
            lines: LineIndex::new(&text),
            path,
            display,
            text,
            dialect,
            tags,
            shared: false,
            written_as_markdown,
        }
    }

    fn is_plain_page(&self) -> bool {
        const FILLED_IN: [&str; 7] = ["{{", "{%", "{#", "<%", "<?", "${", "%sveltekit"];
        self.is_whole_page()
            && !FILLED_IN.iter().any(|mark| self.text.contains(mark))
            && !self.text.starts_with("---")
    }

    pub(crate) fn is_whole_page(&self) -> bool {
        matches!(self.dialect, Dialect::Html | Dialect::Template) && self.text.contains("<html")
    }

    fn script(&self) -> &str {
        let bare = self.bare.as_deref();
        if self.dialect == Dialect::Astro {
            let end = tags::front_matter_end(&self.text);
            return bare.unwrap_or_else(|| self.text.get(..end).unwrap_or_default());
        }
        bare.unwrap_or(&self.text)
    }

    pub(crate) fn place(&self, tag: usize) -> Place {
        Place {
            file: self.display.clone(),
            line: self
                .tags
                .get(tag)
                .map_or(1, |tag| self.lines.line_of(tag.span.start) + 1),
        }
    }

    pub(crate) fn takes_attributes(&self, tag: usize) -> bool {
        !self.written_as_markdown.contains(&tag)
    }

    fn read(root: &Path, path: &Path) -> Option<Self> {
        let display = crate::audit::discover::relative(path, root);
        let dialect = Dialect::detect(&display)?;
        if only_for_tests(&display)
            || about_the_project(&display)
            || std::fs::metadata(path).ok()?.len() > SIZE_LIMIT
        {
            return None;
        }
        let text = String::from_utf8(std::fs::read(path).ok()?).ok()?;
        if !text.contains(['<', '[']) || generated(&text) || has_other_template(&display, &text) {
            return None;
        }
        Some(Self::new(path.to_path_buf(), display, text, dialect)).filter(|f| !f.tags.is_empty())
    }
}

fn stand_in(component: &str) -> Option<&'static str> {
    Some(match component.rsplit(['.', '-']).next()? {
        "Image" | "Img" | "NextImage" | "NuxtImg" | "Picture" | "StaticImage" | "GatsbyImage"
        | "img" => "img",
        "Link" | "NavLink" | "RouterLink" | "NuxtLink" | "Anchor" | "link" => "a",
        "Button" | "IconButton" => "button",
        "Html" => "html",
        "Head" => "head",
        "Script" => "script",
        "Input" | "TextField" => "input",
        "Iframe" => "iframe",
        _ => return None,
    })
}

pub(crate) fn installed(path: &Path, folder: &Path, vendored: bool) -> Option<String> {
    let is_package = |dir: &Path| {
        dir.file_name()
            .is_some_and(|name| name == "node_modules" || name == "bower_components")
    };
    path.ancestors()
        .skip(1)
        .take_while(|dir| *dir != folder && dir.starts_with(folder))
        .find(|dir| is_package(dir) || (!vendored && crate::engine::is_vendored(dir)))
        .map(|dir| {
            let place = crate::audit::discover::relative(dir, folder);
            if is_package(dir) {
                format!("it is a copy of someone else's code in {place}")
            } else {
                format!("{place} is a name for someone else's code; if it is yours, set vendored = true under [files] in rasp.toml")
            }
        })
}

pub(crate) struct Projects {
    root: PathBuf,
    foreign: BTreeSet<PathBuf>,
    shared: BTreeSet<PathBuf>,
}

impl Projects {
    pub(crate) fn of(root: &Path, folders: &[&Path], paths: &[PathBuf]) -> Self {
        let mut packages: BTreeMap<&Path, (String, BTreeSet<String>)> = BTreeMap::new();
        let mut foreign: BTreeSet<PathBuf> = paths
            .iter()
            .flat_map(|path| {
                path.ancestors()
                    .skip(1)
                    .take_while(|dir| dir.starts_with(root))
            })
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter(|dir| *dir != root && dir.join(".git").exists())
            .map(Path::to_path_buf)
            .collect();
        for path in paths {
            if path.file_name().is_some_and(|name| name == "package.json")
                && let Some(dir) = path.parent()
            {
                drop(packages.insert(dir, package(path)));
            }
        }
        let own = |dir: &Path| folders.iter().any(|folder| folder.starts_with(dir));
        packages.retain(|dir, _| own(dir) || !is_only_a_setting(&dir.join("package.json")));
        if !packages.keys().any(|dir| own(dir)) {
            return Self {
                root: root.to_path_buf(),
                foreign,
                shared: BTreeSet::new(),
            };
        }
        let mut used: BTreeSet<&Path> = packages.keys().copied().filter(|dir| own(dir)).collect();
        loop {
            let wanted: BTreeSet<&String> = used
                .iter()
                .filter_map(|dir| packages.get(dir))
                .flat_map(|(_, needs)| needs)
                .collect();
            let more: Vec<&Path> = packages
                .iter()
                .filter(|(dir, (name, _))| !used.contains(*dir) && wanted.contains(name))
                .map(|(dir, _)| *dir)
                .collect();
            if more.is_empty() {
                break;
            }
            used.extend(more);
        }
        let needed = |by: &BTreeSet<&Path>| -> BTreeSet<&Path> {
            let wanted: BTreeSet<&String> = by
                .iter()
                .filter_map(|dir| packages.get(dir))
                .flat_map(|(_, needs)| needs)
                .collect();
            packages
                .iter()
                .filter(|(dir, (name, _))| {
                    used.contains(*dir) && !own(dir) && wanted.contains(name)
                })
                .map(|(dir, _)| *dir)
                .collect()
        };
        let strangers = packages
            .keys()
            .copied()
            .filter(|dir| !used.contains(dir))
            .collect();
        let mut shared = needed(&strangers);
        loop {
            let known = shared.len();
            shared.extend(needed(&shared));
            if shared.len() == known {
                break;
            }
        }
        let shared = shared.into_iter().map(Path::to_path_buf).collect();
        foreign.extend(
            packages
                .keys()
                .filter(|dir| !used.contains(*dir))
                .map(|dir| dir.to_path_buf()),
        );
        Self {
            root: root.to_path_buf(),
            foreign,
            shared,
        }
    }

    fn shares(&self, path: &Path) -> bool {
        path.ancestors().any(|dir| self.shared.contains(dir))
    }

    pub(crate) fn has(&self, path: &Path) -> bool {
        !path
            .ancestors()
            .skip(1)
            .take_while(|dir| dir.starts_with(&self.root))
            .any(|dir| self.foreign.contains(dir))
    }
}

fn is_only_a_setting(path: &Path) -> bool {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .is_some_and(|json| {
            [
                "name",
                "dependencies",
                "devDependencies",
                "peerDependencies",
                "scripts",
            ]
            .iter()
            .all(|key| json.get(key).is_none())
        })
}

fn package(path: &Path) -> (String, BTreeSet<String>) {
    let json: serde_json::Value = std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    let name = json
        .get("name")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let needs = ["dependencies", "devDependencies", "peerDependencies"]
        .iter()
        .filter_map(|key| json.get(key)?.as_object())
        .flat_map(|needs| needs.keys().cloned())
        .collect();
    (name, needs)
}

fn has_other_template(display: &str, text: &str) -> bool {
    Path::new(display)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("vue"))
        && text.split("<template").skip(1).any(|rest| {
            let tag = rest.split('>').next().unwrap_or_default();
            tag.contains("lang=") && !tag.contains("lang=\"html\"")
        })
}

fn is_other_template(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        [
            "adoc", "cshtml", "eex", "haml", "heex", "jade", "jsp", "leex", "marko", "org", "php",
            "phtml", "pug", "razor", "rst", "slim", "tmpl", "tpl",
        ]
        .iter()
        .any(|known| extension.eq_ignore_ascii_case(known))
    })
}

pub(crate) fn may_hold_text(rel: &str) -> bool {
    const MANIFESTS: [&str; 12] = [
        "Cargo.toml",
        "bower.json",
        "composer.json",
        "deno.json",
        "firebase.json",
        "manifest.json",
        "netlify.toml",
        "package-lock.json",
        "package.json",
        "pyproject.toml",
        "rasp.toml",
        "vercel.json",
    ];
    const NO_TEXT: [&str; 26] = [
        "avif", "bmp", "eot", "exe", "gif", "gz", "ico", "jpeg", "jpg", "lock", "log", "map",
        "mov", "mp3", "mp4", "otf", "pdf", "png", "svg", "tar", "tif", "ttf", "wasm", "webp",
        "woff", "woff2",
    ];
    let no_text = Path::new(rel).extension().is_some_and(|extension| {
        NO_TEXT
            .iter()
            .any(|known| extension.eq_ignore_ascii_case(known))
    });
    let manifest = rel
        .rsplit('/')
        .next()
        .is_some_and(|name| MANIFESTS.contains(&name));
    let about = rel
        .rsplit('/')
        .next()
        .is_some_and(|name| name.starts_with("llms") || name == "robots.txt");
    !manifest && !about && !no_text && !only_for_tests(rel) && !about_the_project(rel)
}

fn does_not_parse(path: &str, text: &str) -> Option<&'static str> {
    if cfg!(not(feature = "js")) {
        return Some("this build of rasp does not read scripts");
    }
    (!parses(path, text)).then_some("rasp cannot parse it")
}

impl Unread {
    fn read(root: &Path, path: &Path) -> Option<Self> {
        let display = crate::audit::discover::relative(path, root);
        let dialect = Dialect::detect(&display);
        let script = dialect == Some(Dialect::Jsx);
        let other = is_other_template(path);
        if (dialect.is_none() && !other) || only_for_tests(&display) || about_the_project(&display)
        {
            return None;
        }
        let large = std::fs::metadata(path).ok()?.len() > SIZE_LIMIT;
        let bytes = std::fs::read(path).ok()?;
        let broken = std::str::from_utf8(&bytes).is_err();
        let text = crate::audit::markup::decoded(&bytes);
        let closed = if other || has_other_template(&display, &text) {
            Some("rasp does not read templates of this kind")
        } else if broken {
            Some("it is not UTF-8")
        } else if large {
            Some("it is larger than 1 MB")
        } else if generated(&text) {
            Some("it says that it is generated")
        } else if script
            && is_too_deep(
                &text,
                Syntax::Script { jsx: true },
                crate::nesting::fmt_levels(),
            )
        {
            Some("it is nested too deeply")
        } else if script && text.contains("</") {
            does_not_parse(&display, &text)
        } else {
            None
        };
        let text = if script && closed.is_none() && text.contains("</") {
            without_comments(&display, &text).unwrap_or(text)
        } else {
            text
        };
        let speaks = if script {
            text.contains("</")
        } else {
            closed.is_some()
        };
        speaks.then_some(Self {
            display,
            closed,
            script,
            text,
        })
    }
}

fn speaks_of(text: &str, wanted: &Wanted) -> bool {
    if !wanted.text.is_empty() {
        return wanted
            .text
            .split_whitespace()
            .take(12)
            .all(|word| text.contains(word));
    }
    let file = |url: &str| {
        url.split(['?', '#'])
            .next()
            .unwrap_or_default()
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .to_owned()
    };
    let mut own = ["id", "src", "href"]
        .iter()
        .filter_map(|name| wanted.attr(name))
        .map(file)
        .filter(|value| !value.is_empty())
        .peekable();
    if own.peek().is_some() {
        return own.any(|value| text.contains(&value));
    }
    wanted.attr("class").map_or_else(
        || text.contains(&wanted.name),
        |classes| classes.split_whitespace().all(|class| text.contains(class)),
    )
}

fn hidden_themes(root: &Path, paths: &[PathBuf]) -> Vec<PathBuf> {
    const MADE: [&str; 5] = [".cache", ".temp", "cache", "dist", "temp"];
    let parents: BTreeSet<&Path> = paths
        .iter()
        .flat_map(|path| path.ancestors().skip(1))
        .filter(|dir| dir.starts_with(root))
        .collect();
    let themes: Vec<PathBuf> = parents
        .iter()
        .flat_map(|dir| [".vitepress", ".vuepress"].map(|name| dir.join(name)))
        .filter(|dir| dir.is_dir())
        .collect();
    crate::engine::walk(&themes, false)
        .into_iter()
        .filter(|entry| !entry.is_dir)
        .map(|entry| entry.path)
        .filter(|path| {
            !themes
                .iter()
                .filter_map(|theme| path.strip_prefix(theme).ok()?.iter().next())
                .any(|first| MADE.iter().any(|made| first == *made))
        })
        .collect()
}

fn shelves<'a>(files: impl Iterator<Item = (usize, &'a SourceFile)>) -> HashMap<String, Shelf> {
    let mut by_name: HashMap<String, Shelf> = HashMap::new();
    for (at, file) in files {
        for (index, tag) in file.tags.iter().enumerate() {
            by_name
                .entry(tag.name.clone())
                .or_default()
                .put((at, index), tag);
            if let Some(name) = stand_in(&tag.name).filter(|name| *name != tag.name) {
                by_name
                    .entry(format!("~{name}"))
                    .or_default()
                    .put((at, index), tag);
            }
        }
    }
    by_name
}

impl Sources {
    pub(crate) fn load(root: &Path, folders: &[&Path]) -> Self {
        let mut paths: Vec<PathBuf> = crate::engine::walk(&[root.to_path_buf()], false)
            .into_iter()
            .filter(|entry| !entry.is_dir)
            .map(|entry| entry.path)
            .filter(|path| !folders.iter().any(|dir| path.starts_with(dir)))
            .collect();
        paths.extend(
            hidden_themes(root, &paths)
                .into_iter()
                .filter(|path| !folders.iter().any(|dir| path.starts_with(dir))),
        );
        paths.sort();
        paths.dedup();
        let projects = Projects::of(root, folders, &paths);
        paths.retain(|path| projects.has(path));
        let mut sources = Self::of(
            paths
                .par_iter()
                .filter_map(|path| {
                    let mut file = SourceFile::read(root, path)?;
                    file.shared = projects.shares(path);
                    Some(file)
                })
                .collect(),
        );
        let known: BTreeSet<&Path> = sources
            .files
            .iter()
            .map(|file| file.path.as_path())
            .collect();
        sources.unread = paths
            .par_iter()
            .filter(|path| !known.contains(path.as_path()))
            .filter_map(|path| Unread::read(root, path))
            .collect();
        sources
    }

    pub(crate) fn of(files: Vec<SourceFile>) -> Self {
        let by_name = shelves(files.iter().enumerate());
        Self {
            files,
            by_name,
            ..Self::default()
        }
    }

    pub(crate) fn get(&self, file: usize, tag: usize) -> Option<(&SourceFile, &Tag)> {
        let file = self.files.get(file)?;
        Some((file, file.tags.get(tag)?))
    }

    fn all(&self, name: &str) -> impl Iterator<Item = (usize, usize, &Tag)> {
        self.by_name
            .get(name)
            .into_iter()
            .flat_map(|shelf| &shelf.all)
            .filter_map(|(file, tag)| Some((*file, *tag, self.get(*file, *tag)?.1)))
    }

    pub(crate) fn settle(&self, homes: &HashSet<usize>) {
        let files = || self.files.iter().enumerate();
        let own = files()
            .filter(|(at, _)| homes.contains(at))
            .map(|(at, file)| (at, shelves(std::iter::once((at, file)))))
            .collect();
        drop(self.homes.set(own));
        let strangers = if homes.is_empty() {
            HashMap::new()
        } else {
            shelves(files().filter(|(at, _)| !homes.contains(at)))
        };
        drop(self.strangers.set(strangers));
    }

    pub(crate) fn has_a_rival(&self, wanted: &Wanted, ignoring: &[&str], copied: bool) -> bool {
        let Some(strangers) = self.strangers.get() else {
            return true;
        };
        let fits = |name: &str| {
            self.among(strangers, name, wanted, ignoring)
                .iter()
                .filter(|(file, _, _)| {
                    !copied
                        || self
                            .files
                            .get(*file)
                            .is_none_or(|file| !file.is_plain_page())
                })
                .any(|(_, _, tag)| evidence(tag, wanted, ignoring).is_some())
        };
        fits(&wanted.name)
            || fits(&format!("~{}", wanted.name))
            || (!SINGLE.contains(&wanted.name.as_str()) && !self.speakers(wanted).is_empty())
            || self.closed_to(wanted).is_some()
    }

    fn candidates(
        &self,
        name: &str,
        wanted: &Wanted,
        ignoring: &[&str],
    ) -> Vec<(usize, usize, &Tag)> {
        self.among(&self.by_name, name, wanted, ignoring)
    }

    fn among(
        &self,
        shelves: &HashMap<String, Shelf>,
        name: &str,
        wanted: &Wanted,
        ignoring: &[&str],
    ) -> Vec<(usize, usize, &Tag)> {
        let Some(tags) = shelves.get(name) else {
            return Vec::new();
        };
        let mut found = if keys_apply(ignoring) {
            let mut found = tags.loose.clone();
            for key in wanted.keys() {
                found.extend(tags.keyed.get(&key).into_iter().flatten());
            }
            found
        } else {
            tags.all.clone()
        };
        found.sort_unstable();
        found.dedup();
        found
            .into_iter()
            .filter_map(|(file, tag)| Some((file, tag, self.get(file, tag)?.1)))
            .collect()
    }

    fn talkers(&self, name: &str) -> Rc<Talkers> {
        if let Some(known) = self.talkers.borrow().get(name) {
            return Rc::clone(known);
        }
        let open = format!("<{name}");
        let opened = |text: &str| {
            text.split(&open)
                .skip(1)
                .filter(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '-'))
                .count()
        };
        let hidden_in_script = |file: &SourceFile| match file.dialect {
            Dialect::Jsx => {
                opened(file.script()) > file.tags.iter().filter(|tag| tag.name == name).count()
            }
            Dialect::Astro => opened(file.script()) > 0,
            _ => false,
        };
        let found = Rc::new(Talkers {
            files: (0..)
                .zip(&self.files)
                .filter(|(_, file)| hidden_in_script(file))
                .map(|(at, _)| at)
                .collect(),
            unread: (0..)
                .zip(&self.unread)
                .filter(|(_, file)| !file.script || file.text.contains(&open))
                .map(|(at, _)| at)
                .collect(),
        });
        drop(
            self.talkers
                .borrow_mut()
                .insert(name.to_owned(), Rc::clone(&found)),
        );
        found
    }

    fn places(&self, found: &[(usize, usize)]) -> Vec<Place> {
        const SHOWN: usize = 5;
        let mut places: Vec<Place> = found
            .iter()
            .filter_map(|(file, tag)| Some(self.files.get(*file)?.place(*tag)))
            .collect();
        places.sort();
        places.dedup();
        places.truncate(SHOWN);
        places
    }

    fn signs(&self, file: usize) -> Rc<Signs> {
        if let Some(known) = self.signs.borrow().get(&file) {
            return Rc::clone(known);
        }
        let found = Rc::new(self.files.get(file).map_or_default(Signs::of));
        drop(self.signs.borrow_mut().insert(file, Rc::clone(&found)));
        found
    }

    pub(crate) fn belongs(&self, file: usize, tag: usize, page: &Elements) -> bool {
        let Some((source, written)) = self.get(file, tag) else {
            return false;
        };
        if !matches!(written.name.as_str(), "html" | "head") {
            return true;
        }
        let tag_at = |index: &usize| source.tags.get(*index);
        let signs = self.signs(file);
        let settled = signs.must.iter().filter_map(tag_at).all(|tag| {
            page.named("meta")
                .chain(page.named("link"))
                .any(|wanted| fits(tag, wanted, &["content"]))
        });
        settled
            && (signs.keyed.iter().any(|(key, index)| {
                tag_at(index).is_some_and(|tag| {
                    page.keyed(&tag.name, key)
                        .any(|wanted| tells_apart(tag, wanted))
                })
            }) || signs
                .loose
                .iter()
                .filter_map(tag_at)
                .any(|tag| page.named(&tag.name).any(|wanted| tells_apart(tag, wanted))))
    }

    pub(crate) fn locate(
        &self,
        wanted: &Wanted,
        ignoring: &[&str],
        own: Option<usize>,
        belongs: &dyn Fn(usize, usize) -> bool,
    ) -> Located {
        if let Some((file, tag)) = own.and_then(|own| self.at_home(own, wanted, ignoring, belongs))
        {
            return Located::One(file, tag);
        }
        if matches!(wanted.name.as_str(), "html" | "head") {
            return self.search(wanted, ignoring, belongs);
        }
        let names = ignoring.iter().map(|name| (*name).to_owned()).collect();
        let question = (wanted.clone(), names);
        if let Some(known) = self.located.borrow().get(&question) {
            return known.clone();
        }
        let found = self.search(wanted, ignoring, belongs);
        drop(self.located.borrow_mut().insert(question, found.clone()));
        found
    }

    fn search(
        &self,
        wanted: &Wanted,
        ignoring: &[&str],
        belongs: &dyn Fn(usize, usize) -> bool,
    ) -> Located {
        let mut certain: Vec<(usize, usize)> = Vec::new();
        let mut possible: Vec<(usize, usize)> = Vec::new();
        for (file, tag, found) in self.candidates(&wanted.name, wanted, ignoring) {
            match evidence(found, wanted, ignoring) {
                Some(0) => possible.push((file, tag)),
                Some(_) => certain.push((file, tag)),
                None => {}
            }
        }
        if matches!(wanted.name.as_str(), "html" | "head") {
            let all = certain.clone();
            certain.retain(|(file, tag)| belongs(*file, *tag));
            if certain.is_empty() {
                return Located::Nowhere(self.places(&all));
            }
        } else if !certain.is_empty() {
            possible.extend(
                self.candidates(&format!("~{}", wanted.name), wanted, ignoring)
                    .into_iter()
                    .filter(|(_, _, found)| {
                        evidence(found, wanted, ignoring).is_some_and(|evidence| evidence > 0)
                    })
                    .map(|(file, tag, _)| (file, tag)),
            );
        }
        match certain.as_slice() {
            [(file, tag)] => {
                let mut others = self.places(&possible);
                if !SINGLE.contains(&wanted.name.as_str()) {
                    others.extend(self.speakers(wanted));
                }
                if others.is_empty() {
                    return Located::One(*file, *tag);
                }
                others.extend(self.places(&certain));
                others.sort();
                others.dedup();
                Located::Many(others)
            }
            [] => Located::Nowhere(self.probably(wanted)),
            _ => Located::Many(self.places(&certain)),
        }
    }

    fn at_home(
        &self,
        own: usize,
        wanted: &Wanted,
        ignoring: &[&str],
        belongs: &dyn Fn(usize, usize) -> bool,
    ) -> Option<(usize, usize)> {
        let shelves = self.homes.get()?.get(&own)?;
        let mut found = self
            .among(shelves, &wanted.name, wanted, ignoring)
            .into_iter()
            .filter(|(_, _, tag)| {
                evidence(tag, wanted, ignoring).is_some_and(|evidence| evidence > 0)
            });
        let (file, tag, _) = found.next()?;
        let single = SINGLE.contains(&wanted.name.as_str());
        let mut written = self.get(file, tag)?.1.attrs.iter();
        (found.next().is_none()
            && (single || written.all(|attr| attr.value != Value::Dynamic))
            && belongs(file, tag)
            && !self.has_a_rival(wanted, ignoring, false))
        .then_some((file, tag))
    }

    pub(crate) fn closed_to(&self, wanted: &Wanted) -> Option<String> {
        let open = format!("<{}", wanted.name);
        let single = SINGLE.contains(&wanted.name.as_str());
        self.talkers(&wanted.name)
            .unread
            .iter()
            .filter_map(|at| self.unread.get(*at))
            .filter(|file| !single || file.text.contains(&open))
            .find_map(|file| {
                let why = file.closed.filter(|_| speaks_of(&file.text, wanted))?;
                Some(format!("its source may be {}, and {why}", file.display))
            })
    }

    fn speakers(&self, wanted: &Wanted) -> Vec<Place> {
        const SHOWN: usize = 4;
        let talkers = self.talkers(&wanted.name);
        let scripts = talkers
            .files
            .iter()
            .filter_map(|at| self.files.get(*at))
            .map(|file| (&file.display, file.script()));
        talkers
            .unread
            .iter()
            .filter_map(|at| self.unread.get(*at))
            .map(|file| (&file.display, file.text.as_str()))
            .chain(scripts)
            .filter(|(_, text)| speaks_of(text, wanted))
            .take(SHOWN)
            .map(|(display, text)| {
                let word = wanted.text.split_whitespace().next();
                let at = word.and_then(|word| text.find(word)).unwrap_or_default();
                Place {
                    file: display.clone(),
                    line: LineIndex::new(text).line_of(at) + 1,
                }
            })
            .collect()
    }

    fn probably(&self, wanted: &Wanted) -> Vec<Place> {
        const MOST_GUESSES: usize = 300;
        if self.guesses.replace(self.guesses.get() + 1) >= MOST_GUESSES {
            return Vec::new();
        }
        let mut best: Vec<(usize, usize)> = Vec::new();
        let mut most = 0;
        for (file, tag, found) in self
            .all(&wanted.name)
            .chain(self.all(&format!("~{}", wanted.name)))
        {
            let score = likeness(found, wanted);
            if score == 0 || score < most {
                continue;
            }
            if score > most {
                best.clear();
                most = score;
            }
            best.push((file, tag));
        }
        if best.len() > 5 {
            return Vec::new();
        }
        self.places(&best)
    }
}

const SINGLE: [&str; 4] = ["html", "head", "body", "title"];

pub(crate) fn squeeze(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Wanted {
    pub(crate) fn of(element: &ElementRef<'_>) -> Self {
        let name = element.value().name().to_owned();
        let text = if matches!(name.as_str(), "html" | "head" | "body" | "script" | "style") {
            String::new()
        } else {
            squeeze(&element.text().collect::<String>())
        };
        Self {
            attrs: attributes(element)
                .filter(|(name, _)| !from_framework(name))
                .map(|(name, value)| (name.to_owned(), value.to_owned()))
                .collect(),
            name,
            text,
        }
    }

    pub(crate) fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(found, _)| found == name)
            .map(|(_, value)| value.as_str())
    }

    pub(crate) fn keys(&self) -> Vec<String> {
        let mut keys = Vec::new();
        if !self.text.is_empty() {
            keys.push(text_key(&self.text));
        }
        for name in URLS {
            let Some(stem) = self.attr(name).and_then(stem_of) else {
                continue;
            };
            keys.extend(
                stem.match_indices(['.', '-', '_'])
                    .filter_map(|(at, _)| stem.get(..at))
                    .chain([stem.as_str()])
                    .map(url_key),
            );
        }
        keys.sort();
        keys.dedup();
        keys
    }
}

const URLS: [&str; 2] = ["src", "href"];

fn flat(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

fn text_key(text: &str) -> String {
    format!("text {}", flat(text))
}

fn url_key(stem: &str) -> String {
    format!("url {stem}")
}

fn stem_of(url: &str) -> Option<String> {
    let name = url
        .trim()
        .split(['?', '#'])
        .next()?
        .trim_end_matches('/')
        .rsplit('/')
        .next()?;
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    (!stem.is_empty()).then(|| stem.to_owned())
}

pub(crate) fn key_of(tag: &Tag) -> Option<String> {
    if SINGLE.contains(&tag.name.as_str()) || tag.text.dynamic {
        return None;
    }
    if !flat(&tag.text.fixed).is_empty() {
        return Some(text_key(&tag.text.fixed));
    }
    URLS.iter()
        .find_map(|name| tag.attr(name)?.value.text())
        .and_then(stem_of)
        .map(|stem| url_key(&stem))
}

pub(crate) fn keys_apply(ignoring: &[&str]) -> bool {
    !URLS.iter().any(|name| ignoring.contains(name))
}

fn from_framework(name: &str) -> bool {
    [
        "data-astro-",
        "data-v-",
        "data-svelte",
        "data-react",
        "data-n-",
        "data-nimg",
        "data-discover",
        "data-hk",
        "_ng",
        "ng-",
    ]
    .iter()
    .any(|prefix| name.starts_with(prefix))
}

fn scoped_class(class: &str) -> bool {
    ["svelte-", "astro-", "jsx-", "css-", "sc-", "ng-"]
        .iter()
        .any(|prefix| class.starts_with(prefix))
}

fn same_url(written: &str, built: &str) -> bool {
    let clean = |url: &str| {
        url.trim()
            .trim_start_matches("./")
            .trim_end_matches('/')
            .to_owned()
    };
    let (written, built) = (clean(written), clean(built));
    if written == built {
        return true;
    }
    if written.contains("://") || built.contains("://") || written.len() < 2 {
        return false;
    }
    if written.starts_with('/') && built.starts_with('/') && built.ends_with(&written) {
        return true;
    }
    let file = |url: &str| {
        let name = url
            .split(['?', '#'])
            .next()
            .unwrap_or_default()
            .rsplit('/')
            .next()
            .unwrap_or_default();
        name.rsplit_once('.')
            .map(|(stem, extension)| (stem.to_owned(), extension.to_ascii_lowercase()))
    };
    let (Some((stem, extension)), Some((built_stem, built_extension))) =
        (file(&written), file(&built))
    else {
        return false;
    };
    extension == built_extension
        && !stem.is_empty()
        && built_stem
            .strip_prefix(&stem)
            .is_some_and(|rest| rest.is_empty() || hashed(rest))
}

fn hashed(rest: &str) -> bool {
    rest.strip_prefix(['.', '-', '_']).is_some_and(|hash| {
        hash.len() >= 6
            && hash
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    })
}

pub(crate) fn same_value(name: &str, written: &str, built: &str) -> bool {
    match name {
        "class" => {
            let have: Vec<&str> = built.split_whitespace().collect();
            written
                .split_whitespace()
                .all(|class| have.contains(&class))
                && have.iter().all(|class| {
                    scoped_class(class) || written.split_whitespace().any(|own| own == *class)
                })
        }
        "src" | "href" | "poster" | "action" => same_url(written, built),
        "style" => {
            let flat = |text: &str| {
                text.split(';')
                    .map(|part| {
                        part.chars()
                            .filter(|c| !c.is_whitespace())
                            .collect::<String>()
                    })
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
            };
            flat(written) == flat(built)
        }
        _ => squeeze(written) == squeeze(built) || (written == "true" && built.is_empty()),
    }
}

fn tells_apart(tag: &Tag, wanted: &Wanted) -> bool {
    let named = |name: &str| {
        tag.attr("name")
            .and_then(|attr| attr.value.text())
            .is_some_and(|value| value.eq_ignore_ascii_case(name))
    };
    match tag.name.as_str() {
        "html" | "head" | "body" => tag.attrs.iter().any(|attr| {
            attr.name != "lang"
                && !from_framework(&attr.name)
                && attr.value.text().is_some_and(|written| {
                    !written.is_empty()
                        && wanted
                            .attr(&attr.name)
                            .is_some_and(|built| same_value(&attr.name, written, built))
                })
        }),
        "meta" if tag.attr("charset").is_some() || named("viewport") => false,
        "title" => !tag.text.fixed.is_empty() && fits(tag, wanted, &[]),
        _ => fits(tag, wanted, &[]),
    }
}

pub(crate) fn fits(tag: &Tag, wanted: &Wanted, ignoring: &[&str]) -> bool {
    evidence(tag, wanted, ignoring).is_some_and(|evidence| evidence > 0)
}

fn evidence(tag: &Tag, wanted: &Wanted, ignoring: &[&str]) -> Option<usize> {
    let mut evidence = usize::from(SINGLE.contains(&tag.name.as_str()));
    for attr in &tag.attrs {
        if ignoring.contains(&attr.name.as_str()) || from_framework(&attr.name) {
            if let (Some(written), Some(built)) = (attr.value.text(), wanted.attr(&attr.name))
                && other_address(&attr.name, written, built)
            {
                return None;
            }
            continue;
        }
        match (&attr.value, wanted.attr(&attr.name)) {
            (Value::Dynamic, _) => {}
            (Value::Empty | Value::Static(_), None) => return None,
            (value, Some(built)) => {
                if !same_value(&attr.name, value.text().unwrap_or_default(), built) {
                    return None;
                }
                evidence += 1;
            }
        }
    }
    let unexplained = wanted.attrs.iter().any(|(name, value)| {
        !ignoring.contains(&name.as_str())
            && tag.attr(name).is_none()
            && !(name == "class" && value.split_whitespace().all(scoped_class))
    });
    if unexplained && !tag.open_ended {
        return None;
    }
    if !SINGLE.contains(&tag.name.as_str()) || tag.name == "title" {
        if !same_text(&tag.text, &wanted.text) {
            return None;
        }
        evidence += usize::from(!tag.text.fixed.is_empty());
    }
    Some(evidence)
}

fn other_address(name: &str, written: &str, built: &str) -> bool {
    let place = |url: &str| url.trim().split(['?', '#']).next().map(str::to_owned);
    URLS.contains(&name)
        && !same_value(
            name,
            &place(written).unwrap_or_default(),
            &place(built).unwrap_or_default(),
        )
}

fn same_text(written: &Text, built: &str) -> bool {
    if written.dynamic {
        written
            .fixed
            .split_whitespace()
            .all(|word| built.contains(word))
    } else {
        flat(&written.fixed) == flat(built)
    }
}

fn likeness(tag: &Tag, wanted: &Wanted) -> usize {
    let mut score = 0;
    for attr in &tag.attrs {
        let (Some(written), Some(built)) = (attr.value.text(), wanted.attr(&attr.name)) else {
            continue;
        };
        if written.is_empty() {
            continue;
        }
        if same_value(&attr.name, written, built) {
            score += match attr.name.as_str() {
                "src" | "href" | "id" => 4,
                "class" => 2,
                _ => 1,
            };
        }
    }
    if tag.text.fixed.len() > 3 && wanted.text.contains(&tag.text.fixed) {
        score += 3;
    }
    if score < 2 { 0 } else { score }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::Page;
    use super::{Dialect, Located, SourceFile, Sources, Wanted, same_url};

    fn sources(files: &[(&str, &str)]) -> Sources {
        Sources::of(
            files
                .iter()
                .map(|(name, text)| {
                    SourceFile::new(
                        PathBuf::from(name),
                        (*name).to_owned(),
                        (*text).to_owned(),
                        Dialect::detect(name).unwrap(),
                    )
                })
                .collect(),
        )
    }

    fn locate(files: &[(&str, &str)], html: &str, name: &str) -> Result<String, usize> {
        let page = Page::parse("x.html", html.to_owned());
        let element = page.named(name).next().unwrap();
        let sources = sources(files);
        match sources.locate(&Wanted::of(&element), &[], None, &|_, _| true) {
            Located::One(file, tag) => {
                let place = sources.files[file].place(tag);
                Ok(format!("{}:{}", place.file, place.line))
            }
            Located::Many(places) | Located::Nowhere(places) => Err(places.len()),
        }
    }

    #[test]
    fn one_match_is_found_in_every_language() {
        let built = "<a class=\"nav svelte-x1y2z3 css-1\" href=\"/base/about/\" data-astro-cid-1>About us</a>";
        for (name, text) in [
            (
                "a.astro",
                "---\nconst x = 1;\n---\n<a class=\"nav\" href=\"/about/\">About us</a>",
            ),
            (
                "a.vue",
                "<template>\n\n<a class=\"nav\" :href=\"to\">About {{ who }}</a></template>",
            ),
            (
                "a.svelte",
                "<script>let to;</script>\n\n<a class=\"nav\" href={to}>About us</a>",
            ),
            (
                "a.njk",
                "\n\n<a class=\"nav\" href=\"{{ to }}\">About us</a>",
            ),
            ("a.md", "\n\n[About us](/about/)"),
        ] {
            assert_eq!(
                locate(&[(name, text)], built, "a").map_err(|_| "not found"),
                Ok(format!(
                    "{name}:{}",
                    if name.ends_with("astro") { 4 } else { 3 }
                )),
                "{name}"
            );
        }
    }

    #[test]
    #[cfg(feature = "js")]
    fn jsx_is_matched_by_its_html_names() {
        let source = "export default function Page() {\n  return <label className=\"field\" htmlFor=\"q\">Search</label>;\n}\n";
        assert_eq!(
            locate(
                &[("page.jsx", source)],
                "<label class=field for=q>Search</label>",
                "label"
            ),
            Ok("page.jsx:2".to_owned())
        );
    }

    #[test]
    fn two_matches_or_a_different_element_are_never_chosen() {
        let twice = "<img class=\"a\" src={x}><img class=\"a\" src={y}>";
        assert_eq!(
            locate(&[("a.astro", twice)], "<img class=a src=q.png>", "img"),
            Err(1),
            "both are on one line"
        );
        for (written, built) in [
            ("<img src=\"a.png\" alt=\"x\">", "<img src=a.png>"),
            ("<img src=\"a.png\">", "<img src=a.png id=b>"),
            ("<img src=\"a.png\">", "<img src=b.png>"),
            ("<img class=\"a b\">", "<img class=a>"),
        ] {
            assert!(
                locate(&[("a.html", written)], built, "img").is_err(),
                "{written} is not {built}"
            );
        }
        assert!(
            locate(
                &[("a.vue", "<button @click=\"x\">{{ y }}</button>")],
                "<button>Go</button>",
                "button"
            )
            .is_err(),
            "nothing proves it"
        );
    }

    #[test]
    fn built_urls() {
        assert!(same_url("./logo.png", "logo.png"), "relative");
        assert!(
            same_url("/src/logo.png", "/assets/logo-Bx12yZ_9.png"),
            "hash"
        );
        assert!(!same_url("/logo.png", "/logo-large.svg"), "extension");
        assert!(!same_url("/logo.png", "/logo-big.png"), "other name");
        assert!(!same_url("/", "/about"), "root");
    }
}

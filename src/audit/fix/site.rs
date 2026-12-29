use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use anyhow::{Context as _, Result};
use rayon::prelude::*;
use scraper::{ElementRef, Selector};

use super::image_size::{ImageSize, image_size};
use super::journal::below;
use super::origin::{Facts, Nature, as_told, classify};
use super::page::{Page, Sheets, has_scheme, runs_as_script};
use super::remedies::spoken;
use super::scripts::{Memo, Script, Scripts, may_switch, takes_classes};
use super::sources::{SIZE_LIMIT, may_hold_text, squeeze};
use super::styles::{reads_attribute, selects_attribute};
use super::template::Templates;
use crate::audit::config::StaticConfig;
use crate::audit::discover::{Folder, html_files, relative};
use crate::audit::markup::{Kind, kind};
use crate::audit::static_audit::excludes;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Code {
    Nothing,
    Read,
    Unseen,
}

#[derive(Debug)]
pub(crate) struct SitePage {
    pub(crate) page: Page,
    pub(crate) path: PathBuf,
    pub(crate) folder: usize,
    pub(crate) examined: bool,
    pub(crate) foreign: bool,
    pub(crate) scripts: Vec<Rc<Script>>,
    switchers: Vec<Rc<Script>>,
    pub(crate) code: Code,
    switches: OnceCell<Option<Vec<Selector>>>,
    boxed: OnceCell<Option<Vec<Selector>>>,
    takes_classes: OnceCell<bool>,
    known: Memo,
}

#[derive(Debug)]
pub(crate) struct Home {
    pub(crate) folder: Folder,
    pub(crate) nature: Nature,
    pub(crate) why: String,
    pub(crate) parts: BTreeMap<PathBuf, String>,
    pub(crate) facts: Facts,
}

#[derive(Debug, Default)]
pub(crate) struct Site {
    pub(crate) homes: Vec<Home>,
    pub(crate) pages: Vec<SitePage>,
    pub(crate) stylesheets: BTreeSet<PathBuf>,
    pub(crate) vendored: bool,
    hashed: bool,
    headings: OnceCell<HashMap<String, usize>>,
    pictures: RefCell<HashMap<PathBuf, Option<ImageSize>>>,
}

fn names_hashes(folders: &[Folder], root: &Path) -> bool {
    const POLICIES: [&str; 12] = [
        ".htaccess",
        "Caddyfile",
        "_headers",
        "firebase.json",
        "netlify.toml",
        "nginx.conf",
        "nginx/default.conf",
        "nginx/nginx.conf",
        "serve.json",
        "staticwebapp.config.json",
        "vercel.json",
        "web.config",
    ];
    let mut dirs = vec![root.to_path_buf(), root.join("public"), root.join("static")];
    for folder in folders {
        dirs.extend(
            folder
                .dir
                .ancestors()
                .take_while(|dir| dir.starts_with(root))
                .map(Path::to_path_buf),
        );
    }
    dirs.iter()
        .flat_map(|dir| POLICIES.iter().map(|name| below(dir, name)))
        .filter_map(|path| rasp_write::read_disk(path).ok())
        .any(|bytes| String::from_utf8_lossy(&bytes).contains("'sha"))
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Kinds<'a> {
    Guess {
        has_build: bool,
        built: Option<bool>,
    },
    Known(&'a [Home]),
}

fn found_in_texts(root: &Path, outside: &[Folder], wanted: &[String]) -> (usize, Option<String>) {
    let paths: Vec<PathBuf> = crate::engine::walk(&[root.to_path_buf()], false)
        .into_iter()
        .filter(|entry| !entry.is_dir)
        .map(|entry| entry.path)
        .filter(|path| !outside.iter().any(|folder| path.starts_with(&folder.dir)))
        .filter(|path| may_hold_text(&relative(path, root)))
        .collect();
    let found: BTreeSet<(usize, &PathBuf)> = paths
        .par_iter()
        .filter(|path| std::fs::metadata(path).is_ok_and(|about| about.len() <= SIZE_LIMIT))
        .filter_map(|path| Some((path, rasp_write::read_disk(path).ok()?)))
        .filter(|(_, bytes)| !bytes.contains(&0))
        .flat_map_iter(|(path, bytes)| {
            let text = squeeze(&String::from_utf8_lossy(&bytes));
            wanted
                .iter()
                .enumerate()
                .filter(|(_, wanted)| text.contains(wanted.as_str()))
                .map(|(at, _)| (at, path))
                .collect::<Vec<_>>()
        })
        .collect();
    let texts: BTreeSet<usize> = found.iter().map(|(at, _)| *at).collect();
    let place = found.first().map(|(_, path)| relative(path, root));
    (texts.len(), place)
}

impl Home {
    pub(crate) fn maker_of(&self, path: &Path) -> Option<&String> {
        path.ancestors()
            .take_while(|dir| dir.starts_with(&self.folder.dir))
            .find_map(|dir| self.parts.get(dir))
    }
}

impl Site {
    pub(crate) fn load(
        folders: &[Folder],
        root: &Path,
        config: &StaticConfig,
        kinds: Kinds<'_>,
    ) -> Result<Self> {
        let sheets = Sheets::default();
        let mut scripts = Scripts::default();
        let mut site = Self::default();
        let skip = excludes(config)?;
        let mut seen = BTreeSet::new();
        for (index, folder) in folders.iter().enumerate() {
            for path in html_files(&folder.dir, |_| false) {
                if !seen.insert(path.clone()) {
                    continue;
                }
                let bytes = rasp_write::read_disk(&path)
                    .with_context(|| format!("cannot read {}", relative(&path, root)))?;
                let foreign = std::str::from_utf8(&bytes).is_err();
                let page = Page::parse(
                    &relative(&path, root),
                    String::from_utf8_lossy(&bytes).into_owned(),
                );
                let styles = sheets.of(folder, &path, &page);
                let page = page.styled(styles);
                let loaded = scripts.of(folder, &path, &page);
                let shown = relative(&path, &folder.dir);
                site.pages.push(SitePage {
                    foreign,
                    examined: !foreign
                        && !skip.is_match(&shown)
                        && kind(&page.source, &shown) != Kind::Redirect,
                    page,
                    path,
                    folder: index,
                    switchers: loaded
                        .scripts
                        .iter()
                        .cloned()
                        .chain(loaded.bindings)
                        .collect(),
                    scripts: loaded.scripts,
                    code: match (loaded.unseen, loaded.running) {
                        (true, _) => Code::Unseen,
                        (false, true) => Code::Read,
                        (false, false) => Code::Nothing,
                    },
                    switches: OnceCell::new(),
                    boxed: OnceCell::new(),
                    takes_classes: OnceCell::new(),
                    known: Memo::default(),
                });
            }
        }
        let templates = OnceCell::new();
        for (index, folder) in folders.iter().enumerate() {
            let pages: Vec<&Page> = site
                .pages
                .iter()
                .filter(|entry| entry.folder == index)
                .map(|entry| &entry.page)
                .collect();
            let facts = Facts::gather(root, &folder.dir, &pages);
            let mut parts = BTreeMap::new();
            let (nature, why) = match kinds {
                Kinds::Known(homes) => {
                    let home = homes.get(index);
                    parts = home.map_or_default(|home| home.parts.clone());
                    let nature = home.map_or(Nature::Untracked, |home| home.nature.clone());
                    (nature, String::new())
                }
                Kinds::Guess {
                    built: Some(false), ..
                } => {
                    let (nature, found) = as_told(&folder.dir, root);
                    parts = found;
                    (nature, String::new())
                }
                Kinds::Guess {
                    built: Some(true), ..
                } => (Nature::Built, "rasp.toml says so".to_owned()),
                Kinds::Guess { has_build, .. } if has_build && folders.len() == 1 => {
                    (Nature::Built, String::new())
                }
                Kinds::Guess { has_build, .. } => {
                    let (nature, why, found) = classify(&folder.dir, root, &pages, |wanted| {
                        found_in_texts(root, folders, wanted)
                    });
                    parts = found;
                    let template = if matches!(nature, Nature::Itself(_)) {
                        let templates = templates.get_or_init(|| Templates::of(root, folders));
                        let own = site.pages.iter().filter(|entry| entry.folder == index);
                        let own: Vec<_> = own.map(|entry| (&entry.path, &entry.page)).collect();
                        templates.name(&own, &mut parts)
                    } else {
                        None
                    };
                    match template {
                        Some(why) => (Nature::Built, why),
                        None if nature == Nature::Untracked && has_build => (Nature::Built, why),
                        None => (nature, why),
                    }
                }
            };
            site.homes.push(Home {
                folder: folder.clone(),
                nature,
                why,
                parts,
                facts,
            });
        }
        site.hashed = names_hashes(folders, root);
        site.stylesheets = sheets.files();
        Ok(site)
    }

    pub(crate) fn is_heading_elsewhere(&self, text: &str) -> bool {
        let headings = self.headings.get_or_init(|| {
            let mut found = HashMap::new();
            for entry in &self.pages {
                let mut own = entry.page.named("h1");
                if let (Some(heading), None) = (own.next(), own.next()) {
                    *found.entry(spoken(&heading)).or_default() += 1;
                }
            }
            found
        });
        headings.get(text).is_some_and(|count| *count > 1)
    }

    pub(crate) fn home(&self, page: usize) -> Option<&Home> {
        self.homes.get(self.pages.get(page)?.folder)
    }

    pub(crate) fn is_built(&self, page: usize) -> bool {
        self.home(page)
            .is_some_and(|home| home.nature == Nature::Built)
    }

    pub(crate) fn local(&self, page: &SitePage, reference: &str) -> Option<PathBuf> {
        let home = self.homes.get(page.folder)?;
        page.page.local(&home.folder, &page.path, reference)
    }

    pub(crate) fn pinned(&self) -> BTreeSet<PathBuf> {
        let mut found = BTreeSet::new();
        for entry in &self.pages {
            if self.hashed || entry.is_pinned() {
                _ = found.insert(entry.path.clone());
            }
            for name in ["link", "script"] {
                found.extend(
                    entry
                        .page
                        .named(name)
                        .filter(|element| element.attr("integrity").is_some())
                        .filter_map(|element| element.attr("href").or_else(|| element.attr("src")))
                        .filter_map(|reference| self.local(entry, reference)),
                );
            }
        }
        found
    }

    pub(crate) fn picture(&self, page: &SitePage, reference: &str) -> Option<ImageSize> {
        let path = self.local(page, reference)?;
        if let Some(known) = self.pictures.borrow().get(&path) {
            return *known;
        }
        let size = size_of(&path);
        _ = self.pictures.borrow_mut().insert(path, size);
        size
    }

    pub(crate) fn is_missing(&self, page: &SitePage, reference: &str) -> bool {
        !has_scheme(reference)
            && !reference.trim().starts_with("//")
            && self.local(page, reference).is_none()
    }

    pub(crate) fn sheets_of(&self, only: &BTreeSet<String>) -> BTreeSet<PathBuf> {
        let sheets = Sheets::default();
        let mut found = BTreeSet::new();
        for entry in &self.pages {
            if let Some(home) = self.homes.get(entry.folder)
                && only.contains(&entry.page.display)
            {
                drop(sheets.of(&home.folder, &entry.path, &entry.page));
                _ = found.insert(entry.path.clone());
            }
        }
        found.extend(sheets.files());
        found
    }
}

fn size_of(path: &Path) -> Option<ImageSize> {
    let bytes = rasp_write::read_disk(path).ok()?;
    let drawing = bytes
        .iter()
        .find(|byte| !byte.is_ascii_whitespace() && !matches!(byte, 0xEF | 0xBB | 0xBF))
        == Some(&b'<');
    let named_so = path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("svg"));
    (drawing == named_so && !(drawing && sized_by_style(&bytes)))
        .then(|| image_size(&bytes))
        .flatten()
}

fn sized_by_style(svg: &[u8]) -> bool {
    let text = String::from_utf8_lossy(svg);
    text.split("<style").skip(1).any(|style| {
        let style = style.split("</style").next().unwrap_or_default();
        ["width", "height"].iter().any(|side| {
            style.match_indices(side).any(|(at, _)| {
                let before = style
                    .get(..at)
                    .and_then(|before| before.chars().next_back());
                let after = style.get(at + side.len()..).unwrap_or_default();
                !before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '-')
                    && after.trim_start().starts_with(':')
            })
        })
    })
}

const ABOUT_LINKS: [&str; 10] = [
    "stylesheet",
    "preload",
    "prefetch",
    "preconnect",
    "canonical",
    "icon",
    "LINK",
    "link[",
    "\"link\"",
    "'link'",
];
const NEARBY: usize = 160;

fn watches_links(script: &str) -> bool {
    let nearby = |at: usize| {
        let start = script.floor_char_boundary(at.saturating_sub(NEARBY));
        let end = script.ceil_char_boundary(at.saturating_add(NEARBY).min(script.len()));
        script.get(start..end).unwrap_or_default()
    };
    ["[rel", ".rel", "(\"rel\"", "('rel'", "(`rel`"]
        .iter()
        .flat_map(|pattern| {
            script
                .match_indices(pattern)
                .map(|(at, found)| (at, at + found.len()))
        })
        .filter(|(_, end)| {
            !script.get(*end..).is_some_and(|rest| {
                rest.starts_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '$' | '-'))
            })
        })
        .any(|(at, _)| {
            let near = nearby(at);
            !ABOUT_LINKS.iter().any(|word| near.contains(word))
        })
}

fn uses(script: &str, attribute: &str) -> bool {
    let any = |texts: &[&str]| texts.iter().any(|text| script.contains(text));
    match attribute {
        "lang" => any(&[
            "documentElement.lang",
            "documentElement.getAttribute(\"lang",
            "documentElement.getAttribute('lang",
            "html\").attr(\"lang",
            "html').attr('lang",
        ]),
        "role" | "alt" => {
            reads_attribute(script, attribute)
                || script.split(&format!(".{attribute}")).skip(1).any(|rest| {
                    !rest.starts_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '$'))
                })
        }
        _ => reads_attribute(script, attribute),
    }
}

impl SitePage {
    pub(crate) fn recall(&self, question: &str, answer: impl FnOnce() -> bool) -> bool {
        self.known.recall(question, answer)
    }

    pub(crate) fn scripts_select(&self, attribute: &str) -> bool {
        self.recall(&format!("scripts select {attribute}"), || {
            self.scripts.iter().any(|text| {
                text.recall(&format!("selects {attribute}"), || {
                    if attribute == "rel" {
                        watches_links(text)
                    } else {
                        selects_attribute(text, attribute) || uses(text, attribute)
                    }
                })
            })
        })
    }

    fn takes_classes(&self) -> bool {
        *self.takes_classes.get_or_init(|| {
            self.scripts
                .iter()
                .any(|script| script.recall("takes classes", || takes_classes(script)))
        })
    }

    fn may_switch(&self, name: &str, off: bool) -> bool {
        may_switch(&self.switchers, name, off) || (name.starts_with('.') && self.takes_classes())
    }

    pub(crate) fn may_be_sized(&self, element: &ElementRef<'_>) -> bool {
        self.switches
            .get_or_init(|| {
                self.page
                    .styles
                    .sized_when(&|name| self.may_switch(name, false))
            })
            .as_ref()
            .is_none_or(|found| found.iter().any(|selector| selector.matches(element)))
    }

    pub(crate) fn may_be_a_box(&self, element: &ElementRef<'_>) -> bool {
        self.boxed
            .get_or_init(|| {
                self.page
                    .styles
                    .boxed_when(&|name| self.may_switch(name, false))
            })
            .as_ref()
            .is_none_or(|found| found.iter().any(|selector| selector.matches(element)))
    }

    pub(crate) fn may_lose(&self, element: &ElementRef<'_>, property: &str) -> bool {
        self.page
            .styles
            .sets_only_when(element, property, &|name| self.may_switch(name, true))
    }

    pub(crate) fn counts(&self, tag: &str) -> bool {
        self.switchers.iter().any(|script| script.counts(tag))
    }

    pub(crate) fn finds_font_link(&self, address: &str) -> bool {
        let family = address
            .split(['?', '&'])
            .find(|part| part.starts_with("family="))
            .unwrap_or(address);
        self.scripts
            .iter()
            .any(|script| super::counted::looks_up(script, family))
            || self
                .page
                .styles
                .texts()
                .any(|css| css.contains("[href") && css.contains(family))
    }

    pub(crate) fn names_in_scripts(&self, word: &str) -> bool {
        self.scripts.iter().any(|script| script.contains(word))
    }

    pub(crate) fn is_pinned(&self) -> bool {
        self.page.named("meta").any(|meta| {
            meta.attr("http-equiv")
                .is_some_and(|name| name.eq_ignore_ascii_case("content-security-policy"))
                && meta
                    .attr("content")
                    .is_some_and(|policy| policy.contains("'sha"))
        })
    }

    pub(crate) fn has_other_encoding(&self) -> bool {
        self.scripts.iter().any(|text| text.contains('\u{fffd}'))
            || self.page.styles.mentions("\u{fffd}")
    }

    pub(crate) fn selected_by(&self, attribute: &str) -> bool {
        self.recall(&format!("styles select {attribute}"), || {
            self.page.styles.react_to(attribute)
        }) || self.scripts_select(attribute)
    }

    pub(crate) fn classic_scripts(&self) -> impl Iterator<Item = ElementRef<'_>> {
        self.page.named("script").filter(runs_as_script)
    }
}

#[cfg(test)]
mod tests {
    use super::{Kinds, Site, watches_links};
    use crate::audit::config::StaticConfig;
    use crate::audit::discover::Folder;

    #[test]
    fn a_script_that_only_handles_link_elements_does_not_watch_the_anchors() {
        for (script, watches) in [
            (
                "if (node.tagName === \"LINK\" && node.rel === \"modulepreload\") go(node)",
                false,
            ),
            ("d.querySelector('link[rel=\"preload\"]')", false),
            ("d.querySelectorAll('a[rel]')", true),
            ("if (!a.rel) a.classList.add('own')", true),
            ("if (a.getAttribute('rel')) skip()", true),
            ("links.forEach((link) => link.rel || mark(link))", true),
            ("list.release(), a.related, x('relative')", false),
            ("é".repeat(200).as_str(), false),
        ] {
            assert_eq!(watches_links(script), watches, "{script}");
        }
    }

    #[test]
    fn scripts_and_pictures_of_a_page() {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, text: &str| std::fs::write(dir.path().join(name), text).unwrap();
        write(
            "a.html",
            "<script src=/docs/a.js></script><img src=a.svg><img src=a.png>",
        );
        write("b.html", "<script src=https://cdn.example/b.js></script>");
        write("a.js", "document.querySelector('[rel=x]')");
        let drawing = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"30\" height=\"20\"/>";
        write("a.svg", drawing);
        write("a.png", drawing);
        let folder = Folder {
            dir: dir.path().to_path_buf(),
            mount: "/docs".to_owned(),
        };
        let site = Site::load(
            &[folder],
            dir.path(),
            &StaticConfig::default(),
            Kinds::Known(&[]),
        )
        .unwrap();
        let [a, b] = site.pages.as_slice() else {
            panic!("two pages")
        };
        assert!(a.selected_by("rel"), "local script");
        assert!(!a.selected_by("target"), "another attribute");
        assert!(b.scripts.is_empty(), "script from another site");
        let drawing = site.picture(a, "a.svg").unwrap();
        assert_eq!((drawing.width, drawing.height), (30, 20), "drawing");
        assert_eq!(site.picture(a, "a.png"), None, "a name that lies");
    }
}

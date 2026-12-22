use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use anyhow::Result;
use scraper::ElementRef;

use super::config::StaticConfig;
use super::image_size::{ImageSize, image_size};
use super::origin::Facts;
use super::page::{Page, Sheets, local_target};
use super::static_audit::{is_html, runs_as_script, site_files};
use super::styles::Styles;

#[derive(Debug)]
pub(crate) struct SitePage {
    pub(crate) page: Page,
    pub(crate) path: Option<PathBuf>,
    pub(crate) scripts: Vec<Rc<str>>,
    pub(crate) unread_scripts: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Site {
    pub(crate) folder: Option<PathBuf>,
    pub(crate) pages: Vec<SitePage>,
    pub(crate) facts: Facts,
    pub(crate) stylesheets: Vec<PathBuf>,
}

#[derive(Default)]
struct Scripts {
    loaded: HashMap<PathBuf, Option<Rc<str>>>,
}

impl Scripts {
    fn read(&mut self, path: PathBuf) -> Option<Rc<str>> {
        self.loaded
            .entry(path)
            .or_insert_with_key(|path| {
                std::fs::read(path)
                    .ok()
                    .map(|bytes| String::from_utf8_lossy(&bytes).into())
            })
            .clone()
    }

    fn of(
        &mut self,
        folder: Option<&Path>,
        path: Option<&Path>,
        page: &Page,
    ) -> (Vec<Rc<str>>, bool) {
        let mut unread = false;
        let mut found = Vec::new();
        for script in page.named("script") {
            let Some(src) = script.attr("src") else {
                found.push(script.text().collect::<String>().into());
                continue;
            };
            let text = folder
                .zip(path)
                .and_then(|(folder, path)| local_target(folder, path, src))
                .and_then(|file| self.read(file));
            match text {
                Some(text) => found.push(text),
                None => unread = true,
            }
        }
        (found, unread)
    }
}

impl Site {
    pub(crate) fn folder(folder: &Path, root: &Path, config: &StaticConfig) -> Result<Self> {
        let sheets = Sheets::default();
        let mut scripts = Scripts::default();
        let mut pages = Vec::new();
        for path in site_files(folder, config)? {
            if !is_html(&path) {
                continue;
            }
            let page = super::static_audit::load_page(
                folder,
                &path,
                &super::display(&path, root),
                &sheets,
            )?;
            let (scripts, unread_scripts) = scripts.of(Some(folder), Some(&path), &page);
            pages.push(SitePage {
                page,
                path: Some(path),
                scripts,
                unread_scripts,
            });
        }
        Ok(Self {
            folder: Some(folder.to_path_buf()),
            pages,
            facts: Facts::default(),
            stylesheets: sheets.files(),
        })
    }

    pub(crate) fn urls(pages: Vec<Page>) -> Self {
        let pages = pages
            .into_iter()
            .map(|page| {
                let (scripts, unread_scripts) = Scripts::default().of(None, None, &page);
                SitePage {
                    page: page.styled(Styles::default()),
                    path: None,
                    scripts,
                    unread_scripts,
                }
            })
            .collect();
        Self {
            pages,
            ..Self::default()
        }
    }

    pub(crate) fn local(&self, page: &SitePage, reference: &str) -> Option<PathBuf> {
        local_target(self.folder.as_deref()?, page.path.as_deref()?, reference)
    }

    pub(crate) fn picture(&self, page: &SitePage, reference: &str) -> Option<ImageSize> {
        let path = self.local(page, reference)?;
        let bytes = std::fs::read(&path).ok()?;
        let drawing = bytes
            .iter()
            .find(|byte| !byte.is_ascii_whitespace() && !matches!(byte, 0xEF | 0xBB | 0xBF))
            == Some(&b'<');
        let named_so = path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("svg"));
        (drawing == named_so).then(|| image_size(&bytes)).flatten()
    }
}

impl SitePage {
    pub(crate) fn scripts_select(&self, attribute: &str) -> bool {
        self.scripts
            .iter()
            .any(|text| super::styles::selects_attribute(text, attribute))
    }

    pub(crate) fn selected_by(&self, attribute: &str) -> bool {
        self.page.styles.react_to(attribute) || self.scripts_select(attribute)
    }

    pub(crate) fn classic_scripts(&self) -> impl Iterator<Item = ElementRef<'_>> {
        self.page.named("script").filter(runs_as_script)
    }
}

#[cfg(test)]
mod tests {
    use super::Site;
    use crate::audit::config::StaticConfig;

    #[test]
    fn scripts_and_pictures_of_a_page() {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, text: &str| std::fs::write(dir.path().join(name), text).unwrap();
        write(
            "a.html",
            "<script src=a.js></script><img src=a.svg><img src=a.png>",
        );
        write("b.html", "<script src=https://cdn.example/b.js></script>");
        write("a.js", "document.querySelector('[rel=x]')");
        write(
            "a.svg",
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"30\" height=\"20\"/>",
        );
        write(
            "a.png",
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"30\" height=\"20\"/>",
        );
        let site = Site::folder(dir.path(), dir.path(), &StaticConfig::default()).unwrap();
        let [a, b] = site.pages.as_slice() else {
            panic!("two pages")
        };
        assert!(!a.unread_scripts && a.selected_by("rel"), "local script");
        assert!(!a.selected_by("target"), "another attribute");
        assert!(b.unread_scripts, "script from another site");
        let drawing = site.picture(a, "a.svg").unwrap();
        assert_eq!((drawing.width, drawing.height), (30, 20), "drawing");
        assert_eq!(site.picture(a, "a.png"), None, "a name that lies");
    }
}

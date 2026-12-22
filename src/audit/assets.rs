use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::config::StaticConfig;
use super::detail::Detail;
use super::edit::{Edit, newline};
use super::image_size::{ImageSize, image_size};
use super::measured::names_icons;
use super::origin::Folder;
use super::page::attributes;
use super::plan::{Fix, Plan, Planned, State, Work};
use super::recompress::recompress;
use super::remedies::Kind;
use super::site::Site;
use super::sources::generated;
use super::static_audit::{human_bytes, is_html, site_files};
use crate::diagnostic::LineIndex;
use crate::hooks::git;

const ROOM: f64 = 2000.0;
const DENSEST: f64 = 3.0;
const MOST_PIXELS: u64 = 40_000_000;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Face {
    family: String,
    files: BTreeSet<String>,
    shown: bool,
    open: usize,
    indent: Option<String>,
    spaced: bool,
}

fn stem(url: &str) -> String {
    let name = url
        .split(['?', '#'])
        .next()
        .unwrap_or_default()
        .rsplit('/')
        .next()
        .unwrap_or_default();
    let stem = name.split('.').next().unwrap_or(name);
    stem.to_ascii_lowercase()
}

fn without_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(open) = rest.find("/*") {
        let (before, comment) = rest.split_at(open);
        let length = comment.find("*/").map_or(comment.len(), |end| end + 2);
        let (comment, after) = comment.split_at(length);
        out.push_str(before);
        out.extend(std::iter::repeat_n(' ', comment.len()));
        rest = after;
    }
    out.push_str(rest);
    out
}

fn draws_icons(css: &str) -> bool {
    css.split("content:").skip(1).any(|rest| {
        rest.trim_start()
            .strip_prefix(['"', '\''])
            .and_then(|rest| rest.strip_prefix('\\'))
            .and_then(|rest| rest.get(..4))
            .is_some_and(|code| {
                code.starts_with(['e', 'E', 'f', 'F'])
                    && code.chars().all(|c| c.is_ascii_hexdigit())
            })
    })
}

fn slow_faces(css: &str) -> Vec<Face> {
    let found = faces(css);
    let named = found.iter().any(|face| names_icons(&face.family));
    if generated(css) || (draws_icons(css) && !named) {
        return Vec::new();
    }
    found
        .into_iter()
        .filter(|face| !face.shown && !names_icons(&face.family))
        .collect()
}

fn faces(css: &str) -> Vec<Face> {
    let css = without_comments(css);
    let css = css.as_str();
    let lower = css.to_ascii_lowercase();
    let mut found = Vec::new();
    for (at, _) in lower.match_indices("@font-face") {
        let Some(open) = lower.get(at + 10..).and_then(|rest| {
            let brace = rest.find('{')?;
            rest.get(..brace)?
                .trim()
                .is_empty()
                .then_some(at + 10 + brace + 1)
        }) else {
            continue;
        };
        let Some(body) = css
            .get(open..)
            .and_then(|rest| rest.split_once('}'))
            .map(|(body, _)| body)
        else {
            continue;
        };
        let mut family = String::new();
        let mut files = BTreeSet::new();
        let mut shown = false;
        for line in body.split(';') {
            let Some((name, value)) = line.split_once(':') else {
                continue;
            };
            match name.trim().to_ascii_lowercase().as_str() {
                "font-family" => value
                    .trim()
                    .trim_matches(['"', '\''])
                    .clone_into(&mut family),
                "font-display" => shown = true,
                "src" => files.extend(value.split("url(").skip(1).filter_map(|rest| {
                    rest.split(')')
                        .next()
                        .map(|url| stem(url.trim().trim_matches(['"', '\''])))
                })),
                _ => {}
            }
        }
        let indent = body
            .strip_prefix("\r\n")
            .or_else(|| body.strip_prefix('\n'))
            .map(|rest| {
                rest.chars()
                    .take_while(|c| matches!(c, ' ' | '\t'))
                    .collect::<String>()
            });
        let embedded = body.contains("url(data:")
            || body.contains("url(\"data:")
            || body.contains("url('data:");
        if !family.is_empty() && !embedded && !family.contains(['$', '@', '{']) {
            found.push(Face {
                family,
                files,
                shown,
                open,
                indent,
                spaced: body.starts_with(' '),
            });
        }
    }
    found
}

impl Face {
    fn swap(&self, css: &str) -> Edit {
        let text = match &self.indent {
            Some(indent) => format!("{}{indent}font-display: swap;", newline(css, self.open)),
            None if self.spaced => " font-display: swap;".to_owned(),
            None => "font-display:swap;".to_owned(),
        };
        Edit {
            span: self.open..self.open,
            text,
        }
    }

    fn same(&self, other: &Self) -> bool {
        self.family == other.family
            && self.files.iter().any(|file| {
                other
                    .files
                    .iter()
                    .any(|written| file == written || file.starts_with(&format!("{written}-")))
            })
    }
}

fn is_picture(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        ["png", "jpg", "jpeg"]
            .iter()
            .any(|known| extension.eq_ignore_ascii_case(known))
    })
}

fn is_style_source(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        [
            "css", "scss", "less", "pcss", "astro", "vue", "svelte", "html",
        ]
        .iter()
        .any(|known| extension.eq_ignore_ascii_case(known))
    })
}

pub(crate) struct Assets<'a> {
    pub(crate) site: &'a Site,
    pub(crate) folder: &'a Folder,
    pub(crate) root: &'a Path,
    pub(crate) outside: Vec<PathBuf>,
}

impl Assets<'_> {
    fn note(&self, rule: &'static str, path: &Path, line: usize, message: String) -> Fix {
        Fix {
            rule,
            kind: Kind::Unsafe,
            state: State::Planned,
            file: super::display(path, self.root),
            line,
            message,
            pages: 0,
            reason: None,
        }
    }

    fn editable(&self, path: &Path) -> bool {
        matches!(self.folder, Folder::Itself(tracked) if tracked.contains(path))
    }

    fn project_files(&self, wanted: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
        crate::engine::walk(&[self.root.to_path_buf()], false)
            .into_iter()
            .filter(|entry| !entry.is_dir)
            .map(|entry| entry.path)
            .filter(|path| !self.outside.iter().any(|dir| path.starts_with(dir)))
            .filter(|path| wanted(path))
            .collect()
    }

    fn swap(&self, path: &Path, text: &str, face: &Face) -> Planned {
        let line = LineIndex::new(text).line_of(face.open) + 1;
        Planned {
            fix: self.note(
                "font-display",
                path,
                line,
                format!("add font-display: swap to {}", face.family),
            ),
            work: Work::Text(path.to_path_buf(), vec![face.swap(text)]),
            covers: BTreeSet::new(),
            group: false,
        }
    }

    pub(crate) fn font_display(&self, plan: &mut Plan) {
        let used: Vec<(PathBuf, String)> = self
            .site
            .stylesheets
            .iter()
            .filter_map(|path| {
                let text = std::fs::read_to_string(path).ok()?;
                Some((path.clone(), text))
            })
            .collect();
        match self.folder {
            Folder::Untracked => {}
            Folder::Itself(_) => {
                for (path, text) in &used {
                    if !self.editable(path) {
                        continue;
                    }
                    for face in &slow_faces(text) {
                        plan.fixes.push(self.swap(path, text, face));
                    }
                }
            }
            Folder::Built => {
                let built: Vec<Face> = used.iter().flat_map(|(_, text)| slow_faces(text)).collect();
                if built.is_empty() {
                    return;
                }
                let written: Vec<(PathBuf, String, Face)> = self
                    .project_files(is_style_source)
                    .into_iter()
                    .filter_map(|path| {
                        let text = std::fs::read_to_string(&path).ok()?;
                        (text.contains("@font-face") && !generated(&text)).then_some((path, text))
                    })
                    .flat_map(|(path, text)| {
                        faces(&text)
                            .into_iter()
                            .map(|face| (path.clone(), text.clone(), face))
                            .collect::<Vec<_>>()
                    })
                    .collect();
                for face in &built {
                    let mut same = written.iter().filter(|(_, _, other)| face.same(other));
                    if let (Some((path, text, found)), None) = (same.next(), same.next())
                        && !found.shown
                    {
                        let planned = self.swap(path, text, found);
                        if !plan.fixes.contains(&planned) {
                            plan.fixes.push(planned);
                        }
                    }
                }
            }
        }
    }

    pub(crate) fn pictures(&self, seen: &[(usize, Vec<&Detail>)], plan: &mut Plan) {
        for (path, target) in self.oversized(seen) {
            let Ok(bytes) = std::fs::read(&path) else {
                continue;
            };
            let Some(file) = self.source_of(&path, &bytes) else {
                continue;
            };
            let Some(natural) = image_size(&bytes)
                .filter(|size| u64::from(size.width) * u64::from(size.height) <= MOST_PIXELS)
            else {
                continue;
            };
            if !self.can_be_restored(&file) {
                continue;
            }
            let Some(better) = recompress(&bytes, target) else {
                continue;
            };
            let sizes = if (better.width, better.height) == (natural.width, natural.height) {
                String::new()
            } else {
                format!(
                    ", {}x{} to {}x{}",
                    natural.width, natural.height, better.width, better.height
                )
            };
            let length = |bytes: &[u8]| human_bytes(u64::try_from(bytes.len()).unwrap_or(u64::MAX));
            let note = format!(
                "{} to {}{sizes}, similarity {:.3}",
                length(&bytes),
                length(&better.bytes),
                better.similarity
            );
            plan.fixes.push(Planned {
                fix: self.note("image-size", &file, 1, note),
                work: Work::Bytes(file, better.bytes),
                covers: BTreeSet::new(),
                group: false,
            });
        }
    }

    fn can_be_restored(&self, file: &Path) -> bool {
        let name = file.to_string_lossy();
        git::succeeds(self.root, &["ls-files", "--error-unmatch", "--", &name])
            && git::succeeds(
                self.root,
                &["diff", "--quiet", "--no-ext-diff", "--", &name],
            )
    }

    fn mentioned_outside_pages(&self, name: &str) -> bool {
        self.site.folder.as_deref().is_none_or(|folder| {
            site_files(folder, &StaticConfig::default())
                .unwrap_or_default()
                .iter()
                .filter(|path| !is_html(path) && !is_picture(path))
                .any(|path| {
                    std::fs::read(path).map_or(true, |bytes| {
                        memchr::memmem::find(&bytes, name.as_bytes()).is_some()
                    })
                })
        })
    }

    fn source_of(&self, path: &Path, bytes: &[u8]) -> Option<PathBuf> {
        match self.folder {
            Folder::Itself(_) => self.editable(path).then(|| path.to_path_buf()),
            Folder::Untracked => None,
            Folder::Built => {
                let extension = path.extension()?.to_ascii_lowercase();
                let length = u64::try_from(bytes.len()).ok()?;
                let mut same = self
                    .project_files(|other| {
                        other
                            .extension()
                            .is_some_and(|other| other.eq_ignore_ascii_case(&extension))
                            && std::fs::metadata(other).is_ok_and(|meta| meta.len() == length)
                    })
                    .into_iter()
                    .filter(|other| std::fs::read(other).is_ok_and(|other| other == bytes));
                match (same.next(), same.next()) {
                    (Some(only), None) => Some(only),
                    _ => None,
                }
            }
        }
    }

    fn oversized(&self, seen: &[(usize, Vec<&Detail>)]) -> BTreeMap<PathBuf, Option<ImageSize>> {
        let mut found = BTreeMap::new();
        for (_, details) in seen {
            for failure in details.iter().flat_map(|detail| &detail.failures) {
                if failure.audit != "image-delivery-insight" {
                    continue;
                }
                for url in failure.spots.iter().filter_map(|spot| spot.url.as_deref()) {
                    let Some(file) = self.file_of(url) else {
                        continue;
                    };
                    if is_picture(&file) && !found.contains_key(&file) {
                        let target = self.needed(&file, seen);
                        _ = found.insert(file, target);
                    }
                }
            }
        }
        found
    }

    fn file_of(&self, url: &str) -> Option<PathBuf> {
        let url = url::Url::parse(url).ok()?;
        (url.host_str() == Some("127.0.0.1"))
            .then(|| super::serve::resolve(self.site.folder.as_deref()?, url.path()))
            .flatten()
    }

    fn needed(&self, file: &Path, seen: &[(usize, Vec<&Detail>)]) -> Option<ImageSize> {
        let natural = image_size(&std::fs::read(file).ok()?)?;
        let name = file.file_name()?.to_string_lossy().into_owned();
        let plain = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.');
        if !name.bytes().all(plain) || self.mentioned_outside_pages(&name) {
            return None;
        }
        let measured: BTreeSet<usize> = seen
            .iter()
            .filter(|(_, details)| details.len() > 1 && details.iter().all(|one| one.complete))
            .map(|(page, _)| *page)
            .collect();
        let mut fixed = true;
        for (index, entry) in self.site.pages.iter().enumerate() {
            if entry.page.styles.mentions(&name)
                || entry.scripts.iter().any(|script| script.contains(&name))
            {
                return None;
            }
            for element in entry.page.elements() {
                for (attribute, value) in attributes(&element) {
                    if !value.contains(&name) {
                        continue;
                    }
                    if attribute != "src"
                        || element.value().name() != "img"
                        || !measured.contains(&index)
                    {
                        return None;
                    }
                    fixed &= element
                        .attr("width")
                        .is_some_and(|width| width.trim().parse::<u32>().is_ok())
                        && entry.page.styles.values(&element, "width").is_empty();
                }
            }
        }
        let (mut width, mut height) = (0.0_f64, 0.0_f64);
        for detail in seen.iter().flat_map(|(_, details)| details) {
            for image in &detail.images {
                let same = self.file_of(&image.url).is_some_and(|path| path == file);
                if same {
                    if image.css || image.width <= 0.0 || image.height <= 0.0 {
                        return None;
                    }
                    width = width.max(image.width * detail.pixel_ratio.max(DENSEST));
                    height = height.max(image.height * detail.pixel_ratio.max(DENSEST));
                }
            }
        }
        if width <= 0.0 {
            return None;
        }
        if !fixed && width < ROOM {
            height *= ROOM / width;
            width = ROOM;
        }
        if width >= f64::from(natural.width) || height >= f64::from(natural.height) {
            return None;
        }
        Some(ImageSize {
            width: whole(width),
            height: whole(height),
        })
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "smaller than an image side that is a u32"
)]
const fn whole(value: f64) -> u32 {
    value.ceil() as u32
}

#[cfg(test)]
mod tests {
    use super::{Edit, faces, slow_faces};

    #[test]
    fn icon_fonts_comments_and_generated_files_are_left_out() {
        let face = "@font-face{font-family:Acme;src:url(acme.woff2)}";
        let count = |css: &str| slow_faces(css).len();
        assert_eq!(count(face), 1, "text");
        assert_eq!(count(&format!("/* {face} */")), 0, "comment");
        assert_eq!(count(&format!("/* @generated */{face}")), 0, "generated");
        assert_eq!(
            count(&format!("{face} .star:before{{content:'\\e900'}}")),
            0,
            "icons"
        );
        let both = format!(
            "{face}@font-face{{font-family:Icons;src:url(i.woff)}}.star:before{{content:\"\\f101\"}}"
        );
        assert_eq!(count(&both), 1, "the other font draws the icons");
    }

    #[test]
    fn font_faces_and_where_the_line_goes() {
        let css = "@font-face {\n  font-family: \"Inter\";\n  src: url('../fonts/Inter.woff2') format('woff2');\n}\n@font-face{font-family:X;src:url(x-a1b2c3.woff);font-display:block}";
        let found = faces(css);
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[0].family, "Inter", "family");
        assert!(!found[0].shown && found[1].shown, "display");
        assert_eq!(
            found[0].swap(css),
            Edit {
                span: 12..12,
                text: "\n  font-display: swap;".to_owned()
            },
            "edit"
        );
        assert!(
            faces("@font-face{font-family:X;src:url(data:font/woff;base64,AA==)}").is_empty(),
            "a font inside the stylesheet"
        );
        let minified = faces("@font-face{font-family:X;src:url(x-a1b2c3.woff)}");
        assert_eq!(minified[0].swap("").text, "font-display:swap;", "minified");
        assert!(
            minified[0].same(&faces("@font-face { font-family: 'X'; src: url(./x.woff) }")[0]),
            "hashed"
        );
    }
}

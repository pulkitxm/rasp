use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::{Path, PathBuf};

use scraper::Selector;

use super::edit::{Edit, newline};
use super::origin::Nature;
use super::page::{asks_for_swap, automatic_display, google_styles};
use super::plan::{Cure, Fix, Kept, Plan, Planned};
use super::remedies::Kind;
use super::remedies::PINNED;
use super::site::Site;
use super::sources::{Place, Projects, generated, installed};
use super::styles::string_end;
use super::tags::front_matter_end;
use crate::audit::discover::relative;
use crate::diagnostic::LineIndex;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Face {
    family: String,
    files: BTreeSet<String>,
    shown: bool,
    open: usize,
    indent: Option<String>,
    spaced: bool,
    stays: Option<&'static str>,
    asks: Option<&'static str>,
    automatic: Option<Range<usize>>,
    imported: bool,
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

pub(crate) fn without_comments(css: &str) -> String {
    let bytes = css.as_bytes();
    let mut out = String::with_capacity(css.len());
    let mut from = 0;
    let mut at = 0;
    while let Some(byte) = bytes.get(at) {
        let rest = bytes.get(at..).unwrap_or_default();
        match byte {
            b'"' | b'\'' => at = string_end(bytes, at),
            b'\\' => at += 2,
            b'(' if at >= 3
                && bytes
                    .get(at - 3..at)
                    .is_some_and(|name| name.eq_ignore_ascii_case(b"url")) =>
            {
                let quoted = rest
                    .iter()
                    .skip(1)
                    .find(|byte| !byte.is_ascii_whitespace())
                    .is_some_and(|byte| matches!(byte, b'"' | b'\''));
                at += if quoted {
                    1
                } else {
                    rest.iter()
                        .position(|byte| *byte == b')')
                        .unwrap_or(rest.len())
                };
            }
            b'/' if rest.starts_with(b"/*") => {
                out.push_str(css.get(from..at).unwrap_or_default());
                let end = css
                    .get(at + 2..)
                    .and_then(|rest| rest.find("*/"))
                    .map_or(css.len(), |end| at + 2 + end + 2);
                out.extend(std::iter::repeat_n(' ', end - at));
                at = end;
                from = end;
            }
            _ => at += 1,
        }
    }
    out.push_str(css.get(from..).unwrap_or_default());
    out
}

const FOREIGN: &str = "its file is not valid UTF-8";
const ICON_FONT: &str = "an icon font would show its letters while it loads";
const GENERATED: &str = "its stylesheet says that it is generated";

#[derive(Debug, Default)]
struct FontUses {
    names: Vec<(String, String)>,
    rules: Vec<(String, String)>,
}

impl FontUses {
    fn of(css: &str) -> Self {
        let lower = css.to_ascii_lowercase();
        let names = lower
            .split([';', '{', '}'])
            .filter_map(|piece| piece.split_once(':'))
            .filter(|(name, _)| name.trim().starts_with("--"))
            .map(|(name, value)| (format!("var({}", name.trim()), value.to_owned()))
            .collect();
        let rules = css
            .split('}')
            .filter_map(|piece| piece.rsplit_once('{'))
            .filter(|(selector, _)| !selector.to_ascii_lowercase().contains("@font-face"))
            .map(|(selector, body)| (selector.to_owned(), body.to_ascii_lowercase()))
            .filter(|(_, body)| body.contains("font"))
            .collect();
        Self { names, rules }
    }

    fn rules_for(&self, family: &str) -> impl Iterator<Item = &(String, String)> {
        let family = family.to_ascii_lowercase();
        let mut names: Vec<String> = self
            .names
            .iter()
            .filter(|(_, value)| value.contains(&family))
            .map(|(name, _)| name.clone())
            .collect();
        names.push(family);
        self.rules
            .iter()
            .filter(move |(_, body)| sets_family(body, &names))
    }
}

fn sets_family(body: &str, names: &[String]) -> bool {
    body.split(';').any(|line| {
        line.split_once(':').is_some_and(|(name, value)| {
            matches!(name.trim(), "font" | "font-family")
                && names.iter().any(|name| value.contains(name.as_str()))
        })
    })
}

fn only_for_icons(fonts: &FontUses, family: &str) -> bool {
    let mut used = false;
    for (selector, body) in fonts.rules_for(family) {
        used = true;
        let icons = body.contains("liga")
            || selector.to_ascii_lowercase().split(',').all(|part| {
                part.split_whitespace().last().is_some_and(|last| {
                    [":before", ":after", "icon", "glyph", "symbol", "[class"]
                        .iter()
                        .any(|mark| last.contains(mark))
                })
            });
        if !icons {
            return false;
        }
    }
    used
}

fn draws_icons(css: &str) -> bool {
    css.split("content:").skip(1).any(|rest| {
        let inside = rest.trim_start().strip_prefix(['"', '\'']);
        if inside
            .is_some_and(|inside| inside.starts_with(|c| ('\u{e000}'..='\u{f8ff}').contains(&c)))
        {
            return true;
        }
        inside
            .and_then(|rest| rest.strip_prefix('\\'))
            .and_then(|rest| rest.get(..4))
            .is_some_and(|code| {
                code.starts_with(['e', 'E', 'f', 'F'])
                    && code.chars().all(|c| c.is_ascii_hexdigit())
            })
    })
}

fn slow_faces(css: &str, all: &FontUses) -> Vec<Face> {
    let found = faces(css);
    let named = found
        .iter()
        .any(|face| !face.imported && names_icons(&face.family));
    let drawn = draws_icons(css) && !named;
    let made = generated(css);
    let mut icons: BTreeMap<String, bool> = BTreeMap::new();
    found
        .into_iter()
        .filter(|face| !face.shown)
        .map(|face| {
            let icon = *icons.entry(face.family.clone()).or_insert_with(|| {
                names_icons(&face.family)
                    || (!face.imported && (drawn || only_for_icons(all, &face.family)))
            });
            let stays = if made {
                Some(GENERATED)
            } else {
                icon.then_some(ICON_FONT)
            };
            Face { stays, ..face }
        })
        .collect()
}

fn without_strings(css: &str) -> String {
    let bytes = css.as_bytes();
    let mut out = String::with_capacity(css.len());
    let (mut from, mut at) = (0, 0);
    while let Some(byte) = bytes.get(at) {
        match byte {
            b'"' | b'\'' => {
                out.push_str(css.get(from..at).unwrap_or_default());
                let end = string_end(bytes, at);
                out.extend(std::iter::repeat_n(' ', end - at));
                at = end;
                from = end;
            }
            b'\\' => at += 2,
            _ => at += 1,
        }
    }
    out.push_str(css.get(from..).unwrap_or_default());
    out
}

fn faces(css: &str) -> Vec<Face> {
    let original = css;
    let css = without_comments(css);
    let css = css.as_str();
    let lower = css.to_ascii_lowercase();
    let mut found = Vec::new();
    let bare = without_strings(&without_line_comments(&lower));
    for (at, _) in bare.match_indices("@font-face") {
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
        let mut automatic = None;
        let mut next = open;
        for line in body.split(';') {
            let start = next;
            next += line.len() + 1;
            let Some((name, value)) = line.split_once(':') else {
                continue;
            };
            match name.trim().to_ascii_lowercase().as_str() {
                "font-family" => value
                    .trim()
                    .trim_matches(['"', '\''])
                    .clone_into(&mut family),
                "font-display" if value.trim().eq_ignore_ascii_case("auto") => {
                    let from = start + line.len() - value.trim_start().len();
                    automatic = Some(from..from + value.trim().len());
                }
                "font-display" => shown = true,
                "src" => files.extend(value.split("url(").skip(1).filter_map(|rest| {
                    rest.split(')')
                        .next()
                        .map(|url| stem(url.trim().trim_matches(['"', '\''])))
                })),
                _ => {}
            }
        }
        let written = original.get(open..).unwrap_or_default();
        let indent = written
            .strip_prefix("\r\n")
            .or_else(|| written.strip_prefix('\n'))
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
                spaced: written.starts_with(' '),
                stays: None,
                asks: None,
                automatic: automatic.filter(|_| !shown),
                imported: false,
            });
        }
    }
    found.extend(imports(css, &lower, &bare));
    found
}

fn loads_fonts(text: &str) -> bool {
    let text = text.to_ascii_lowercase();
    text.contains("@font-face") || text.contains("fonts.googleapis.com/css")
}

fn without_line_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    for line in css.split_inclusive('\n') {
        let comment = line.match_indices("//").map(|(at, _)| at).find(|at| {
            let before = line.get(..*at).unwrap_or_default();
            let code = before.trim_end();
            code.is_empty() || code.len() < before.len() && code.ends_with([';', '{', '}'])
        });
        let end = line.trim_end_matches(['\r', '\n']).len();
        let from = comment.unwrap_or(end);
        out.push_str(line.get(..from).unwrap_or_default());
        out.extend(std::iter::repeat_n(' ', end.saturating_sub(from)));
        out.push_str(line.get(end..).unwrap_or_default());
    }
    out
}

fn families(query: &str) -> String {
    let decoded = percent_encoding::percent_decode_str(query).decode_utf8_lossy();
    decoded
        .split(['?', '&'])
        .filter_map(|part| part.strip_prefix("family="))
        .flat_map(|names| names.split('|'))
        .filter_map(|name| name.split(':').next())
        .map(|name| name.replace('+', " "))
        .collect::<Vec<_>>()
        .join(", ")
}

fn imports(css: &str, lower: &str, bare: &str) -> Vec<Face> {
    let marks = ['"', '\''];
    bare.match_indices("@import")
        .filter_map(|(at, name)| {
            let start = at + name.len();
            let rest = lower.get(start..)?;
            let inner = rest.trim_start();
            let inner = inner.strip_prefix("url(").unwrap_or(inner).trim_start();
            let mark = inner.chars().next().filter(|c| marks.contains(c));
            let inner = mark
                .and_then(|mark| inner.strip_prefix(mark))
                .unwrap_or(inner);
            let from = start + rest.len() - inner.len();
            let length = inner.find(|c: char| {
                mark.map_or_else(|| c.is_whitespace() || c == ')', |mark| c == mark)
            })?;
            let address = css.get(from..from + length)?.trim_end();
            let more = google_styles(address)?;
            let automatic = automatic_display(address);
            (!address.contains(['$', '{', '#', '\\', '\n'])).then(|| Face {
                family: format!("Google Fonts {}", families(&more.replace("&amp;", "&"))),
                files: BTreeSet::from([more.to_owned()]),
                shown: more.contains("display=") && automatic.is_none(),
                open: from + address.len(),
                indent: None,
                spaced: false,
                stays: None,
                asks: asks_for_swap(address),
                automatic: automatic.map(|span| from + span.start..from + span.end),
                imported: true,
            })
        })
        .collect()
}

impl Face {
    fn swap(&self, css: &str) -> Edit {
        if let Some(span) = &self.automatic {
            return Edit {
                span: span.clone(),
                text: "swap".to_owned(),
            };
        }
        if let Some(more) = self.asks {
            return Edit {
                span: self.open..self.open,
                text: more.to_owned(),
            };
        }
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

pub(super) fn is_style_source(path: &Path) -> bool {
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
    pub(crate) root: &'a Path,
    pub(crate) only: Option<&'a BTreeSet<PathBuf>>,
}

fn read(path: &Path) -> Option<String> {
    String::from_utf8(rasp_write::read_disk(path).ok()?).ok()
}

fn is_plain_title(tag: &str) -> bool {
    tag.starts_with("<title")
        && tag
            .split_once('>')
            .is_some_and(|(tag, _)| !tag.ends_with('/'))
}

pub(super) fn only_styles<'a>(path: &Path, text: &'a str) -> Cow<'a, str> {
    if !is_markup(path) {
        return Cow::Borrowed(text);
    }
    let mut kept = vec![b' '; text.len()];
    let lower = text.to_ascii_lowercase();
    let mut at = front_matter_end(text);
    let after = |from: usize, word: &str| {
        lower
            .get(from..)
            .and_then(|rest| rest.find(word))
            .map_or(lower.len(), |found| from + found)
    };
    while let Some(open) = lower
        .get(at..)
        .and_then(|rest| rest.find('<'))
        .map(|found| at + found)
    {
        let rest = lower.get(open..).unwrap_or_default();
        let is = |name: &str| {
            rest.strip_prefix(name).is_some_and(|rest| {
                rest.starts_with(|c: char| c.is_whitespace() || matches!(c, '>' | '/'))
            })
        };
        if rest.starts_with("<!--") {
            at = after(open + 4, "-->");
        } else if is("<script") {
            at = after(open, "</script");
        } else if is("<textarea") {
            at = after(open, "</textarea");
        } else if is("<title") && is_plain_title(text.get(open..).unwrap_or_default()) {
            at = after(open, "</title");
        } else if is("<style") {
            let start = after(open, ">");
            let end = after(start, "</style");
            if let (Some(to), Some(from)) =
                (kept.get_mut(start..end), text.as_bytes().get(start..end))
            {
                to.copy_from_slice(from);
            }
            at = end;
        } else {
            at = open;
        }
        at = (at + 1).min(lower.len());
    }
    Cow::Owned(String::from_utf8(kept).unwrap_or_default())
}

fn is_markup(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        ["html", "htm", "astro", "vue", "svelte"]
            .iter()
            .any(|known| extension.eq_ignore_ascii_case(known))
    })
}

fn swap(path: &Path, shown: &str, (text, lines): (&str, &LineIndex), face: &Face) -> Planned {
    Planned {
        fix: Fix {
            rule: "font-display",
            kind: Kind::Safe,
            file: shown.to_owned(),
            line: lines.line_of(face.open) + 1,
            message: if face.automatic.is_some() {
                format!("swap the font in instead of auto: {}", face.family)
            } else if face.asks.is_some() {
                format!("ask for display=swap: {}", face.family)
            } else {
                format!("add font-display: swap to {}", face.family)
            },
            pages: 0,
        },
        path: path.to_path_buf(),
        edits: vec![face.swap(text)],
        covers: BTreeSet::new(),
        cure: Cure::Font(face.family.clone()),
        group: false,
        why: "",
        swap: None,
    }
}

fn is_symbol(text: &str) -> bool {
    let text = text.trim();
    text.is_empty()
        || text.contains(|c| ('\u{e000}'..='\u{f8ff}').contains(&c))
        || text
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn only_classes(uses: &FontUses, family: &str) -> Option<Selector> {
    let mut found: Vec<&str> = Vec::new();
    for (selector, _) in uses.rules_for(family) {
        let selector = selector.rsplit([';', '{']).next().unwrap_or_default();
        for part in selector.split(',') {
            let last = part.split_whitespace().last().unwrap_or_default();
            if !last.starts_with('.') {
                return None;
            }
            let part = part.trim();
            let whole = ["::before", "::after", ":before", ":after"]
                .iter()
                .find_map(|drawn| part.strip_suffix(drawn));
            found.push(whole.unwrap_or(part));
        }
    }
    Selector::parse(&found.join(",")).ok()
}

impl Assets<'_> {
    fn draws_symbols(&self, uses: &FontUses, family: &str) -> bool {
        only_classes(uses, family).is_some_and(|selector| {
            self.site.pages.iter().any(|entry| {
                entry.page.elements().any(|element| {
                    matches!(element.value().name(), "i" | "span")
                        && selector.matches(&element)
                        && is_symbol(&element.text().collect::<String>())
                })
            })
        })
    }

    fn all_styles(&self) -> String {
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        for entry in &self.site.pages {
            seen.extend(
                entry
                    .page
                    .styles
                    .texts()
                    .map(String::as_str)
                    .filter(|text| text.contains("font")),
            );
        }
        seen.into_iter().collect::<Vec<_>>().join("\n")
    }

    fn styles(&self) -> Vec<(PathBuf, String, Vec<Face>)> {
        let mut paths = self.site.stylesheets.clone();
        paths.extend(
            self.site
                .pages
                .iter()
                .filter(|entry| {
                    (entry.examined || entry.foreign) && loads_fonts(&entry.page.source)
                })
                .map(|entry| entry.path.clone()),
        );
        let all = FontUses::of(&self.all_styles());
        paths
            .into_iter()
            .filter(|path| self.only.is_none_or(|only| only.contains(path)))
            .filter_map(|path| {
                let bytes = rasp_write::read_disk(&path).ok()?;
                let foreign = std::str::from_utf8(&bytes).is_err();
                let mut text = String::from_utf8_lossy(&bytes).into_owned();
                if foreign {
                    text = text.replace('\0', "");
                }
                let slow = if loads_fonts(&text) {
                    let css = only_styles(&path, &text);
                    let mut symbols: BTreeMap<String, bool> = BTreeMap::new();
                    let mut slow = slow_faces(&css, &all);
                    for face in slow.iter_mut().filter(|face| face.stays.is_none()) {
                        if *symbols
                            .entry(face.family.clone())
                            .or_insert_with(|| self.draws_symbols(&all, &face.family))
                        {
                            face.stays = Some(ICON_FONT);
                        }
                    }
                    for face in slow.iter_mut().filter(|_| foreign) {
                        face.stays = Some(FOREIGN);
                    }
                    slow
                } else {
                    Vec::new()
                };
                (!slow.is_empty()).then_some((path, text, slow))
            })
            .collect()
    }

    pub(crate) fn slow_families(&self) -> BTreeMap<String, usize> {
        let mut families = BTreeMap::new();
        let slow = self.styles().into_iter().flat_map(|(_, _, slow)| slow);
        for face in slow.filter(|face| face.stays.is_none()) {
            *families.entry(face.family).or_default() += 1;
        }
        families
    }

    fn nature(&self, path: &Path) -> Option<&Nature> {
        self.site
            .homes
            .iter()
            .filter(|home| path.starts_with(&home.folder.dir))
            .max_by_key(|home| home.folder.dir.as_os_str().len())
            .map(|home| &home.nature)
    }

    fn written(&self) -> Vec<(PathBuf, String, Vec<Face>)> {
        let paths: Vec<PathBuf> = crate::engine::walk(&[self.root.to_path_buf()], false)
            .into_iter()
            .filter(|entry| !entry.is_dir)
            .map(|entry| entry.path)
            .collect();
        let homes = self.site.homes.iter();
        let folders: Vec<&Path> = homes.map(|home| home.folder.dir.as_path()).collect();
        let projects = Projects::of(self.root, &folders, &paths);
        paths
            .into_iter()
            .filter(|path| is_style_source(path) && projects.has(path))
            .filter(|path| !matches!(self.nature(path), Some(Nature::Built | Nature::Untracked)))
            .filter_map(|path| {
                let text = read(&path)?;
                (loads_fonts(&text) && !generated(&text)).then(|| {
                    let found = faces(&only_styles(&path, &text));
                    (path, text, found)
                })
            })
            .collect()
    }

    pub(crate) fn font_display(&self, plan: &mut Plan) {
        let mut built: Vec<Face> = Vec::new();
        let pinned = self.site.pinned();
        for (path, text, slow) in self.styles() {
            let (stay, slow): (Vec<Face>, Vec<Face>) =
                slow.into_iter().partition(|face| face.stays.is_some());
            for face in stay {
                leave(
                    plan,
                    &face.family,
                    face.stays.unwrap_or_default(),
                    Vec::new(),
                );
            }
            if pinned.contains(&path) {
                for face in slow {
                    leave(plan, &face.family, PINNED, Vec::new());
                }
                continue;
            }
            match self.nature(&path) {
                Some(Nature::Built) => built.extend(slow),
                Some(Nature::Itself(tracked)) if tracked.contains(&path) => {
                    let homes = self.site.homes.iter();
                    let reason = homes
                        .filter(|home| path.starts_with(&home.folder.dir))
                        .find_map(|home| {
                            installed(&path, &home.folder.dir, self.site.vendored).or_else(|| {
                                home.maker_of(&path)
                                    .map(|maker| format!("its stylesheet stays as it is: {maker}"))
                            })
                        });
                    if let Some(reason) = reason {
                        for face in slow {
                            leave(plan, &face.family, &reason, Vec::new());
                        }
                    } else {
                        self.add(plan, &path, &text, &slow);
                    }
                }
                _ => {
                    for face in slow {
                        leave(
                            plan,
                            &face.family,
                            "its stylesheet is not in git",
                            Vec::new(),
                        );
                    }
                }
            }
        }
        if built.is_empty() {
            return;
        }
        let written = self.written();
        for face in &built {
            let same: Vec<_> = written
                .iter()
                .flat_map(|(path, text, faces)| faces.iter().map(move |face| (path, text, face)))
                .filter(|(_, _, other)| face.same(other))
                .collect();
            match same.as_slice() {
                [(path, text, found)] if !found.shown => {
                    self.add(plan, path, text, std::slice::from_ref(*found));
                }
                [] => leave(
                    plan,
                    &face.family,
                    "rasp did not find the source of its @font-face",
                    Vec::new(),
                ),
                [_] => leave(
                    plan,
                    &face.family,
                    "the source already has it; build the site again",
                    Vec::new(),
                ),
                many => leave(
                    plan,
                    &face.family,
                    "more than one @font-face in the source looks like this one",
                    many.iter()
                        .map(|(path, text, face)| Place {
                            file: relative(path, self.root),
                            line: LineIndex::new(text).line_of(face.open) + 1,
                        })
                        .collect(),
                ),
            }
        }
    }

    fn add(&self, plan: &mut Plan, path: &Path, text: &str, faces: &[Face]) {
        let shown = relative(path, self.root);
        let lines = LineIndex::new(text);
        for face in faces {
            let planned = swap(path, &shown, (text, &lines), face);
            if !plan.fixes.contains(&planned) {
                plan.fixes.push(planned);
            }
        }
        _ = plan
            .texts
            .entry(path.to_path_buf())
            .or_insert_with(|| text.to_owned());
    }
}

fn leave(plan: &mut Plan, family: &str, reason: &str, places: Vec<Place>) {
    let kept = Kept {
        fix: "font-display",
        page: None,
        about: None,
        reason: format!("{family}: {reason}"),
        places,
    };
    if !plan.kept.contains(&kept) {
        plan.kept.push(kept);
    }
}

pub(crate) fn names_icons(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    [
        "barcode",
        "icon",
        "awesome",
        "glyph",
        "symbol",
        "fa-",
        "feather",
        "dashicons",
        "emoji",
        "icomoon",
        "fontello",
        "socialico",
        "zocial",
        "entypo",
        "themify",
        "etmodules",
        "et-line",
        "linea",
        "simple-line",
        "pe-7",
        "slick",
        "swiper",
        "mdi",
        "typicon",
        "video-js",
        "videojs",
        "woocommerce",
        "revolution",
    ]
    .iter()
    .any(|name| lower.contains(name))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{Edit, FontUses, faces, only_styles, slow_faces};

    #[test]
    fn only_a_style_element_holds_css() {
        let face = "@font-face{font-family:X;src:url(x.woff2)}";
        for (name, before, after, found) in [
            ("a.html", "<style media=all>", "</style>", 1),
            (
                "a.astro",
                "---\nconst a = \"<style>\";\n---\n<style>ü",
                "</style>",
                1,
            ),
            ("a.css", "", "", 1),
            ("a.html", "<code>", "</code>", 0),
            ("a.html", "<!-- <style>", "</style> -->", 0),
            ("a.html", "<script>x = '<style>", "</style>'</script>", 0),
            ("a.html", "<styled>", "</styled>", 0),
        ] {
            let text = format!("{before}{face}{after}<p>ü</p>");
            let css = only_styles(Path::new(name), &text);
            assert_eq!(css.len(), text.len(), "{text}");
            assert_eq!(faces(&css).len(), found, "{text}");
        }
    }

    #[test]
    fn icon_fonts_comments_and_generated_files_are_left_out() {
        let face = "@font-face{font-family:Acme;src:url(acme.woff2)}";
        let count = |css: &str| {
            slow_faces(css, &FontUses::of(css))
                .iter()
                .filter(|face| face.stays.is_none())
                .count()
        };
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

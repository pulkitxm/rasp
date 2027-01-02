use std::borrow::Cow;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use globset::{Glob, GlobSet, GlobSetBuilder};
use rayon::prelude::*;
use scraper::{ElementRef, Html};

use super::config::{Bytes, StaticConfig};
use super::fix::page::{in_svg, is_always_on, runs_as_script};
use super::markup;
use super::pages::PathGlobs;
use super::serve::below;
use crate::diagnostic::{Diagnostic, Severity};

pub(crate) const RULES: [(&str, Severity, &str); 11] = [
    (
        "image-alt",
        Severity::Error,
        "Every <img> needs an alt attribute; use alt=\"\" for decorative images",
    ),
    (
        "html-lang",
        Severity::Error,
        "The <html> element needs a lang attribute so screen readers pick the right voice",
    ),
    (
        "meta-viewport",
        Severity::Error,
        "Pages need <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">",
    ),
    (
        "viewport-zoom",
        Severity::Warn,
        "The viewport must not disable zooming with user-scalable=no or maximum-scale below 5",
    ),
    (
        "document-title",
        Severity::Error,
        "Pages need a non-empty <title>",
    ),
    (
        "render-blocking-script",
        Severity::Warn,
        "Scripts in <head> without async, defer or type=module block the first paint",
    ),
    (
        "render-blocking-css",
        Severity::Warn,
        "Stylesheets in <head> block the first paint; keep the blocking CSS under the limit",
    ),
    (
        "image-dimensions",
        Severity::Warn,
        "Give <img> explicit width and height attributes so the layout does not shift",
    ),
    (
        "large-asset",
        Severity::Warn,
        "Assets above the per-type size limit slow every visit",
    ),
    (
        super::discover::MISSING,
        Severity::Error,
        "Every entry of the sitemap must be the URL of a page that exists",
    ),
    (
        super::discover::UNLISTED,
        Severity::Warn,
        "Pages the sitemap leaves out are found later or never by search engines",
    ),
];

pub(crate) fn rule_description(rule: &str) -> Option<&'static str> {
    RULES
        .iter()
        .find(|(id, _, _)| *id == rule)
        .map(|(_, _, text)| *text)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AssetKind {
    Image,
    Script,
    Stylesheet,
    Font,
    Other,
}

impl AssetKind {
    fn of(path: &Path) -> Option<Self> {
        let extension = path.extension()?.to_string_lossy().to_ascii_lowercase();
        Some(match extension.as_str() {
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "svg" | "ico" | "bmp" => Self::Image,
            "js" | "mjs" | "cjs" => Self::Script,
            "css" => Self::Stylesheet,
            "woff" | "woff2" | "ttf" | "otf" | "eot" => Self::Font,
            "map" => return None,
            _ => Self::Other,
        })
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Script => "script",
            Self::Stylesheet => "stylesheet",
            Self::Font => "font",
            Self::Other => "other",
        }
    }

    const fn limit(self, config: &StaticConfig) -> Bytes {
        match self {
            Self::Image => config.limits.image,
            Self::Script => config.limits.script,
            Self::Stylesheet => config.limits.stylesheet,
            Self::Font => config.limits.font,
            Self::Other => config.limits.other,
        }
    }
}

pub(crate) fn human_bytes(bytes: u64) -> String {
    #[expect(
        clippy::cast_precision_loss,
        reason = "display only, sizes are far below 2^52"
    )]
    let value = bytes as f64;
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", value / 1024.0 / 1024.0)
    } else if bytes >= 1024 {
        format!("{:.1} KB", value / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

pub(crate) fn printable(text: String) -> String {
    let hidden = |c: char| c.is_control() && c != '\n' && c != '\t';
    if text.contains(hidden) {
        text.replace(hidden, "\u{fffd}")
    } else {
        text
    }
}

pub(crate) fn finding(
    config: &StaticConfig,
    path: &str,
    rule: &str,
    line: usize,
    message: String,
) -> Option<Diagnostic> {
    let default = RULES
        .iter()
        .find(|(id, _, _)| *id == rule)
        .map_or(Severity::Warn, |(_, severity, _)| *severity);
    let severity = config.rules.get(rule).copied().unwrap_or(default);
    (severity != Severity::Off).then(|| Diagnostic {
        rule: rule.into(),
        severity,
        path: printable(path.to_owned()).into(),
        line,
        column: 1,
        end_line: line,
        end_column: 1,
        message: printable(message).into(),
        source: None,
        fixable: false,
        unsafe_fix: false,
    })
}

struct Emitter<'a> {
    config: &'a StaticConfig,
    path: &'a str,
    out: Vec<Diagnostic>,
}

impl Emitter<'_> {
    fn emit(&mut self, rule: &str, line: usize, message: String) {
        self.out
            .extend(finding(self.config, self.path, rule, line, message));
    }
}

struct Lines {
    tags: Vec<Option<markup::Tag>>,
    next: usize,
}

impl Lines {
    fn of(source: &str, tag: &str) -> Self {
        let tags = markup::parsed_tags(source, &|name| name == tag);
        Self {
            tags: tags.into_iter().map(Some).collect(),
            next: 0,
        }
    }

    fn line(&mut self, element: &ElementRef<'_>) -> usize {
        const FAR: usize = 200;
        while self.tags.get(self.next).is_some_and(Option::is_none) {
            self.next += 1;
        }
        let left = self.tags.get_mut(self.next..).unwrap_or_default();
        let is_same = |tag: &markup::Tag| {
            let attributes = || element.value().attrs();
            attributes().count() == tag.attributes.len()
                && attributes().all(|(name, value)| tag.get(name) == Some(value))
        };
        let same = left
            .iter()
            .take(FAR)
            .position(|tag| tag.as_ref().is_some_and(is_same));
        left.get_mut(same.unwrap_or(0))
            .and_then(Option::take)
            .map_or(1, |tag| tag.line)
    }
}

fn tag_lines(source: &str, tag: &str) -> Vec<usize> {
    markup::parsed_tags(source, &|name| name == tag)
        .into_iter()
        .map(|tag| tag.line)
        .collect()
}

fn elements<'a>(document: &'a Html, tag: &'a str) -> impl Iterator<Item = ElementRef<'a>> {
    document
        .root_element()
        .descendants()
        .filter_map(ElementRef::wrap)
        .filter(move |element| element.value().name() == tag)
}

fn attr<'a>(element: &ElementRef<'a>, name: &str) -> Option<&'a str> {
    element.value().attr(name)
}

fn in_head(element: &ElementRef<'_>) -> bool {
    element
        .ancestors()
        .filter_map(ElementRef::wrap)
        .any(|parent| parent.value().name() == "head")
}

fn is_for_screens(media: &str) -> bool {
    let media = media.to_ascii_lowercase();
    media.trim().is_empty()
        || media.split(',').any(|query| {
            let words: Vec<&str> = query.split_ascii_whitespace().collect();
            match words.as_slice() {
                ["only", kind] | [kind] => matches!(*kind, "all" | "screen"),
                ["not", kind] => matches!(*kind, "print" | "speech" | "tty" | "tv"),
                _ => false,
            }
        })
}

pub(crate) fn viewport_parts(content: &str) -> Vec<String> {
    let pieces: Vec<&str> = content.split('=').map(str::trim).collect();
    pieces
        .join("=")
        .split(|c: char| c.is_whitespace() || matches!(c, ',' | ';'))
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}

pub(crate) fn blocks_zoom(content: &str) -> bool {
    viewport_parts(content).iter().any(|part| {
        matches!(part.as_str(), "user-scalable=no" | "user-scalable=0")
            || part
                .strip_prefix("maximum-scale=")
                .and_then(|scale| scale.parse::<f64>().ok())
                .is_some_and(|scale| scale < 5.0)
    })
}

pub(crate) fn exempt_from_alt(element: &ElementRef<'_>) -> bool {
    matches!(attr(element, "role"), Some("presentation" | "none"))
        || attr(element, "aria-hidden") == Some("true")
        || attr(element, "aria-label").is_some_and(|label| !label.trim().is_empty())
        || attr(element, "aria-labelledby").is_some()
}

pub(crate) fn audit_html(
    path: &str,
    source: &str,
    config: &StaticConfig,
    resolve: &dyn Fn(&str) -> Option<u64>,
) -> Vec<Diagnostic> {
    let mut emitter = Emitter {
        config,
        path,
        out: Vec::new(),
    };
    let document = Html::parse_document(source);
    if markup::is_document(source) && markup::kind(source, path) != markup::Kind::Redirect {
        document_rules(&mut emitter, &document, source);
    }
    image_rules(&mut emitter, &document, source);
    blocking_rules(&mut emitter, &document, source, resolve);
    emitter.out
}

fn document_rules(emitter: &mut Emitter<'_>, document: &Html, source: &str) {
    let html_line = tag_lines(source, "html").first().copied().unwrap_or(1);
    let lang = elements(document, "html")
        .next()
        .and_then(|html| attr(&html, "lang").map(str::trim).map(str::to_owned));
    if lang.as_deref().is_none_or(str::is_empty) {
        emitter.emit(
            "html-lang",
            html_line,
            "<html> has no lang attribute; add one like lang=\"en\"".to_owned(),
        );
    }
    let title = elements(document, "title")
        .find(|title| !in_svg(title))
        .map(|t| t.text().collect::<String>());
    if title.as_deref().map(str::trim).is_none_or(str::is_empty) {
        let line = title
            .and_then(|_| tag_lines(source, "title").first().copied())
            .or_else(|| tag_lines(source, "head").first().copied())
            .unwrap_or(html_line);
        emitter.emit(
            "document-title",
            line,
            "page has no <title> or it is empty".to_owned(),
        );
    }
    let mut metas = Lines::of(source, "meta");
    let viewport = elements(document, "meta")
        .map(|meta| (meta, metas.line(&meta)))
        .find(|(meta, _)| {
            attr(meta, "name").is_some_and(|name| name.eq_ignore_ascii_case("viewport"))
        });
    match viewport {
        None => {
            let line = tag_lines(source, "head")
                .first()
                .copied()
                .unwrap_or(html_line);
            emitter.emit(
                "meta-viewport",
                line,
                "no <meta name=\"viewport\">; mobile browsers will render the desktop layout"
                    .to_owned(),
            );
        }
        Some((meta, line)) => {
            let content = attr(&meta, "content")
                .unwrap_or_default()
                .to_ascii_lowercase();
            if !content.contains("width") {
                emitter.emit(
                    "meta-viewport",
                    line,
                    "the viewport meta tag has no width; use content=\"width=device-width, initial-scale=1\"".to_owned(),
                );
            }
            if blocks_zoom(&content) {
                emitter.emit(
                    "viewport-zoom",
                    line,
                    format!("the viewport `{content}` stops users from zooming"),
                );
            }
        }
    }
}

fn image_rules(emitter: &mut Emitter<'_>, document: &Html, source: &str) {
    let mut lines = Lines::of(source, "img");
    for image in elements(document, "img") {
        let line = lines.line(&image);
        let name = attr(&image, "src")
            .or_else(|| attr(&image, "srcset"))
            .unwrap_or("image");
        let mut short: String = name.chars().take(80).collect();
        if short.len() < name.len() {
            short.push('…');
        }
        if attr(&image, "alt").is_none() && !exempt_from_alt(&image) {
            emitter.emit(
                "image-alt",
                line,
                format!("<img src=\"{short}\"> has no alt attribute"),
            );
        }
        let missing = |name: &str| attr(&image, name).is_none_or(|value| value.trim().is_empty());
        if missing("width") || missing("height") {
            emitter.emit(
                "image-dimensions",
                line,
                format!("<img src=\"{short}\"> is missing width or height"),
            );
        }
    }
}

fn blocking_rules(
    emitter: &mut Emitter<'_>,
    document: &Html,
    source: &str,
    resolve: &dyn Fn(&str) -> Option<u64>,
) {
    let mut script_lines = Lines::of(source, "script");
    for script in elements(document, "script") {
        let line = script_lines.line(&script);
        let Some(src) = attr(&script, "src") else {
            continue;
        };
        let deferred = attr(&script, "async").is_some()
            || attr(&script, "defer").is_some()
            || attr(&script, "nomodule").is_some()
            || attr(&script, "type").is_some_and(|t| t.eq_ignore_ascii_case("module"));
        if !deferred && runs_as_script(&script) && in_head(&script) {
            emitter.emit(
                "render-blocking-script",
                line,
                format!("<script src=\"{src}\"> in <head> blocks rendering; add defer or async"),
            );
        }
    }
    let mut link_lines = Lines::of(source, "link");
    let base = elements(document, "base").find_map(|base| attr(&base, "href"));
    let mut blocking_bytes = 0;
    let mut first_line = None;
    let mut sheets = 0;
    for link in elements(document, "link") {
        let line = link_lines.line(&link);
        let is_sheet = attr(&link, "rel").is_some_and(|rel| {
            rel.split_ascii_whitespace()
                .any(|r| r.eq_ignore_ascii_case("stylesheet"))
        });
        let is_for_screens = attr(&link, "media").is_none_or(is_for_screens);
        if !is_sheet || !is_for_screens || !is_always_on(&link) || !in_head(&link) {
            continue;
        }
        let Some(href) = attr(&link, "href") else {
            continue;
        };
        if let Some(size) = resolve(&based(base, href)) {
            blocking_bytes += size;
            sheets += 1;
            _ = first_line.get_or_insert(line);
        }
    }
    let limit = emitter.config.limits.blocking_css;
    if blocking_bytes > limit.0 {
        emitter.emit(
            "render-blocking-css",
            first_line.unwrap_or(1),
            format!(
                "{sheets} blocking stylesheet(s) in <head> total {}, over the {} limit; inline the critical CSS or load the rest with media or preload",
                human_bytes(blocking_bytes),
                human_bytes(limit.0)
            ),
        );
    }
}

fn elsewhere(reference: &str) -> bool {
    let lower = reference.to_ascii_lowercase();
    ["http:", "https:", "//", "data:"]
        .iter()
        .any(|start| lower.starts_with(start))
}

fn based<'a>(base: Option<&str>, reference: &'a str) -> Cow<'a, str> {
    let folder = base
        .map(str::trim)
        .filter(|base| !elsewhere(base) && !elsewhere(reference) && !reference.starts_with('/'))
        .and_then(|base| base.get(..=base.rfind('/')?));
    folder.map_or(Cow::Borrowed(reference), |folder| {
        Cow::Owned(format!("{folder}{reference}"))
    })
}

fn local_target(site: &Path, mount: &str, page: &Path, reference: &str) -> Option<PathBuf> {
    if elsewhere(reference) {
        return None;
    }
    let clean = reference.split(['?', '#']).next().unwrap_or_default();
    let decoded = percent_decode(clean);
    let target = if decoded.starts_with('/') {
        site.join(below(mount, &decoded)?.trim_start_matches('/'))
    } else {
        page.parent().unwrap_or(site).join(&decoded)
    };
    target.is_file().then_some(target)
}

fn percent_decode(text: &str) -> String {
    percent_encoding::percent_decode_str(text)
        .decode_utf8_lossy()
        .into_owned()
}

pub(crate) fn excludes(config: &StaticConfig) -> Result<GlobSet> {
    let mut builder = GlobSetBuilder::new();
    for pattern in &config.exclude {
        _ = builder.add(Glob::new(pattern)?);
    }
    Ok(builder.build()?)
}

pub(crate) enum Chosen {
    All,
    Files(BTreeSet<PathBuf>),
    Matching {
        include: Option<PathGlobs>,
        exclude: PathGlobs,
    },
}

impl Chosen {
    fn holds(&self, path: &Path, relative: &Path) -> bool {
        match self {
            Self::All => true,
            Self::Files(files) => files.contains(path),
            Self::Matching { include, exclude } => {
                let is_page = is_html(path);
                let address = super::pages::display_path(&shown(relative, Path::new("")));
                !exclude.matches_file(&address)
                    && include
                        .as_ref()
                        .is_none_or(|include| is_page && include.matches_file(&address))
            }
        }
    }
}

pub(crate) fn audit_dir(
    site: &Path,
    mount: &str,
    display_root: &Path,
    config: &StaticConfig,
    chosen: &Chosen,
) -> Result<(usize, Vec<Diagnostic>, Vec<String>)> {
    let skip = excludes(config)?;
    let is_wanted = |path: &Path| {
        path.strip_prefix(site)
            .is_ok_and(|relative| !skip.is_match(relative) && chosen.holds(path, relative))
    };
    let mut walk = rasp_grep::ignore::WalkBuilder::new(site);
    _ = walk
        .standard_filters(false)
        .hidden(false)
        .filter_entry(super::discover::is_served);
    let (entries, errors) = walk.found();
    for error in errors.into_iter().map(crate::skipped::of_our_walk) {
        let place = crate::workspaces::failed_at(&error);
        let place = place.map_or_default(Path::to_path_buf);
        let error = error
            .into_io_error()
            .unwrap_or_else(|| std::io::Error::other("it cannot be listed"));
        let is_refused = rasp_write::refusal(&error).is_some();
        if is_refused || is_wanted(&place) && !crate::skipped::was_removed(&place, &error) {
            return Err(error)
                .with_context(|| cannot_read(&crate::engine::relative(display_root, &place)));
        }
    }
    let (mut files, others): (Vec<PathBuf>, Vec<PathBuf>) = entries
        .into_iter()
        .filter(|entry| entry.file_type().is_some_and(|t| !t.is_dir()))
        .map(rasp_grep::ignore::DirEntry::into_path)
        .filter(|path| is_wanted(path))
        .partition(|path| path.is_file());
    files.sort();
    let unread = others
        .iter()
        .filter(|path| is_html(path) && !path.is_dir())
        .map(|path| shown(path, display_root))
        .collect();
    let found: Vec<Vec<Diagnostic>> = files
        .par_iter()
        .map(|page| {
            let _reading = rasp_crash::reading("the site audit", page);
            audit_file(site, mount, page, display_root, config)
                .with_context(|| cannot_read(&crate::engine::relative(display_root, page)))
        })
        .collect::<Result<_>>()?;
    let pages = files.iter().filter(|file| is_html(file)).count();
    Ok((pages, found.concat(), unread))
}

fn shown(page: &Path, root: &Path) -> String {
    let page = page.strip_prefix(root).unwrap_or(page);
    page.to_string_lossy().replace('\\', "/")
}

fn cannot_read(place: &str) -> String {
    format!("cannot read {}", crate::style::visible(place))
}

fn is_html(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm"))
}

fn audit_file(
    site: &Path,
    mount: &str,
    page: &Path,
    display_root: &Path,
    config: &StaticConfig,
) -> Result<Vec<Diagnostic>> {
    let display = shown(page, display_root);
    let bytes = std::fs::metadata(page)?.len();
    if is_html(page) {
        let source = markup::decoded(&rasp_write::read_disk(page)?);
        let resolve = |reference: &str| {
            local_target(site, mount, page, reference)
                .and_then(|target| std::fs::metadata(target).ok())
                .map(|meta| meta.len())
        };
        return Ok(audit_html(&display, &source, config, &resolve));
    }
    let Some(kind) = AssetKind::of(page) else {
        return Ok(Vec::new());
    };
    let limit = kind.limit(config);
    if bytes <= limit.0 {
        return Ok(Vec::new());
    }
    let message = format!(
        "{} {display} is {}, over the {} limit",
        kind.name(),
        human_bytes(bytes),
        human_bytes(limit.0)
    );
    Ok(finding(config, &display, "large-asset", 1, message)
        .into_iter()
        .collect())
}

#[cfg(test)]
mod tests {
    use super::{audit_html, tag_lines};
    use crate::audit::config::StaticConfig;
    use crate::diagnostic::Severity;

    fn rules(html: &str) -> Vec<(String, usize)> {
        audit_html("page.html", html, &StaticConfig::default(), &|_| {
            Some(80 * 1024)
        })
        .into_iter()
        .map(|d| (d.rule.into(), d.line))
        .collect()
    }

    #[test]
    fn a_page_that_only_redirects_needs_no_language_or_viewport() {
        let audit = |head: &str| {
            audit_html(
                "old/index.html",
                &format!("<!doctype html><html><head><title>Moved</title>{head}</head></html>"),
                &StaticConfig::default(),
                &|_| None,
            )
            .len()
        };
        assert_eq!(audit(""), 2);
        assert_eq!(
            audit("<meta http-equiv=\"refresh\" content=\"0;url=/new/\">"),
            0
        );
    }

    #[test]
    fn clean_page_has_no_findings() {
        let html = "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>Home</title>\n<script src=\"/a.js\" defer></script>\n<script src=\"/old.js\" nomodule></script>\n</head>\n<body><img src=\"a.png\" alt=\"\" width=\"1\" height=\"1\"></body></html>\n";
        assert!(rules(html).is_empty(), "{:?}", rules(html));
    }

    #[test]
    fn broken_page_reports_every_rule_with_lines() {
        let html = "<!doctype html>\n<html>\n<head>\n<meta name=\"viewport\" content=\"width=device-width, user-scalable=no\">\n<link rel=\"stylesheet\" href=\"/big.css\">\n<script src=\"/app.js\"></script>\n</head>\n<body>\n<!-- <img src=\"ghost.png\"> -->\n<img src=\"hero.png\">\n</body></html>\n";
        let found = rules(html);
        for expected in [
            ("html-lang", 2),
            ("document-title", 3),
            ("viewport-zoom", 4),
            ("render-blocking-css", 5),
            ("render-blocking-script", 6),
            ("image-alt", 10),
            ("image-dimensions", 10),
        ] {
            assert!(
                found.contains(&(expected.0.to_owned(), expected.1)),
                "{expected:?} in {found:?}"
            );
        }
    }

    #[test]
    fn missing_viewport_and_fragments() {
        let found = rules("<html lang=\"en\"><head><title>x</title></head><body></body></html>");
        assert_eq!(found, vec![("meta-viewport".to_owned(), 1)], "viewport");
        assert!(rules("<p>fragment</p>").is_empty(), "fragment");
        for part in [
            "<header>fragment</header>",
            "<!-- goes below <head> --><p>x</p>",
            "<p>x</p><script>open('<!doctype html><html><head></head></html>')</script>",
            "<textarea><html></textarea>",
            "<p title='<html>'>x</p>",
        ] {
            assert!(rules(part).is_empty(), "{part}");
        }
        for page in [
            "<!-- x --><!doctype html><p>x</p>",
            "<?xml version=\"1.0\"?><HTML><p>x</p>",
            "<head></head>",
        ] {
            assert!(!rules(page).is_empty(), "{page}");
        }
    }

    #[test]
    fn severity_overrides_and_off() {
        let mut config = StaticConfig::default();
        _ = config.rules.insert("image-alt".to_owned(), Severity::Off);
        _ = config
            .rules
            .insert("image-dimensions".to_owned(), Severity::Error);
        let found = audit_html("p.html", "<img src=a.png>", &config, &|_| None);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].severity, Severity::Error, "override");
    }

    #[test]
    fn a_tag_that_the_page_does_not_show_moves_no_line() {
        for kept in ["noscript", "textarea", "iframe", "xmp"] {
            let html = format!(
                "<p>x\n<{kept}><img src=\"ghost.png\"></{kept}>\n<img src=\"one.png\" width=\"1\" height=\"1\">\n"
            );
            assert_eq!(rules(&html), [("image-alt".to_owned(), 3)], "{kept}");
        }
    }

    #[test]
    fn a_space_ends_a_part_of_the_viewport() {
        for (content, blocks) in [
            ("width=device-width, user-scalable=no initial-scale=1", true),
            ("width=device-width maximum-scale = 1 minimum-scale=1", true),
            ("width = device-width, initial-scale = 1", false),
            ("width=device-width maximum-scale=5", false),
        ] {
            assert_eq!(super::blocks_zoom(content), blocks, "{content}");
        }
    }

    #[test]
    fn a_stylesheet_is_looked_for_below_the_base_of_the_page() {
        let looked = |base: &str, href: &str| {
            let html = format!(
                "<head><base href=\"{base}\"><link rel=\"stylesheet\" href=\"{href}\"></head>"
            );
            let seen = std::cell::RefCell::new(Vec::new());
            let found = audit_html("a/b.html", &html, &StaticConfig::default(), &|reference| {
                seen.borrow_mut().push(reference.to_owned());
                None
            });
            assert!(!found.iter().any(|d| d.rule == "render-blocking-css"));
            seen.into_inner().join(" ")
        };
        assert_eq!(looked("/", "a.css"), "/a.css");
        assert_eq!(looked("/app/index.html", "a.css"), "/app/a.css");
        assert_eq!(looked("../", "a.css"), "../a.css");
        assert_eq!(looked("/app/", "/a.css"), "/a.css");
        assert_eq!(
            looked("/app/", "https://x.test/a.css"),
            "https://x.test/a.css"
        );
        assert_eq!(looked("https://x.test/", "a.css"), "a.css");
    }

    #[test]
    fn the_title_of_a_drawing_is_no_title_of_the_page() {
        let page = |head: &str| {
            rules(&format!(
                "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta name=\"viewport\" content=\"width=device-width\">\n{head}</head>\n<body><svg><title>Logo</title></svg></body></html>"
            ))
        };
        assert_eq!(page(""), [("document-title".to_owned(), 3)]);
        assert_eq!(
            page("<title> </title>\n"),
            [("document-title".to_owned(), 5)]
        );
        assert!(page("<title>Home</title>\n").is_empty(), "titled");
    }

    #[test]
    fn a_script_that_waits_for_consent_blocks_nothing() {
        let page = |kind: &str| {
            let mut found = rules(&format!(
                "<head><script type=\"{kind}\" src=\"/a.js\"></script></head>"
            ));
            found.retain(|(rule, _)| rule == "render-blocking-script");
            found
        };
        for kind in ["text/plain", "text/partytown", "application/json"] {
            assert!(page(kind).is_empty(), "{kind}");
        }
        for kind in ["", "text/javascript", "application/javascript"] {
            assert_eq!(
                page(kind),
                [("render-blocking-script".to_owned(), 1)],
                "{kind}"
            );
        }
    }

    #[test]
    fn a_stylesheet_that_waits_to_be_chosen_blocks_nothing() {
        let page = |link: &str| {
            let mut found = rules(&format!("<head><link {link} href=\"/a.css\"></head>"));
            found.retain(|(rule, _)| rule == "render-blocking-css");
            found
        };
        assert_eq!(
            page("rel=\"stylesheet\""),
            [("render-blocking-css".to_owned(), 1)]
        );
        for link in [
            "rel=\"alternate stylesheet\" title=\"Dark\"",
            "rel=\"stylesheet\" disabled",
        ] {
            assert!(page(link).is_empty(), "{link}");
        }
        for (media, blocks) in [
            ("", true),
            ("screen, print", true),
            ("print, ALL", true),
            ("only screen", true),
            ("not print", true),
            ("print", false),
            ("not screen", false),
            ("not all", false),
            ("screen and (min-width: 60em)", false),
            ("print, (min-width: 60em)", false),
        ] {
            let link = format!("rel=\"stylesheet\" media=\"{media}\"");
            assert_eq!(!page(&link).is_empty(), blocks, "{media}");
        }
    }

    #[test]
    fn a_tag_that_the_browser_moves_or_a_closed_title_keeps_the_line() {
        let images = "<!doctype html><table>\n<tr><td><img src=cell.png width=1 height=1></td></tr>\n<img src=moved.png width=1 height=1 alt=x>\n</table>\n<img src=last.png width=1 height=1>";
        assert_eq!(
            rules(&format!("{images}<title>x</title>"))
                .into_iter()
                .filter(|(rule, _)| rule == "image-alt")
                .map(|(_, line)| line)
                .collect::<Vec<_>>(),
            [2, 5]
        );
        for closed in ["<title/>", "<style />", "<script href=\"a.js\"/>"] {
            let html = format!(
                "<svg>{closed}</svg>\n<img src=a.png width=1 height=1>\n<p><title>x</title><style></style><script></script></p>\n<img src=b.png alt=x>"
            );
            assert_eq!(
                rules(&html),
                [
                    ("image-alt".to_owned(), 2),
                    ("image-dimensions".to_owned(), 4)
                ],
                "{closed}"
            );
        }
    }

    #[test]
    fn tag_lines_skip_comments_and_script_bodies() {
        let source = "<img>\n<!--\n<img>\n-->\n<script>let a = '<img>';\n</script>\n<IMG src=x>";
        assert_eq!(tag_lines(source, "img"), vec![1, 7], "lines");
        assert_eq!(tag_lines(source, "script"), vec![5], "script");
        let open = "<script>".repeat(100_000);
        assert_eq!(
            tag_lines(&open, "script").len(),
            1,
            "an open script is the rest"
        );
    }
}

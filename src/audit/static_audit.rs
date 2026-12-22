use std::path::{Path, PathBuf};

use anyhow::Result;
use globset::{Glob, GlobSet, GlobSetBuilder};
use rayon::prelude::*;
use scraper::ElementRef;

use super::checks;
use super::config::{Bytes, StaticConfig};
use super::page::{Page, Sheets, is_stylesheet, local_target, selector};
use crate::diagnostic::{Diagnostic, Severity};

pub(crate) const RULES: [(&str, Severity, &str); 9] = [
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
        "The viewport must not disable zooming with user-scalable=no or maximum-scale below 2",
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
];

fn rule_entry(rule: &str) -> Option<&'static (&'static str, Severity, &'static str)> {
    RULES
        .iter()
        .chain(&checks::RULES)
        .find(|(id, _, _)| *id == rule)
}

pub(crate) fn rule_description(rule: &str) -> Option<&'static str> {
    rule_entry(rule).map(|(_, _, text)| *text)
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    pub(crate) diagnostic: Diagnostic,
    pub(crate) tag: Option<usize>,
    pub(crate) selector: Option<String>,
    pub(crate) snippet: Option<String>,
}

pub(crate) struct Emitter<'a> {
    pub(crate) config: &'a StaticConfig,
    path: &'a str,
    out: Vec<Found>,
}

impl<'a> Emitter<'a> {
    const fn new(config: &'a StaticConfig, path: &'a str) -> Self {
        Self {
            config,
            path,
            out: Vec::new(),
        }
    }

    pub(crate) fn emit(&mut self, rule: &str, line: usize, message: String) {
        self.push(rule, line, message, None);
    }

    pub(crate) fn at(
        &mut self,
        rule: &str,
        page: &Page,
        element: &ElementRef<'_>,
        message: String,
    ) {
        self.push(
            rule,
            page.line(element),
            message,
            Some((
                Page::tag_index(element),
                selector(element),
                page.snippet(element),
            )),
        );
    }

    fn push(
        &mut self,
        rule: &str,
        line: usize,
        message: String,
        place: Option<(Option<usize>, String, String)>,
    ) {
        let default = rule_entry(rule).map_or(Severity::Warn, |(_, severity, _)| *severity);
        let severity = self.config.rules.get(rule).copied().unwrap_or(default);
        if severity == Severity::Off {
            return;
        }
        let (tag, selector, snippet) = place.map_or((None, None, None), |(tag, selector, text)| {
            (tag, Some(selector), Some(text))
        });
        self.out.push(Found {
            diagnostic: Diagnostic {
                rule: rule.to_owned(),
                severity,
                path: self.path.to_owned(),
                line,
                column: 1,
                end_line: line,
                end_column: 1,
                message,
                source: None,
                fixable: false,
            },
            tag,
            selector,
            snippet,
        });
    }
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

fn exempt_from_alt(element: &ElementRef<'_>) -> bool {
    matches!(attr(element, "role"), Some("presentation" | "none"))
        || attr(element, "aria-label").is_some_and(|label| !label.trim().is_empty())
        || attr(element, "title").is_some_and(|title| !title.trim().is_empty())
        || attr(element, "aria-labelledby").is_some()
}

pub(crate) fn audit_page(
    page: &Page,
    config: &StaticConfig,
    resolve: &dyn Fn(&str) -> Option<u64>,
) -> Vec<Found> {
    let mut emitter = Emitter::new(config, &page.display);
    if checks::redirects(page) {
        return emitter.out;
    }
    if page.is_document() {
        document_rules(&mut emitter, page);
    }
    image_rules(&mut emitter, page);
    blocking_rules(&mut emitter, page, resolve);
    checks::check_page(&mut emitter, page);
    emitter.out
}

fn document_rules(emitter: &mut Emitter<'_>, page: &Page) {
    let html = page.document.root_element();
    if attr(&html, "lang").map(str::trim).is_none_or(str::is_empty) {
        emitter.at(
            "html-lang",
            page,
            &html,
            "<html> has no lang attribute; add one like lang=\"en\"".to_owned(),
        );
    }
    let head = page.named("head").next().unwrap_or(html);
    let head = if page.tag(&head).is_some() {
        head
    } else {
        html
    };
    let title = page
        .named("title")
        .find(|title| !in_svg(title))
        .map(|title| (title, title.text().collect::<String>()));
    if title
        .as_ref()
        .is_none_or(|(_, text)| text.trim().is_empty())
    {
        emitter.at(
            "document-title",
            page,
            &title.map_or(head, |(title, _)| title),
            "page has no <title> or it is empty".to_owned(),
        );
    }
    let viewport = page
        .named("meta")
        .find(|meta| attr(meta, "name").is_some_and(|name| name.eq_ignore_ascii_case("viewport")));
    let Some(meta) = viewport else {
        emitter.at(
            "meta-viewport",
            page,
            &head,
            "no <meta name=\"viewport\">; mobile browsers will render the desktop layout"
                .to_owned(),
        );
        return;
    };
    let content = attr(&meta, "content")
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !content.contains("width") && !content.contains("initial-scale") {
        emitter.at(
            "meta-viewport",
            page,
            &meta,
            "the viewport meta tag has no width; use content=\"width=device-width, initial-scale=1\"".to_owned(),
        );
    }
    if blocks_zoom(&content) {
        emitter.at(
            "viewport-zoom",
            page,
            &meta,
            format!("the viewport `{content}` stops users from zooming"),
        );
    }
}

pub(crate) fn blocks_zoom(content: &str) -> bool {
    content.split([',', ';']).any(|part| {
        let Some((name, value)) = part.split_once('=') else {
            return false;
        };
        let value = value.trim();
        match name.trim() {
            "user-scalable" => {
                value == "no" || value.parse::<f64>().is_ok_and(|scale| scale.abs() < 1.0)
            }
            "maximum-scale" => {
                value == "yes"
                    || value
                        .parse::<f64>()
                        .is_ok_and(|scale| (0.0..2.0).contains(&scale))
            }
            _ => false,
        }
    })
}

pub(crate) fn in_svg(element: &ElementRef<'_>) -> bool {
    element
        .ancestors()
        .filter_map(ElementRef::wrap)
        .any(|parent| parent.value().name() == "svg")
}

fn sized(page: &Page, image: &ElementRef<'_>) -> bool {
    let explicit = |property: &str| {
        page.styles.values(image, property).iter().any(|value| {
            !matches!(
                value.as_str(),
                "auto" | "initial" | "unset" | "inherit" | ""
            )
        })
    };
    let number = |name: &str| {
        attr(image, name).is_some_and(|value| {
            value
                .trim()
                .trim_start_matches('+')
                .starts_with(|c: char| c.is_ascii_digit() || c == '.')
        })
    };
    let width = number("width") || explicit("width");
    let height = number("height")
        || page.styles.values(image, "height").iter().any(|value| {
            !matches!(
                value.as_str(),
                "auto" | "initial" | "unset" | "inherit" | ""
            ) && !value.contains('%')
        });
    let ratio = explicit("aspect-ratio");
    [width, height, ratio]
        .into_iter()
        .filter(|set| *set)
        .count()
        >= 2
}

fn image_rules(emitter: &mut Emitter<'_>, page: &Page) {
    for image in page.named("img") {
        if in_svg(&image) || page.styles.may_be_hidden(&image) {
            continue;
        }
        let name = attr(&image, "src")
            .or_else(|| attr(&image, "srcset"))
            .unwrap_or("image");
        let short: String = name.chars().take(80).collect();
        if attr(&image, "alt").is_none() && !exempt_from_alt(&image) && !hidden_from_readers(&image)
        {
            emitter.at(
                "image-alt",
                page,
                &image,
                format!("<img src=\"{short}\"> has no alt attribute"),
            );
        }
        let loads = attr(&image, "src")
            .is_some_and(|src| !src.trim().is_empty() && !src.starts_with("data:image/svg"));
        let floats = page
            .styles
            .values(&image, "position")
            .iter()
            .any(|value| matches!(value.as_str(), "absolute" | "fixed"));
        if loads && !floats && !sized(page, &image) {
            emitter.at(
                "image-dimensions",
                page,
                &image,
                format!("<img src=\"{short}\"> is missing width or height"),
            );
        }
    }
}

pub(crate) fn hidden_from_readers(element: &ElementRef<'_>) -> bool {
    std::iter::once(*element)
        .chain(element.ancestors().filter_map(ElementRef::wrap))
        .any(|element| {
            attr(&element, "aria-hidden").is_some_and(|value| value.eq_ignore_ascii_case("true"))
                || attr(&element, "inert").is_some()
        })
}

fn blocking_rules(emitter: &mut Emitter<'_>, page: &Page, resolve: &dyn Fn(&str) -> Option<u64>) {
    for script in page.named("script").filter(in_head) {
        let Some(src) = attr(&script, "src") else {
            continue;
        };
        if blocks_parsing(&script) {
            emitter.at(
                "render-blocking-script",
                page,
                &script,
                format!("<script src=\"{src}\"> in <head> blocks rendering; add defer or async"),
            );
        }
    }
    let mut blocking_bytes = 0;
    let mut first = None;
    let mut sheets = 0;
    for link in page.named("link").filter(in_head).filter(is_stylesheet) {
        let non_matching_media = attr(&link, "media").is_some_and(|media| {
            let media = media.trim().to_ascii_lowercase();
            !(media.is_empty() || media == "all" || media == "screen")
        });
        if non_matching_media || attr(&link, "disabled").is_some() {
            continue;
        }
        if let Some(size) = attr(&link, "href").and_then(resolve) {
            blocking_bytes += size;
            sheets += 1;
            _ = first.get_or_insert(link);
        }
    }
    let limit = emitter.config.limits.blocking_css;
    if let Some(first) = first
        && blocking_bytes > limit.0
    {
        emitter.at(
            "render-blocking-css",
            page,
            &first,
            format!(
                "{sheets} blocking stylesheet(s) in <head> total {}, over the {} limit; inline the critical CSS or load the rest with media or preload",
                human_bytes(blocking_bytes),
                human_bytes(limit.0)
            ),
        );
    }
}

pub(crate) fn runs_as_script(script: &ElementRef<'_>) -> bool {
    attr(script, "type").is_none_or(|kind| {
        let kind = kind.trim().to_ascii_lowercase();
        kind.is_empty() || kind.ends_with("javascript") || kind.ends_with("ecmascript")
    })
}

pub(crate) fn blocks_parsing(script: &ElementRef<'_>) -> bool {
    runs_as_script(script)
        && attr(script, "async").is_none()
        && attr(script, "defer").is_none()
        && attr(script, "nomodule").is_none()
}

fn excludes(config: &StaticConfig) -> Result<GlobSet> {
    let mut builder = GlobSetBuilder::new();
    for pattern in &config.exclude {
        _ = builder.add(Glob::new(pattern)?);
    }
    Ok(builder.build()?)
}

pub(crate) fn site_files(site: &Path, config: &StaticConfig) -> Result<Vec<PathBuf>> {
    let skip = excludes(config)?;
    let mut files: Vec<PathBuf> = ignore::WalkBuilder::new(site)
        .standard_filters(false)
        .hidden(false)
        .build()
        .filter_map(std::result::Result::ok)
        .filter(|entry| entry.file_type().is_some_and(|t| !t.is_dir()))
        .filter(|entry| !entry.path_is_symlink() || entry.path().is_file())
        .map(ignore::DirEntry::into_path)
        .filter(|path| {
            path.strip_prefix(site)
                .is_ok_and(|relative| !skip.is_match(relative) && !relative.starts_with(".git"))
        })
        .collect();
    files.sort();
    Ok(files)
}

pub(crate) fn is_html(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm"))
}

pub(crate) fn load_page(site: &Path, path: &Path, display: &str, sheets: &Sheets) -> Result<Page> {
    let source = String::from_utf8_lossy(&std::fs::read(path)?).into_owned();
    let page = Page::parse(display, source);
    let styles = sheets.of(site, path, &page);
    Ok(page.styled(styles))
}

pub(crate) fn audit_dir(
    site: &Path,
    display_root: &Path,
    config: &StaticConfig,
) -> Result<Vec<Found>> {
    let files = site_files(site, config)?;
    let sheets = Sheets::default();
    let found: Vec<Vec<Found>> = files
        .par_iter()
        .map(|path| {
            audit_file(
                site,
                path,
                &super::display(path, display_root),
                config,
                &sheets,
            )
        })
        .collect::<Result<_>>()?;
    Ok(found.into_iter().flatten().collect())
}

fn audit_file(
    site: &Path,
    path: &Path,
    display: &str,
    config: &StaticConfig,
    sheets: &Sheets,
) -> Result<Vec<Found>> {
    if is_html(path) {
        let page = load_page(site, path, display, sheets)?;
        let resolve = |reference: &str| {
            local_target(site, path, reference)
                .and_then(|target| std::fs::metadata(target).ok())
                .map(|meta| meta.len())
        };
        return Ok(audit_page(&page, config, &resolve));
    }
    if path
        .strip_prefix(site)
        .is_ok_and(|name| name == Path::new("robots.txt"))
    {
        let mut emitter = Emitter::new(config, display);
        checks::check_robots(
            &mut emitter,
            &String::from_utf8_lossy(&std::fs::read(path)?),
        );
        return Ok(emitter.out);
    }
    let Some(kind) = AssetKind::of(path) else {
        return Ok(Vec::new());
    };
    let bytes = std::fs::metadata(path)?.len();
    let limit = kind.limit(config);
    let mut emitter = Emitter::new(config, display);
    if bytes > limit.0 {
        emitter.emit(
            "large-asset",
            1,
            format!(
                "{} {display} is {}, over the {} limit",
                kind.name(),
                human_bytes(bytes),
                human_bytes(limit.0)
            ),
        );
    }
    Ok(emitter.out)
}

#[cfg(test)]
mod tests {
    use super::{Page, audit_page};
    use crate::audit::config::StaticConfig;
    use crate::diagnostic::Severity;

    fn rules(html: &str) -> Vec<(String, usize)> {
        let page = Page::parse("page.html", html.to_owned());
        audit_page(&page, &StaticConfig::default(), &|_| Some(80 * 1024))
            .into_iter()
            .map(|found| (found.diagnostic.rule, found.diagnostic.line))
            .collect()
    }

    #[test]
    fn clean_page_has_no_findings() {
        let html = "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>Home</title>\n<meta name=\"description\" content=\"A page\">\n<script src=\"/a.js\" defer></script>\n</head>\n<body><main><img src=\"a.png\" alt=\"\" width=\"1\" height=\"1\"></main></body></html>\n";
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
        let found = rules(
            "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>x</title><meta name=\"description\" content=\"y\"></head><body><main></main></body></html>",
        );
        assert_eq!(found, vec![("meta-viewport".to_owned(), 1)], "viewport");
        assert!(rules("<p>fragment</p>").is_empty(), "fragment");
        assert!(
            rules("<!doctype html><meta http-equiv=\"refresh\" content=\"0;url=b.html\"><title>x</title><img src=a.png>")
                .is_empty(),
            "redirect"
        );
    }

    #[test]
    fn severity_overrides_and_off() {
        let mut config = StaticConfig::default();
        _ = config.rules.insert("image-alt".to_owned(), Severity::Off);
        _ = config
            .rules
            .insert("image-dimensions".to_owned(), Severity::Error);
        let found = audit_page(
            &Page::parse("p.html", "<img src=a.png>".to_owned()),
            &config,
            &|_| None,
        );
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].diagnostic.severity, Severity::Error, "override");
    }
}

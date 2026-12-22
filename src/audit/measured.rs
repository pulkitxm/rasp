use scraper::ElementRef;

use super::detail::Detail;
use super::edit::Change;
use super::page::{Page, at_path, selector};
use super::remedies::Doctor;

pub(crate) fn element_at<'a>(page: &'a Page, path: &str, seen: &str) -> Option<ElementRef<'a>> {
    at_path(&page.document, path).filter(|element| seen.is_empty() || selector(element) == seen)
}

fn local_url(url: &str, base: &str) -> Option<String> {
    let (url, base) = (url::Url::parse(url).ok()?, url::Url::parse(base).ok()?);
    (url.origin() == base.origin()).then(|| url.path().to_owned())
}

pub(crate) struct Seen<'a> {
    pub(crate) url: &'a str,
    pub(crate) details: Vec<&'a Detail>,
}

impl Doctor<'_> {
    pub(crate) fn examine_measured(&mut self, seen: &Seen<'_>) {
        self.lazy(seen);
        self.largest(seen);
        self.origins(seen);
        self.font(seen);
    }

    fn lazy(&mut self, seen: &Seen<'_>) {
        if seen.details.len() < 2 || seen.details.iter().any(|detail| !detail.complete) {
            return;
        }
        for image in self.entry.page.named("img") {
            if image.attr("loading").is_some() || image.attr("src").is_none() {
                continue;
            }
            let off_screen = seen.details.iter().all(|detail| {
                let mut found = detail.images.iter().filter(|seen| {
                    !seen.css
                        && element_at(&self.entry.page, &seen.path, &seen.selector)
                            .is_some_and(|element| element.id() == image.id())
                });
                found.next().is_some_and(|image| {
                    image.width > 0.0
                        && image.height > 0.0
                        && image.top >= detail.screen_height * 1.25
                }) && found.next().is_none()
                    && detail.largest.as_ref().is_none_or(|largest| {
                        at_path(&self.entry.page.document, &largest.path)
                            .is_none_or(|element| element.id() != image.id())
                    })
            });
            if off_screen {
                _ = self.step(
                    "lazy-image",
                    &image,
                    &image,
                    Change::Set("loading", "lazy".to_owned()),
                    "add loading=\"lazy\"".to_owned(),
                );
            }
        }
    }

    fn largest(&mut self, seen: &Seen<'_>) {
        let page = &self.entry.page;
        let mut found: Vec<(ElementRef<'_>, bool)> = Vec::new();
        for largest in seen
            .details
            .iter()
            .filter_map(|detail| detail.largest.as_ref())
        {
            let Some(element) = element_at(page, &largest.path, &largest.selector) else {
                return;
            };
            if element.value().name() != "img" {
                if !largest.hinted {
                    self.leave(
                        "fetchpriority",
                        &element,
                        "the largest paint is not an <img>, so there is no tag to put it on",
                    );
                }
                return;
            }
            if !found.iter().any(|(other, _)| other.id() == element.id()) {
                found.push((element, largest.eager));
            }
        }
        let [(image, eager)] = found.as_slice() else {
            for (image, _) in &found {
                self.leave(
                    "fetchpriority",
                    image,
                    "the largest image differs between a phone and a desktop",
                );
            }
            return;
        };
        if !eager && image.attr("loading").is_some() {
            _ = self.step(
                "fetchpriority",
                image,
                image,
                Change::Remove("loading"),
                "remove loading=\"lazy\" from the largest image".to_owned(),
            );
        }
        let chosen = page.elements().any(|element| {
            element
                .attr("fetchpriority")
                .is_some_and(|value| value == "high")
        });
        if chosen || image.attr("fetchpriority").is_some() {
            return;
        }
        _ = self.step(
            "fetchpriority",
            image,
            image,
            Change::Set("fetchpriority", "high".to_owned()),
            "add fetchpriority=\"high\" to the largest image".to_owned(),
        );
    }

    fn origins(&mut self, seen: &Seen<'_>) {
        const MOST: usize = 4;
        let page = &self.entry.page;
        let html = page.document.root_element();
        let said = |rel: &str, target: &str| {
            page.named("link").any(|link| {
                link.attr("rel")
                    .is_some_and(|value| value.eq_ignore_ascii_case(rel))
                    && link
                        .attr("href")
                        .is_some_and(|href| href.trim_end_matches('/') == target)
            })
        };
        let mut room = MOST.saturating_sub(
            page.named("link")
                .filter(|link| link.attr("rel") == Some("preconnect"))
                .count(),
        );
        let mut named: Vec<&String> = Vec::new();
        for origin in seen.details.iter().flat_map(|detail| &detail.origins) {
            if !named.contains(&origin) && !said("preconnect", origin) {
                named.push(origin);
            }
        }
        for origin in named {
            if room == 0 || !origin.starts_with("https://") || origin.contains(['"', '<', '>']) {
                continue;
            }
            room -= 1;
            let fonts = seen
                .details
                .iter()
                .any(|detail| detail.font_origins.contains(origin));
            let cross = if fonts { " crossorigin" } else { "" };
            self.add_to_head(
                "preconnect",
                &html,
                format!("<link rel=\"preconnect\" href=\"{origin}\"{cross}>"),
                format!("connect early to {origin}"),
            );
        }
    }

    fn font(&mut self, seen: &Seen<'_>) {
        let page = &self.entry.page;
        let html = page.document.root_element();
        let mut lists = seen.details.iter().map(|detail| &detail.fonts);
        let Some(first) = lists.next() else {
            return;
        };
        let shared: Vec<String> = first
            .iter()
            .filter(|url| lists.clone().all(|list| list.contains(url)))
            .filter(|url| {
                url.split(['?', '#'])
                    .next()
                    .and_then(|url| url.rsplit('.').next())
                    .is_some_and(|kind| kind.eq_ignore_ascii_case("woff2"))
            })
            .filter_map(|url| local_url(url, seen.url))
            .filter(|path| !path.contains(['"', '<', '>']) && !names_icons(path))
            .collect();
        let preloads = page
            .named("link")
            .any(|link| link.attr("rel") == Some("preload") && link.attr("as") == Some("font"));
        if preloads {
            return;
        }
        let [font] = shared.as_slice() else {
            if shared.len() > 1 {
                self.leave(
                    "preload-font",
                    &html,
                    format!(
                        "{} fonts load before the largest paint, and preloading all of them slows the rest",
                        shared.len()
                    ),
                );
            }
            return;
        };
        let href = self
            .entry
            .path
            .as_deref()
            .zip(self.site.folder.as_deref())
            .map_or_else(
                || font.clone(),
                |(path, folder)| relative_url(path, folder, font),
            );
        self.add_to_head(
            "preload-font",
            &html,
            format!(
                "<link rel=\"preload\" href=\"{href}\" as=\"font\" type=\"font/woff2\" crossorigin>"
            ),
            format!("preload {href}"),
        );
    }
}

pub(crate) fn names_icons(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    [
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

fn relative_url(page: &std::path::Path, folder: &std::path::Path, url: &str) -> String {
    let depth = page
        .strip_prefix(folder)
        .map_or(0, |rel| rel.components().count().saturating_sub(1));
    format!("{}{}", "../".repeat(depth), url.trim_start_matches('/'))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{names_icons, relative_url};

    #[test]
    fn font_urls_are_relative_to_the_page() {
        let folder = Path::new("/site");
        assert_eq!(
            relative_url(Path::new("/site/a/b.html"), folder, "/fonts/x.woff2"),
            "../fonts/x.woff2",
            "deep"
        );
        assert_eq!(
            relative_url(Path::new("/site/b.html"), folder, "/fonts/x.woff2"),
            "fonts/x.woff2",
            "top"
        );
        assert!(names_icons("Font Awesome 6"), "icons");
        assert!(!names_icons("Inter"), "text");
    }
}

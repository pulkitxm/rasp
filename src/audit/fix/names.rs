use std::collections::BTreeSet;

use scraper::ElementRef;

use super::edit::Change;
use super::remedies::{Doctor, WATCHED, fills_text, is_filled_later, is_left_out, is_placeholder};
use super::sources::{SourceFile, squeeze};
use super::tags::{Tag, Value};

struct Brand {
    name: &'static str,
    hosts: &'static [&'static str],
    words: &'static [&'static str],
    depth: usize,
}

const fn brand(
    name: &'static str,
    hosts: &'static [&'static str],
    words: &'static [&'static str],
    depth: usize,
) -> Brand {
    Brand {
        name,
        hosts,
        words,
        depth,
    }
}

const BRANDS: [Brand; 30] = [
    brand("Behance", &["behance.net"], &["behance"], 1),
    brand("Bitbucket", &["bitbucket.org"], &["bitbucket"], 2),
    brand("Bluesky", &["bsky.app"], &["bluesky", "bsky"], 2),
    brand("Codeberg", &["codeberg.org"], &["codeberg"], 2),
    brand("CodePen", &["codepen.io"], &["codepen"], 1),
    brand("Discord", &["discord.com", "discord.gg"], &["discord"], 2),
    brand("Docker Hub", &["hub.docker.com"], &["docker"], 3),
    brand("Dribbble", &["dribbble.com"], &["dribbble"], 1),
    brand("Facebook", &["facebook.com", "fb.com"], &["facebook"], 1),
    brand("GitHub", &["github.com"], &["github", "octocat"], 2),
    brand("GitLab", &["gitlab.com"], &["gitlab"], 2),
    brand("Hugging Face", &["huggingface.co"], &["huggingface"], 2),
    brand("Instagram", &["instagram.com"], &["instagram"], 1),
    brand("LinkedIn", &["linkedin.com"], &["linkedin"], 2),
    brand(
        "Mastodon",
        &["fosstodon.org", "hachyderm.io", "mastodon.social"],
        &["mastodon"],
        1,
    ),
    brand("Medium", &["medium.com"], &[], 1),
    brand("npm", &["npmjs.com"], &["npm"], 3),
    brand("ORCID", &["orcid.org"], &["orcid"], 1),
    brand("Pinterest", &["pinterest.com"], &["pinterest"], 1),
    brand("PyPI", &["pypi.org"], &["pypi"], 2),
    brand("Reddit", &["reddit.com"], &["reddit"], 2),
    brand("SoundCloud", &["soundcloud.com"], &["soundcloud"], 1),
    brand(
        "Stack Overflow",
        &["stackoverflow.com"],
        &["stackoverflow"],
        3,
    ),
    brand("Telegram", &["t.me", "telegram.me"], &["telegram"], 1),
    brand("Threads", &["threads.com", "threads.net"], &[], 1),
    brand("TikTok", &["tiktok.com"], &["tiktok"], 1),
    brand("Twitch", &["twitch.tv"], &["twitch"], 1),
    brand("Twitter", &["twitter.com"], &["twitter"], 1),
    brand("X", &["x.com"], &["twitter"], 1),
    brand("YouTube", &["youtube.com"], &["youtube"], 2),
];

const UNSURE: &str =
    "it holds only an icon, and nothing certain says where it leads; add an aria-label that does";
const SILENT: &str =
    "it holds only an icon, and nothing says what it does; add an aria-label that does";
const CONTRADICTED: &str = "its icon stands for something else than the site it leads to; add an aria-label that says what it is for";
const ALIKE: &str = "another link of the page with no name leads to another place on the same site; add an aria-label to each that tells them apart";
const WRITTEN: &str =
    "a script may write its name; if it does not, add an aria-label that says what it is for";

fn brand_of(address: &str) -> Option<&'static Brand> {
    const ACTIONS: [&str; 34] = [
        "about",
        "compose",
        "dialog",
        "embed",
        "explore",
        "feed",
        "hashtag",
        "help",
        "home",
        "intent",
        "issues",
        "join",
        "login",
        "marketplace",
        "messages",
        "new",
        "orgs",
        "pin",
        "playlist",
        "plugins",
        "post",
        "questions",
        "search",
        "settings",
        "share",
        "share.php",
        "sharearticle",
        "sharer",
        "sharer.php",
        "sharing",
        "signup",
        "sponsors",
        "submit",
        "watch",
    ];
    let rest = address
        .trim()
        .strip_prefix("https://")
        .or_else(|| address.trim().strip_prefix("http://"))
        .or_else(|| address.trim().strip_prefix("//"))?;
    if rest.contains('?') {
        return None;
    }
    let rest = rest.split('#').next().unwrap_or_default();
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.to_ascii_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    let found = BRANDS.iter().find(|brand| brand.hosts.contains(&host))?;
    let parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    let first = parts.first().copied().unwrap_or_default();
    let is_number = !first.is_empty() && first.chars().all(|c| c.is_ascii_digit());
    let acts = ACTIONS.contains(&first.to_ascii_lowercase().as_str());
    (parts.len() <= found.depth && !is_number && !acts).then_some(found)
}

fn inside<'a>(element: &ElementRef<'a>) -> Vec<ElementRef<'a>> {
    element
        .descendants()
        .skip(1)
        .filter_map(ElementRef::wrap)
        .collect()
}

fn is_hidden_within(part: &ElementRef<'_>, element: &ElementRef<'_>) -> bool {
    std::iter::once(*part)
        .chain(part.ancestors().filter_map(ElementRef::wrap))
        .take_while(|above| above.id() != element.id())
        .any(|above| is_left_out(&above))
}

fn says(value: Option<&str>) -> bool {
    value.is_some_and(|value| !value.trim().is_empty())
}

fn has_a_name(element: &ElementRef<'_>) -> bool {
    const UNREAD: [&str; 4] = ["noscript", "script", "style", "template"];
    let own = ["aria-label", "aria-labelledby", "title"]
        .iter()
        .any(|name| says(element.attr(name)));
    let bound = element
        .value()
        .attrs()
        .any(|(name, _)| name.ends_with(":aria-label") || name.ends_with(":title"));
    own || bound
        || element.descendants().any(|node| {
            let Some(text) = node.value().as_text() else {
                return ElementRef::wrap(node).is_some_and(|part| {
                    part.id() != element.id()
                        && ["alt", "aria-label", "aria-labelledby", "title"]
                            .iter()
                            .any(|name| says(part.attr(name)))
                        && !is_hidden_within(&part, element)
                });
            };
            !text.trim().is_empty()
                && node
                    .parent()
                    .and_then(ElementRef::wrap)
                    .is_some_and(|part| {
                        !UNREAD.contains(&part.value().name()) && !is_hidden_within(&part, element)
                    })
        })
}

fn holds_an_icon(parts: &[ElementRef<'_>]) -> bool {
    parts.iter().any(|part| {
        let name = part.value().name();
        matches!(name, "i" | "img" | "span" | "svg") || name.contains("icon")
    })
}

fn tells(title: &str) -> bool {
    const SAYS_NOTHING: [&str; 15] = [
        "artboard", "button", "glyph", "graphic", "group", "icon", "image", "img", "layer", "link",
        "logo", "path", "shape", "svg", "vector",
    ];
    let lower = title.to_lowercase();
    let is_a_file_name = !title.contains(' ') && lower == title && title.contains('-');
    (2..=80).contains(&title.chars().count())
        && title.starts_with(char::is_alphabetic)
        && !title.contains(['/', '\\', '_', '{', '}', '<', '>', '.', '#', '$'])
        && !is_a_file_name
        && !lower.contains("created with")
        && !is_placeholder(title)
        && !lower
            .split(|c: char| !c.is_alphabetic())
            .any(|word| SAYS_NOTHING.contains(&word))
}

fn titles(doctor: &Doctor<'_>, parts: &[ElementRef<'_>]) -> BTreeSet<String> {
    let page = &doctor.entry.page;
    let mut found = BTreeSet::new();
    for part in parts {
        let value = part.value();
        for name in ["alt", "aria-label", "title"] {
            found.extend(part.attr(name).map(squeeze));
        }
        if value.name() == "title" {
            found.extend([squeeze(&part.text().collect::<String>())]);
        }
        let drawn = value
            .attrs()
            .find(|(name, _)| matches!(*name, "xlink:href" | "href"))
            .map(|(_, target)| target)
            .filter(|_| value.name() == "use")
            .and_then(|target| target.strip_prefix('#'));
        if let Some(id) = drawn {
            let symbol = page
                .elements()
                .find(|element| element.value().id() == Some(id));
            let title = symbol.and_then(|symbol| {
                inside(&symbol)
                    .into_iter()
                    .find(|part| part.value().name() == "title")
            });
            found.extend(title.map(|title| squeeze(&title.text().collect::<String>())));
        }
    }
    _ = found.remove("");
    found
}

fn words(element: &ElementRef<'_>) -> BTreeSet<String> {
    const TELLING: [&str; 8] = [
        "class",
        "data-feather",
        "data-icon",
        "data-lucide",
        "href",
        "icon",
        "name",
        "src",
    ];
    element
        .value()
        .attrs()
        .map(|(name, value)| (name.trim_start_matches("xlink:"), value))
        .filter(|(name, _)| TELLING.contains(name))
        .flat_map(|(name, value)| {
            let value = if name == "src" || name == "href" {
                value.rsplit(['/', '#']).next().unwrap_or_default()
            } else {
                value
            };
            value
                .split(|c: char| !c.is_ascii_alphanumeric())
                .filter(|word| !word.is_empty())
                .map(str::to_ascii_lowercase)
                .collect::<Vec<_>>()
        })
        .collect()
}

fn contradicts(brand: &Brand, parts: &[ElementRef<'_>]) -> bool {
    const SIGNS: [&str; 31] = [
        "arrow", "book", "bug", "calendar", "chat", "chevron", "code", "comment", "download",
        "edit", "envelope", "external", "eye", "file", "fork", "heart", "history", "issue",
        "issues", "mail", "pen", "pencil", "phone", "play", "plus", "printer", "rss", "search",
        "share", "sponsor", "star",
    ];
    parts.iter().flat_map(words).any(|word| {
        let word = word.as_str();
        SIGNS.contains(&word)
            || (!brand.words.contains(&word)
                && BRANDS.iter().any(|other| other.words.contains(&word)))
    })
}

pub(crate) fn is_in_the_source(source: &SourceFile, tag: &Tag, name: &str) -> bool {
    let leads_there = tag
        .attr("href")
        .and_then(|href| match &href.value {
            Value::Static(address) => brand_of(address),
            _ => None,
        })
        .is_some_and(|brand| brand.name == name);
    leads_there
        || tag
            .close
            .and_then(|end| source.text.get(tag.span.end..end))
            .is_some_and(|inside| inside.contains(name))
}

impl Doctor<'_> {
    pub(crate) fn names(&mut self) {
        let page = &self.entry.page;
        let nameless: Vec<ElementRef<'_>> = page
            .elements()
            .filter(|element| match element.value().name() {
                "a" => element.attr("href").is_some(),
                "button" => true,
                _ => false,
            })
            .filter(|element| {
                !has_a_name(element)
                    && !std::iter::once(**element)
                        .chain(element.ancestors())
                        .filter_map(ElementRef::wrap)
                        .any(|above| is_left_out(&above))
            })
            .collect();
        for element in &nameless {
            self.name(element, &nameless);
        }
    }

    fn name(&mut self, element: &ElementRef<'_>, nameless: &[ElementRef<'_>]) {
        let is_link = element.value().name() == "a";
        let fix = if is_link { "link-name" } else { "button-name" };
        let parts = inside(element);
        let address = element.attr("href").unwrap_or_default();
        let brand = brand_of(address).filter(|_| is_link);
        let drawn_by_class = brand.is_some_and(|brand| {
            words(element)
                .iter()
                .any(|word| brand.words.contains(&word.as_str()))
        });
        if !holds_an_icon(&parts) && !drawn_by_class {
            return;
        }
        if self.is_written_later(element, &parts) {
            self.leave(fix, element, WRITTEN);
            return;
        }
        let titles = titles(self, &parts);
        let title = titles
            .first()
            .filter(|title| titles.len() == 1 && tells(title));
        let (name, note) = if let Some(title) = title {
            (title.as_str(), "the title of its icon")
        } else if let Some(brand) = brand {
            if contradicts(brand, &parts) {
                self.leave(fix, element, CONTRADICTED);
                return;
            }
            let has_a_double =
                nameless
                    .iter()
                    .filter_map(|other| other.attr("href"))
                    .any(|other| {
                        other.trim_end_matches('/') != address.trim_end_matches('/')
                            && brand_of(other).is_some_and(|other| other.name == brand.name)
                    });
            if has_a_double {
                self.leave(fix, element, ALIKE);
                return;
            }
            (brand.name, "the site it leads to")
        } else {
            self.leave(fix, element, if is_link { UNSURE } else { SILENT });
            return;
        };
        let watched = self.entry.selected_by("aria-label");
        let step = self.step(
            fix,
            element,
            element,
            Change::Set("aria-label", name.to_owned()),
            format!("set aria-label=\"{name}\", {note}"),
        );
        Self::unsafe_when(step, watched, WATCHED);
    }

    fn is_written_later(&self, element: &ElementRef<'_>, parts: &[ElementRef<'_>]) -> bool {
        let own = || parts.iter().chain([element]);
        let marks: BTreeSet<&str> = own()
            .map(ElementRef::value)
            .flat_map(|value| value.id().into_iter().chain(value.classes()))
            .collect();
        own().any(is_filled_later)
            || self
                .entry
                .scripts
                .iter()
                .any(|script| fills_text(script) && marks.iter().any(|mark| script.says(mark)))
    }
}

#[cfg(test)]
mod tests {
    use super::{brand_of, tells};

    #[test]
    fn only_the_front_door_of_a_known_site_names_a_link() {
        for (address, name) in [
            ("https://github.com/rust-lang", Some("GitHub")),
            ("https://github.com/rust-lang/rust/", Some("GitHub")),
            ("//www.GitHub.com/rust-lang#top", Some("GitHub")),
            ("https://github.com/rust-lang/rust/issues", None),
            ("https://github.com/sponsors/someone", None),
            ("https://github.community/x", None),
            ("https://twitter.com/rustlang", Some("Twitter")),
            ("https://twitter.com/intent/tweet?text=x", None),
            ("https://www.facebook.com/sharer/sharer.php?u=x", None),
            ("https://www.linkedin.com/in/someone", Some("LinkedIn")),
            ("https://www.youtube.com/watch?v=1", None),
            ("https://example.com/github.com", None),
            ("/github.com", None),
            ("#", None),
        ] {
            assert_eq!(brand_of(address).map(|brand| brand.name), name, "{address}");
        }
    }

    #[test]
    fn a_title_that_names_a_file_or_a_shape_says_nothing() {
        for title in ["Shopping cart", "GitHub", "E-mail", "Menü", "购物车"] {
            assert!(tells(title), "{title}");
        }
        for title in [
            "icon",
            "github-mark",
            "Icon/24/menu",
            "menu_open",
            "Group 3",
            "Created with Sketch.",
            "{{ title }}",
            "Our logo",
            "x",
        ] {
            assert!(!tells(title), "{title}");
        }
    }
}

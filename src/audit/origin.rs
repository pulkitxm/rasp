use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;
use scraper::ElementRef;

use super::page::Page;
use super::remedies::Kind;
use super::sources::squeeze;
use crate::hooks::git;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Folder {
    Itself(BTreeSet<PathBuf>),
    Built,
    Untracked,
}

const GENERATORS: [(&str, &[&str], &str); 24] = [
    ("astro.config.mjs", &["dist"], "astro build"),
    ("astro.config.ts", &["dist"], "astro build"),
    ("astro.config.js", &["dist"], "astro build"),
    ("next.config.js", &["out", ".next"], "next build"),
    ("next.config.mjs", &["out", ".next"], "next build"),
    ("next.config.ts", &["out", ".next"], "next build"),
    (
        "nuxt.config.ts",
        &["dist", ".output", "public"],
        "nuxt generate",
    ),
    (
        "nuxt.config.js",
        &["dist", ".output", "public"],
        "nuxt generate",
    ),
    ("gatsby-config.js", &["public"], "gatsby build"),
    ("gatsby-config.ts", &["public"], "gatsby build"),
    ("svelte.config.js", &["build", "dist"], "vite build"),
    ("docusaurus.config.js", &["build"], "docusaurus build"),
    ("docusaurus.config.ts", &["build"], "docusaurus build"),
    ("vite.config.js", &["dist", "build"], "vite build"),
    ("vite.config.mjs", &["dist", "build"], "vite build"),
    ("vite.config.ts", &["dist", "build"], "vite build"),
    ("angular.json", &["dist", "browser"], "ng build"),
    ("hugo.toml", &["public"], "hugo"),
    ("hugo.yaml", &["public"], "hugo"),
    ("_config.yml", &["_site", "public"], "jekyll build"),
    ("mkdocs.yml", &["site"], "mkdocs build"),
    ("book.toml", &["book"], "mdbook build"),
    ("conf.py", &["_build", "html", "build"], "sphinx-build"),
    (".eleventy.js", &["_site"], "eleventy"),
];

const OUTPUT_NAMES: [&str; 9] = [
    "dist", "build", "out", "_site", "output", ".output", "_build", "site", "public",
];

fn tracked(folder: &Path) -> BTreeSet<PathBuf> {
    git::paths(folder, &["ls-files", "-z", "--", "."])
        .unwrap_or_default()
        .into_iter()
        .map(|path| folder.join(path))
        .filter(|path| !path.is_symlink())
        .collect()
}

fn ancestors<'a>(folder: &'a Path, top: &'a Path) -> impl Iterator<Item = &'a Path> {
    folder
        .ancestors()
        .skip(1)
        .take_while(move |dir| dir.starts_with(top))
}

fn relative(folder: &Path, above: &Path) -> String {
    super::display(folder, above)
}

fn build_script(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join("package.json")).ok()?;
    let package: serde_json::Value = serde_json::from_str(&text).ok()?;
    let scripts = package.get("scripts")?.as_object()?;
    [
        "build",
        "generate",
        "docs:build",
        "build:docs",
        "site:build",
    ]
    .into_iter()
    .find(|name| scripts.contains_key(*name))
    .map(str::to_owned)
}

fn names_folder(dir: &Path, folder: &Path) -> bool {
    let rel = relative(folder, dir);
    if rel.is_empty() {
        return false;
    }
    let known_output = folder.file_name().is_some_and(|name| {
        OUTPUT_NAMES.contains(&name.to_string_lossy().as_ref()) && name != "public"
    });
    let Ok(package) = std::fs::read_to_string(dir.join("package.json")) else {
        return false;
    };
    let mentioned = serde_json::from_str::<serde_json::Value>(&package)
        .ok()
        .and_then(|json| json.get("scripts").map(ToString::to_string))
        .is_some_and(|scripts| {
            scripts
                .split(|c: char| !(c.is_alphanumeric() || matches!(c, '/' | '_' | '-' | '.')))
                .any(|word| word.trim_start_matches("./").trim_end_matches('/') == rel)
        });
    mentioned || (known_output && build_script(dir).is_some())
}

fn generator(dir: &Path, folder: &Path) -> Option<&'static str> {
    let rel = relative(folder, dir);
    let first = rel.split('/').next()?;
    GENERATORS
        .iter()
        .find(|(config, outputs, _)| outputs.contains(&first) && dir.join(config).is_file())
        .map(|(_, _, command)| *command)
}

fn blocks(page: &Page) -> Vec<String> {
    const SHORTEST: usize = 25;
    const SAMPLED: usize = 10;
    page.elements()
        .filter(|element| {
            matches!(
                element.value().name(),
                "p" | "h1" | "h2" | "h3" | "li" | "a" | "td" | "title" | "button"
            )
        })
        .flat_map(|element| {
            element
                .children()
                .filter_map(|child| child.value().as_text().map(|text| squeeze(text)))
                .collect::<Vec<_>>()
        })
        .filter(|text| text.len() >= SHORTEST)
        .take(SAMPLED)
        .collect()
}

fn written_elsewhere(pages: &[&Page], others: &[String]) -> bool {
    let wanted: HashSet<String> = pages
        .iter()
        .take(12)
        .flat_map(|page| blocks(page))
        .collect();
    if wanted.is_empty() || others.is_empty() {
        return false;
    }
    let all: Vec<String> = others.iter().map(|text| squeeze(text)).collect();
    let found = wanted
        .iter()
        .filter(|text| all.iter().any(|other| other.contains(text.as_str())))
        .count();
    found >= 2 && found * 10 >= wanted.len() * 3
}

pub(crate) fn classify(
    folder: &Path,
    root: &Path,
    pages: &[&Page],
    others: impl FnOnce() -> Vec<String>,
) -> Folder {
    let top = git::toplevel(folder).ok();
    let top = top
        .as_deref()
        .map_or(root, |top| if root.starts_with(top) { top } else { root });
    let built = ancestors(folder, top)
        .any(|dir| generator(dir, folder).is_some() || names_folder(dir, folder));
    if built || written_elsewhere(pages, &others()) {
        return Folder::Built;
    }
    let tracked = tracked(folder);
    if tracked.is_empty() {
        Folder::Untracked
    } else {
        Folder::Itself(tracked)
    }
}

pub(crate) fn build_command(folder: Option<&Path>, root: &Path) -> Option<String> {
    let top = folder
        .and_then(|folder| git::toplevel(folder).ok())
        .filter(|top| root.starts_with(top))
        .unwrap_or_else(|| root.to_path_buf());
    let dirs: Vec<&Path> =
        folder.map_or_else(|| vec![root], |folder| ancestors(folder, &top).collect());
    for dir in dirs {
        let command = build_script(dir)
            .map(|script| format!("{} run {script}", package_manager(dir, &top)))
            .or_else(|| {
                folder
                    .and_then(|folder| generator(dir, folder))
                    .map(str::to_owned)
            });
        if let Some(command) = command {
            let place = relative(dir, root);
            return Some(
                if dir == root || place.is_empty() || !dir.starts_with(root) {
                    command
                } else {
                    format!("cd {place} && {command}")
                },
            );
        }
    }
    None
}

fn package_manager(dir: &Path, top: &Path) -> &'static str {
    const LOCKS: [(&str, &str); 5] = [
        ("pnpm-lock.yaml", "pnpm"),
        ("yarn.lock", "yarn"),
        ("bun.lock", "bun"),
        ("bun.lockb", "bun"),
        ("package-lock.json", "npm"),
    ];
    dir.ancestors()
        .take_while(|above| above.starts_with(top))
        .find_map(|above| {
            LOCKS
                .iter()
                .find(|(lock, _)| above.join(lock).is_file())
                .map(|(_, manager)| *manager)
        })
        .unwrap_or("npm")
}

fn is_language(tag: &str) -> bool {
    static SHAPE: OnceLock<Option<Regex>> = OnceLock::new();
    SHAPE
        .get_or_init(|| Regex::new("^[a-zA-Z]{2,3}(-[a-zA-Z]{4})?(-([a-zA-Z]{2}|[0-9]{3}))?$").ok())
        .as_ref()
        .is_some_and(|shape| shape.is_match(tag))
}

const LANGUAGE_CONFIGS: [(&str, &str); 14] = [
    (
        "_config.yml",
        r#"(?m)^(?:lang|language|locale):\s*["']?([\w-]+)["']?\s*(?:#.*)?$"#,
    ),
    (
        "hugo.toml",
        r#"(?m)^\s*(?:languageCode|defaultContentLanguage)\s*=\s*["']([\w-]+)["']"#,
    ),
    (
        "config.toml",
        r#"(?m)^\s*(?:languageCode|defaultContentLanguage|default_language)\s*=\s*["']([\w-]+)["']"#,
    ),
    (
        "hugo.yaml",
        r#"(?m)^(?:languageCode|defaultContentLanguage):\s*["']?([\w-]+)"#,
    ),
    (
        "mkdocs.yml",
        r#"(?m)^\s+language:\s*["']?([\w-]+)["']?\s*$"#,
    ),
    ("book.toml", r#"(?m)^\s*language\s*=\s*["']([\w-]+)["']"#),
    ("conf.py", r#"(?m)^language\s*=\s*["']([\w-]+)["']"#),
    (
        "docusaurus.config.js",
        r#"defaultLocale:\s*["']([\w-]+)["']"#,
    ),
    (
        "docusaurus.config.ts",
        r#"defaultLocale:\s*["']([\w-]+)["']"#,
    ),
    ("astro.config.mjs", r#"defaultLocale:\s*["']([\w-]+)["']"#),
    ("astro.config.ts", r#"defaultLocale:\s*["']([\w-]+)["']"#),
    ("next.config.js", r#"defaultLocale:\s*["']([\w-]+)["']"#),
    ("next.config.mjs", r#"defaultLocale:\s*["']([\w-]+)["']"#),
    ("nuxt.config.ts", r#"defaultLocale:\s*["']([\w-]+)["']"#),
];

const ORIGIN_CONFIGS: [(&str, &str); 7] = [
    (
        "astro.config.mjs",
        r#"(?m)^\s*site:\s*["'](https://[^"']+)["']"#,
    ),
    (
        "astro.config.ts",
        r#"(?m)^\s*site:\s*["'](https://[^"']+)["']"#,
    ),
    ("_config.yml", r#"(?m)^url:\s*["']?(https://[^"'\s#]+)"#),
    (
        "hugo.toml",
        r#"(?mi)^\s*baseURL\s*=\s*["'](https://[^"']+)["']"#,
    ),
    ("mkdocs.yml", r#"(?m)^site_url:\s*["']?(https://[^"'\s#]+)"#),
    (
        "docusaurus.config.js",
        r#"(?m)^\s*url:\s*["'](https://[^"']+)["']"#,
    ),
    (
        "docusaurus.config.ts",
        r#"(?m)^\s*url:\s*["'](https://[^"']+)["']"#,
    ),
];

fn configured(root: &Path, folder: Option<&Path>, known: &[(&str, &str)]) -> BTreeSet<String> {
    let mut dirs = vec![root];
    dirs.extend(
        folder
            .into_iter()
            .flat_map(|folder| folder.ancestors().take_while(|dir| dir.starts_with(root))),
    );
    let mut found = BTreeSet::new();
    for dir in dirs {
        for (name, pattern) in known {
            let Ok(text) = std::fs::read_to_string(dir.join(name)) else {
                continue;
            };
            let Ok(pattern) = Regex::new(pattern) else {
                continue;
            };
            found.extend(
                pattern
                    .captures_iter(&text)
                    .filter_map(|hit| hit.get(1).map(|value| value.as_str().to_owned())),
            );
        }
    }
    found
}

#[derive(Debug, Default)]
pub(crate) struct Facts {
    language: Option<(String, Kind)>,
    pub(crate) origin: Option<String>,
}

fn meta<'a>(page: &'a Page, name: &str) -> Option<&'a str> {
    page.named("meta")
        .find(|meta| {
            ["name", "property", "http-equiv"].iter().any(|key| {
                meta.attr(key)
                    .is_some_and(|value| value.eq_ignore_ascii_case(name))
            })
        })
        .and_then(|meta: ElementRef<'a>| meta.attr("content"))
}

fn base_of(language: &str) -> String {
    language
        .split('-')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
}

fn agreed(languages: &[String]) -> Option<String> {
    let first = languages.first()?;
    languages
        .iter()
        .all(|other| base_of(other) == base_of(first))
        .then(|| first.clone())
}

fn lang_of(page: &Page, name: &str) -> Option<String> {
    page.named(name)
        .find_map(|element| element.attr("lang"))
        .map(|lang| lang.trim().to_owned())
        .filter(|lang| is_language(lang))
}

fn own_languages(page: &Page) -> Vec<String> {
    ["content-language", "language", "og:locale"]
        .into_iter()
        .filter_map(|name| meta(page, name))
        .map(|value| value.trim().replace('_', "-"))
        .filter(|value| is_language(value))
        .chain(
            ["body", "main"]
                .into_iter()
                .filter_map(|name| lang_of(page, name)),
        )
        .collect()
}

fn https_origin(url: &str) -> Option<String> {
    let url = url::Url::parse(url.trim()).ok()?;
    (url.scheme() == "https" && url.host_str().is_some())
        .then(|| url.origin().ascii_serialization())
}

fn page_origin(page: &Page) -> Option<String> {
    page.named("link")
        .find(|link| {
            link.attr("rel")
                .is_some_and(|rel| rel.eq_ignore_ascii_case("canonical"))
        })
        .and_then(|link| link.attr("href"))
        .or_else(|| meta(page, "og:url"))
        .and_then(https_origin)
}

fn only(found: &BTreeSet<String>) -> Option<String> {
    (found.len() == 1).then(|| found.first().cloned())?
}

impl Facts {
    pub(crate) fn gather(root: &Path, folder: Option<&Path>, pages: &[&Page]) -> Self {
        let config: Vec<String> = configured(root, folder, &LANGUAGE_CONFIGS)
            .into_iter()
            .filter(|language| is_language(language))
            .collect();
        let used: Vec<String> = pages
            .iter()
            .filter_map(|page| lang_of(page, "html").or_else(|| agreed(&own_languages(page))))
            .collect();
        let every: Vec<String> = config.iter().chain(&used).cloned().collect();
        let language = agreed(&every).and_then(|_| {
            if let Some(config) = config.first() {
                return Some((config.clone(), Kind::Safe));
            }
            let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
            for language in &used {
                *counts.entry(language).or_default() += 1;
            }
            let (most, _) = counts.into_iter().max_by_key(|(_, count)| *count)?;
            (used.len() * 2 > pages.len()).then(|| (most.to_owned(), Kind::Unsafe))
        });
        let mut origins = configured(root, folder, &ORIGIN_CONFIGS)
            .iter()
            .filter_map(|url| https_origin(url))
            .collect::<BTreeSet<_>>();
        origins.extend(pages.iter().filter_map(|page| page_origin(page)));
        Self {
            language,
            origin: only(&origins),
        }
    }

    pub(crate) fn language_of(&self, page: &Page) -> Option<(String, Kind)> {
        let own = own_languages(page);
        if !own.is_empty() {
            return agreed(&own).map(|language| (language, Kind::Safe));
        }
        let (language, kind) = self.language.clone()?;
        let base = base_of(&language);
        let elsewhere = page
            .display
            .split(['/', '.'])
            .flat_map(|part| [Some(part), part.rsplit_once(['-', '_']).map(|(_, end)| end)])
            .flatten()
            .any(|part| is_language_folder(part) && base_of(&part.replace('_', "-")) != base);
        let translated = page
            .named("link")
            .any(|link| link.attr("hreflang").is_some());
        (!elsewhere && !translated).then_some((language, kind))
    }
}

fn is_language_folder(part: &str) -> bool {
    const COMMON: [&str; 38] = [
        "ar", "bg", "bn", "ca", "cs", "da", "de", "el", "en", "es", "et", "fa", "fi", "fr", "he",
        "hi", "hr", "hu", "id", "it", "ja", "ko", "lt", "lv", "ms", "nl", "no", "pl", "pt", "ro",
        "ru", "sk", "sv", "th", "tr", "uk", "vi", "zh",
    ];
    let lower = part.to_ascii_lowercase();
    let (base, region) = lower.split_once(['-', '_']).unwrap_or((&lower, ""));
    COMMON.contains(&base) && (region.is_empty() || region.len() == 2 || region.len() == 4)
}

#[cfg(test)]
mod tests {
    use super::{Facts, Kind, Page, build_command, generator, names_folder, written_elsewhere};

    fn page(display: &str, html: &str) -> Page {
        Page::parse(display, html.to_owned())
    }

    #[test]
    fn language_comes_only_from_what_the_project_says() {
        let dir = tempfile::tempdir().unwrap();
        let bare = page("a.html", "<html><head></head></html>");
        let language =
            |pages: &[&Page], of: &Page| Facts::gather(dir.path(), None, pages).language_of(of);
        assert_eq!(language(&[], &bare), None, "nobody says it");
        let english = page("b.html", "<html lang=en-GB></html>");
        assert_eq!(
            language(&[&english], &bare),
            Some(("en-GB".to_owned(), Kind::Unsafe)),
            "the other pages say it"
        );
        let german = page("de/index.html", "<html></html>");
        let english = page("b.html", "<html lang=en></html>");
        assert_eq!(language(&[&english], &german), None, "german folder");
        let mixed = [
            page("b.html", "<html lang=en></html>"),
            page("c.html", "<html lang=fr></html>"),
        ];
        assert_eq!(language(&mixed.each_ref(), &bare), None, "they disagree");
        let own = page(
            "d.html",
            "<html><meta property=og:locale content=pt_BR></html>",
        );
        assert_eq!(
            language(&mixed.each_ref(), &own),
            Some(("pt-BR".to_owned(), Kind::Safe)),
            "itself"
        );
        std::fs::write(dir.path().join("mkdocs.yml"), "theme:\n  language: nl\n").unwrap();
        assert_eq!(
            language(&[], &bare),
            Some(("nl".to_owned(), Kind::Safe)),
            "config"
        );
        let english = page("b.html", "<html lang=en></html>");
        assert_eq!(language(&[&english], &bare), None, "config disagrees");
    }

    #[test]
    fn origin_is_the_one_every_page_names() {
        let dir = tempfile::tempdir().unwrap();
        let canonical = |url: &str| page("a.html", &format!("<link rel=canonical href={url}>"));
        let origin = |pages: &[Page]| {
            Facts::gather(dir.path(), None, &pages.iter().collect::<Vec<_>>()).origin
        };
        assert_eq!(
            origin(&[canonical("https://a.test/x"), canonical("https://a.test/y")]).as_deref(),
            Some("https://a.test"),
            "one"
        );
        assert_eq!(origin(&[canonical("http://a.test/x")]), None, "http");
        assert_eq!(
            origin(&[canonical("https://a.test/x"), canonical("https://b.test/y")]),
            None,
            "two"
        );
    }

    #[test]
    fn output_folders_are_known_by_their_project() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let dist = root.join("dist");
        std::fs::create_dir_all(&dist).unwrap();
        assert_eq!(generator(root, &dist), None, "no config");
        assert!(!names_folder(root, &dist), "no package.json");
        std::fs::write(root.join("astro.config.mjs"), "").unwrap();
        assert_eq!(generator(root, &dist), Some("astro build"), "astro");
        std::fs::write(
            root.join("package.json"),
            r#"{"scripts":{"build":"make pages"}}"#,
        )
        .unwrap();
        assert!(names_folder(root, &dist), "build script");
        assert!(!names_folder(root, &root.join("docs")), "another folder");
        std::fs::write(root.join("pnpm-lock.yaml"), "").unwrap();
        assert_eq!(
            build_command(Some(&dist), root).as_deref(),
            Some("pnpm run build"),
            "command"
        );
    }

    #[test]
    fn text_that_is_also_written_elsewhere_means_there_is_a_source() {
        let built = page(
            "a.html",
            "<p>A sentence that is long enough to compare.</p><p>Another sentence that is long enough.</p>",
        );
        let pages = [&built];
        assert!(
            written_elsewhere(
                &pages,
                &["# Hi\n\nA sentence that is long\nenough to compare.\n\nAnother sentence that is long enough.".to_owned()]
            ),
            "markdown source"
        );
        assert!(
            !written_elsewhere(&pages, &["Something else".to_owned()]),
            "none"
        );
    }
}

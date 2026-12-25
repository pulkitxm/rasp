use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;
use scraper::ElementRef;

use super::bundled::bundle_of;
use super::journal::below;
use super::languages::{COMMON_WORDS, LANGUAGES};
use super::makers::{Makers, Place, names_as_output};
use super::page::Page;
use super::remedies::Kind;
use super::sources::squeeze;
use crate::hooks::git;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Nature {
    Itself(BTreeSet<PathBuf>),
    Built,
    Untracked,
}

const GENERATORS: [(&str, &[&str], &str); 32] = [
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
    ("hugo.yml", &["public"], "hugo"),
    ("hugo.json", &["public"], "hugo"),
    ("_config.yml", &["_site", "public"], "jekyll build"),
    ("mkdocs.yml", &["site"], "mkdocs build"),
    ("book.toml", &["book"], "mdbook build"),
    ("conf.py", &["_build", "html", "build"], "sphinx-build"),
    (".eleventy.js", &["_site"], "eleventy"),
    ("eleventy.config.js", &["_site"], "eleventy"),
    ("eleventy.config.mjs", &["_site"], "eleventy"),
    ("eleventy.config.cjs", &["_site"], "eleventy"),
    ("svelte.config.ts", &["build", "dist"], "vite build"),
    ("webpack.config.js", &["dist", "build"], "webpack"),
    ("webpack.config.cjs", &["dist", "build"], "webpack"),
];

const OUTPUT_NAMES: [&str; 9] = [
    "dist", "build", "out", "_site", "output", ".output", "_build", "site", "public",
];

fn tracked(folder: &Path) -> BTreeSet<PathBuf> {
    git::paths(folder, &["ls-files", "-z", "--", "."])
        .unwrap_or_default()
        .into_iter()
        .map(|path| below(folder, &path))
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
    crate::audit::discover::relative(folder, above)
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

fn generator(dir: &Path, folder: &Path) -> Option<&'static str> {
    let rel = relative(folder, dir);
    let first = rel.split('/').next()?;
    let here = || {
        GENERATORS
            .iter()
            .filter(|(config, _, _)| dir.join(config).is_file())
    };
    here()
        .find(|(_, outputs, _)| outputs.contains(&first))
        .or_else(|| {
            const NOT_ONLY_SITES: [&str; 5] = [
                "jekyll build",
                "ng build",
                "sphinx-build",
                "vite build",
                "webpack",
            ];
            here().find(|(config, _, command)| {
                !NOT_ONLY_SITES.contains(command) || names_as_output(dir, config, folder)
            })
        })
        .map(|(_, _, command)| *command)
        .or_else(|| {
            ["config.toml", "config.yaml", "config.yml"]
                .iter()
                .filter(|config| {
                    let folders = ["archetypes", "content", "layouts", "themes"];
                    config.ends_with("toml")
                        || first == "public"
                            && folders.iter().any(|folder| dir.join(folder).is_dir())
                })
                .filter_map(|config| std::fs::read_to_string(dir.join(config)).ok())
                .any(|config| config.to_ascii_lowercase().contains("baseurl"))
                .then_some("hugo")
        })
}

fn blocks(page: &Page) -> Vec<String> {
    const SHORTEST: usize = 25;
    const SAMPLED: usize = 10;
    page.elements()
        .filter(|element| {
            matches!(
                element.value().name(),
                "p" | "h1" | "h2" | "h3" | "li" | "a" | "td" | "button"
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

fn written_elsewhere(
    pages: &[&Page],
    found_in: impl FnOnce(&[String]) -> (usize, Option<String>),
) -> Option<String> {
    let wanted: BTreeSet<String> = pages
        .iter()
        .take(12)
        .flat_map(|page| blocks(page))
        .collect();
    if wanted.is_empty() {
        return None;
    }
    let wanted: Vec<String> = wanted.into_iter().collect();
    let least = if wanted.len() > 2 { 2 } else { 1 };
    let (found, place) = found_in(&wanted);
    (found >= least && found * 10 >= wanted.len() * 3).then(|| {
        format!(
            "the text of its pages is also in {}",
            place.as_deref().unwrap_or("other files")
        )
    })
}

fn is_marked_generated(folder: &Path, top: &Path) -> bool {
    std::iter::once(folder)
        .chain(ancestors(folder, top))
        .any(|dir| {
            let Ok(text) = std::fs::read_to_string(dir.join(".gitattributes")) else {
                return false;
            };
            let mut marked = ignore::gitignore::GitignoreBuilder::new(dir);
            for line in text.lines() {
                let mut words = line.split_whitespace();
                if let Some(pattern) = words.next()
                    && words.any(|word| {
                        matches!(word, "linguist-generated" | "linguist-generated=true")
                    })
                {
                    drop(marked.add_line(None, pattern));
                }
            }
            marked.build().is_ok_and(|marked| {
                marked
                    .matched_path_or_any_parents(folder.join("index.html"), false)
                    .is_ignore()
            })
        })
}

fn is_plain_output(dir: &Path, folder: &Path) -> bool {
    folder.file_name().is_some_and(|name| {
        OUTPUT_NAMES.contains(&name.to_string_lossy().as_ref()) && name != "public"
    }) && !relative(folder, dir).is_empty()
        && build_script(dir).is_some()
}

fn is_ignored(folder: &Path, top: &Path) -> bool {
    git::ignored(top, &[&relative(folder, top)]).is_ok_and(|ignored| !ignored.is_empty())
}

pub(crate) fn classify(
    folder: &Path,
    root: &Path,
    pages: &[&Page],
    found_in: impl FnOnce(&[String]) -> (usize, Option<String>),
) -> (Nature, String, BTreeMap<PathBuf, String>) {
    let project = git::toplevel(folder).ok();
    let top = project
        .as_deref()
        .map_or(root, |top| if root.starts_with(top) { top } else { root });
    let tracked = tracked(folder);
    let quick = ancestors(folder, top).find_map(|dir| {
        generator(dir, folder)
            .map(|command| format!("{command} makes it"))
            .or_else(|| {
                is_plain_output(dir, folder).then(|| "package.json has a build script".to_owned())
            })
    });
    if let Some(why) = quick {
        return (Nature::Built, why, BTreeMap::new());
    }
    let place = Place { root, top, folder };
    let makers = Makers::of(&place);
    let made = makers
        .whole
        .map(|by| format!("{by} writes it"))
        .or_else(|| {
            is_marked_generated(folder, top)
                .then(|| ".gitattributes marks it as generated".to_owned())
        })
        .or_else(|| written_elsewhere(pages, found_in));
    if let Some(why) = made {
        return (Nature::Built, why, BTreeMap::new());
    }
    if !tracked.is_empty() {
        let mut parts = makers.parts;
        for page in pages {
            let Some(bundle) = bundle_of(page) else {
                continue;
            };
            let path = below(root, &page.display);
            if path.parent() == Some(folder) {
                let why = format!("{} loads {bundle}, which a bundler names", page.display);
                return (Nature::Built, why, BTreeMap::new());
            }
            _ = parts
                .entry(path)
                .or_insert_with(|| "the bundler that names its scripts writes the file".to_owned());
        }
        return (Nature::Itself(tracked), String::new(), parts);
    }
    if project.is_some() && is_ignored(folder, top) {
        return (Nature::Built, "git ignores it".to_owned(), BTreeMap::new());
    }
    (Nature::Untracked, String::new(), BTreeMap::new())
}

pub(crate) fn as_told(folder: &Path, root: &Path) -> (Nature, BTreeMap<PathBuf, String>) {
    let tracked = tracked(folder);
    if tracked.is_empty() {
        return (Nature::Untracked, BTreeMap::new());
    }
    let project = git::toplevel(folder).ok();
    let top = project
        .as_deref()
        .map_or(root, |top| if root.starts_with(top) { top } else { root });
    let place = Place { root, top, folder };
    let makers = Makers::of(&place);
    (Nature::Itself(tracked), makers.parts)
}

pub(crate) fn build_command(folder: &Path, root: &Path) -> Option<String> {
    let top = git::toplevel(folder)
        .ok()
        .filter(|top| root.starts_with(top))
        .unwrap_or_else(|| root.to_path_buf());
    for dir in ancestors(folder, &top) {
        let command = build_script(dir)
            .map(|script| format!("{} run {script}", package_manager(dir, &top)))
            .or_else(|| generator(dir, folder).map(str::to_owned));
        if let Some(command) = command {
            let place = relative(dir, root);
            return Some(
                if dir == root || place.is_empty() || !dir.starts_with(root) {
                    command
                } else if place.contains(char::is_whitespace) {
                    format!("cd \"{place}\" && {command}")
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
    let lower = tag.to_ascii_lowercase();
    let (base, region) = lower.split_once('-').unwrap_or((&lower, ""));
    if !LANGUAGES.split(' ').any(|known| known == base) || region == "uk" {
        return false;
    }
    SHAPE
        .get_or_init(|| Regex::new("^[a-zA-Z]{2,3}(-[a-zA-Z]{4})?(-([a-zA-Z]{2}|[0-9]{3}))?$").ok())
        .as_ref()
        .is_some_and(|shape| shape.is_match(tag))
}

const LANGUAGE_CONFIGS: [(&str, &str); 17] = [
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
        "hugo.yml",
        r#"(?m)^(?:languageCode|defaultContentLanguage):\s*["']?([\w-]+)"#,
    ),
    (
        "config.yaml",
        r#"(?m)^(?:languageCode|defaultContentLanguage):\s*["']?([\w-]+)"#,
    ),
    (
        "config.yml",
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

fn without_script_comments(script: &str) -> String {
    let mut out = String::with_capacity(script.len());
    let mut rest = script.chars().peekable();
    let mut quote = None;
    while let Some(c) = rest.next() {
        if let Some(open) = quote {
            out.push(c);
            if c == '\\' {
                out.extend(rest.next());
            } else if c == open || (c == '\n' && open != '`') {
                quote = None;
            }
        } else if c == '/' && rest.peek() == Some(&'/') {
            while rest.next_if(|c| *c != '\n').is_some() {}
        } else if c == '/' && rest.peek() == Some(&'*') {
            _ = rest.next();
            let mut before = ' ';
            for c in rest.by_ref() {
                if before == '*' && c == '/' {
                    break;
                }
                before = c;
            }
            out.push(' ');
        } else {
            quote = matches!(c, '"' | '\'' | '`').then_some(c);
            out.push(c);
        }
    }
    out
}

fn locales(root: &Path, folder: &Path) -> BTreeSet<String> {
    const LISTS: &str = r"(?s)\blocales:\s*\[(.*)";
    const TABLES: &str = r"(?mi)^\s*\[languages\.([\w-]+)\]";
    let known: Vec<(&str, &str)> = LANGUAGE_CONFIGS
        .iter()
        .filter(|(name, _)| name.ends_with("js") || name.ends_with("ts"))
        .map(|(name, _)| (*name, LISTS))
        .collect();
    let mut found: BTreeSet<String> = configured(root, folder, &known)
        .iter()
        .flat_map(|rest| strings_to_bracket(rest))
        .map(str::to_ascii_lowercase)
        .collect();
    let tables = [("hugo.toml", TABLES), ("config.toml", TABLES)];
    found.extend(
        configured(root, folder, &tables)
            .iter()
            .map(|name| name.to_ascii_lowercase()),
    );
    let beside = std::fs::read_dir(root).into_iter().flatten().flatten();
    found.extend(beside.filter_map(|entry| {
        let name = entry.file_name().to_str()?.to_ascii_lowercase();
        let part = name.strip_prefix("_config.")?.strip_suffix(".yml")?;
        is_language_folder(part).then(|| part.to_owned())
    }));
    found
}

fn strings_to_bracket(list: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut depth = 1_usize;
    let mut rest = list;
    while let Some(at) = rest.find(['[', ']', '"', '\'', '`']) {
        let (_, next) = rest.split_at(at);
        let after = next.get(1..).unwrap_or_default();
        rest = after;
        if next.starts_with('[') {
            depth += 1;
        } else if next.starts_with(']') {
            depth -= 1;
            if depth == 0 {
                break;
            }
        } else if let Some((text, more)) = next
            .chars()
            .next()
            .and_then(|quote| after.split_once(quote))
        {
            found.push(text);
            rest = more;
        }
    }
    found
}

fn configured(root: &Path, folder: &Path, known: &[(&str, &str)]) -> BTreeSet<String> {
    let mut dirs = vec![root];
    dirs.extend(folder.ancestors().take_while(|dir| dir.starts_with(root)));
    let mut found = BTreeSet::new();
    for dir in dirs {
        for (name, pattern) in known {
            let Ok(mut text) = std::fs::read_to_string(dir.join(name)) else {
                continue;
            };
            if name.ends_with("js") || name.ends_with("ts") {
                text = without_script_comments(&text);
            }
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
    locales: BTreeSet<String>,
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
        .find_map(|element| element.attr("lang").or_else(|| element.attr("xml:lang")))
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
            ["html", "body", "main"]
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

pub(crate) const UNNAMED: &str = "nothing in the project says which language the page is in";
const OTHER: &str = "the project names a language, but this page seems to be in another one";

impl Facts {
    pub(crate) fn gather(root: &Path, folder: &Path, pages: &[&Page]) -> Self {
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
            locales: locales(root, folder),
            origin: only(&origins),
        }
    }

    pub(crate) fn language_of(&self, page: &Page) -> Result<(String, Kind), &'static str> {
        let own = own_languages(page);
        if !own.is_empty() {
            let language = agreed(&own).ok_or(OTHER)?;
            let base = base_of(&language);
            let elsewhere = page
                .display
                .split(['/', '.'])
                .any(|part| self.is_other(part, &base));
            return (!elsewhere && !mostly_not(page, &base) && !reads_as_another(page, &base))
                .then_some((language, Kind::Safe))
                .ok_or(OTHER);
        }
        let (language, kind) = self.language.clone().ok_or(UNNAMED)?;
        let base = base_of(&language);
        let elsewhere = page
            .display
            .split(['/', '.'])
            .flat_map(|part| [Some(part), part.rsplit_once(['-', '_']).map(|(_, end)| end)])
            .flatten()
            .any(|part| self.is_other(part, &base));
        let translated = page
            .named("link")
            .any(|link| link.attr("hreflang").is_some());
        (!elsewhere && !translated && !mostly_not(page, &base) && !reads_as_another(page, &base))
            .then_some((language, kind))
            .ok_or(OTHER)
    }

    fn is_other(&self, part: &str, base: &str) -> bool {
        (is_language_folder(part) || self.locales.contains(&part.to_ascii_lowercase()))
            && base_of(&part.replace('_', "-")) != base
    }

    pub(crate) fn has_translations(&self, folder: &Path) -> bool {
        let base = self
            .language
            .as_ref()
            .map(|(language, _)| base_of(language));
        self.locales.len() > 1
            || self
                .locales
                .iter()
                .any(|locale| base.as_ref().is_some_and(|base| base_of(locale) != *base))
            || folder
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(is_language_folder)
    }
}

fn reads_as_another(page: &Page, base: &str) -> bool {
    const FEWEST: usize = 4;
    const READ: usize = 3000;
    if !COMMON_WORDS.iter().any(|(language, _)| *language == base) {
        return false;
    }
    let mut counts = [0_usize; COMMON_WORDS.len()];
    let mut all = 0_usize;
    let blocks = page.elements().filter(|element| {
        matches!(
            element.value().name(),
            "p" | "li" | "h1" | "h2" | "h3" | "td" | "blockquote"
        )
    });
    for text in blocks.flat_map(|block| block.children()) {
        let Some(text) = text.value().as_text() else {
            continue;
        };
        for word in text
            .split(|c: char| !c.is_alphabetic())
            .filter(|word| !word.is_empty())
        {
            let word = word.to_lowercase();
            all += 1;
            for (count, (_, common)) in counts.iter_mut().zip(COMMON_WORDS) {
                *count += usize::from(common.contains(&word.as_str()));
            }
        }
        if all > READ {
            break;
        }
    }
    let own = COMMON_WORDS
        .iter()
        .zip(counts)
        .find(|((language, _), _)| *language == base)
        .map_or(0, |(_, count)| count);
    counts
        .iter()
        .any(|count| *count >= FEWEST && *count * 10 >= all && *count > own * 3)
}

fn mostly_not(page: &Page, base: &str) -> bool {
    let Some(body) = page.named("body").next() else {
        return false;
    };
    let (mut all, mut other) = (0_usize, 0_usize);
    let mut left = vec![(*body, false)];
    while let Some((node, foreign)) = left.pop() {
        if let Some(text) = node.value().as_text() {
            let length = text.split_whitespace().map(str::len).sum::<usize>();
            all += length;
            other += if foreign { length } else { 0 };
            continue;
        }
        let foreign = ElementRef::wrap(node)
            .and_then(|element| element.attr("lang"))
            .filter(|lang| !lang.trim().is_empty())
            .map_or(foreign, |lang| base_of(lang.trim()) != base);
        let silent = ElementRef::wrap(node)
            .is_some_and(|element| matches!(element.value().name(), "script" | "style"));
        if !silent {
            left.extend(node.children().map(|child| (child, foreign)));
        }
    }
    other > 0 && other * 2 >= all
}

fn is_language_folder(part: &str) -> bool {
    let lower = part.to_ascii_lowercase();
    let (base, region) = lower.split_once(['-', '_']).unwrap_or((&lower, ""));
    LANGUAGES.split(' ').any(|known| known == base)
        && (region.is_empty() || region.len() == 2 || region.len() == 4)
}

#[cfg(test)]
mod tests {
    use super::{Facts, Kind, Page, build_command, generator, is_plain_output, written_elsewhere};

    fn page(display: &str, html: &str) -> Page {
        Page::parse(display, html.to_owned())
    }

    #[test]
    fn language_comes_only_from_what_the_project_says() {
        let dir = tempfile::tempdir().unwrap();
        let bare = page("a.html", "<html><head></head></html>");
        let language = |pages: &[&Page], of: &Page| {
            Facts::gather(dir.path(), dir.path(), pages)
                .language_of(of)
                .ok()
        };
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
            Facts::gather(dir.path(), dir.path(), &pages.iter().collect::<Vec<_>>()).origin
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
        assert!(!is_plain_output(root, &dist), "no package.json");
        std::fs::write(root.join("astro.config.mjs"), "").unwrap();
        assert_eq!(generator(root, &dist), Some("astro build"), "astro");
        std::fs::write(
            root.join("package.json"),
            r#"{"scripts":{"build":"make pages"}}"#,
        )
        .unwrap();
        assert!(is_plain_output(root, &dist), "build script");
        assert!(!is_plain_output(root, &root.join("docs")), "another folder");
        std::fs::write(root.join("pnpm-lock.yaml"), "").unwrap();
        assert_eq!(
            build_command(&dist, root).as_deref(),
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
            written_elsewhere(&pages, |all| (all.len(), Some("a.md".to_owned())))
                .is_some_and(|why| why.ends_with("a.md")),
            "markdown source"
        );
        assert_eq!(written_elsewhere(&pages, |_| (0, None)), None, "none");
    }

    #[test]
    fn a_comment_or_another_language_folder_says_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("astro.config.mjs");
        let language = |display: &str| {
            let page = page(display, "<html></html>");
            Facts::gather(dir.path(), dir.path(), &[&page])
                .language_of(&page)
                .ok()
                .map(|(language, _)| language)
        };
        std::fs::write(
            &config,
            "const a = 'http://x'; // defaultLocale: 'en'\n/* defaultLocale: 'en' */",
        )
        .unwrap();
        assert_eq!(language("a.html"), None, "comments");
        std::fs::write(
            &config,
            "site: 'https://x', defaultLocale: 'en', locales: ['en', 'norsk', \"nb\"]",
        )
        .unwrap();
        assert_eq!(language("a.html").as_deref(), Some("en"), "config");
        for other in ["nb/a.html", "norsk/a.html", "ka/a.html", "pt-br/a.html"] {
            assert_eq!(language(other), None, "{other}");
        }
    }
}

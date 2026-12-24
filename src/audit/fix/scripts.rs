use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::OnceLock;

use regex::Regex;

use super::page::{Page, attributes, has_scheme, local_target, runs_as_script};
use super::runtime::{Own, asks_for, listed, loads_more, own_code, pushed, read_payload};
use crate::audit::discover::Folder;

const ONLY_MEASURE: [&str; 13] = [
    "//cdn.usefathom.com/",
    "//gc.zgo.at/",
    "//js.sentry-cdn.com/",
    "//plausible.io/js/",
    "//scripts.simpleanalyticscdn.com/",
    "//static.cloudflareinsights.com/",
    "//static.hotjar.com/",
    "//umami.is/",
    "//cloud.umami.is/",
    "//www.clarity.ms/",
    "//www.google-analytics.com/",
    "//ssl.google-analytics.com/",
    "//www.googletagmanager.com/gtag/",
];

#[derive(Debug, Default)]
pub(crate) struct Memo(RefCell<HashMap<String, bool>>);

impl Memo {
    pub(crate) fn recall(&self, question: &str, answer: impl FnOnce() -> bool) -> bool {
        if let Some(known) = self.0.borrow().get(question) {
            return *known;
        }
        let found = answer();
        _ = self.0.borrow_mut().insert(question.to_owned(), found);
        found
    }
}

#[derive(Debug)]
pub(crate) struct Script {
    text: String,
    words: OnceCell<HashSet<String>>,
    imports: OnceCell<Vec<Import>>,
    lists: OnceCell<Option<(String, Vec<String>)>>,
    loaders: Vec<String>,
    asks: OnceCell<HashSet<String>>,
    parts: Memo,
    known: Memo,
}

#[derive(Debug, Clone)]
struct Import {
    target: String,
    dynamic: bool,
}

impl Deref for Script {
    type Target = str;

    fn deref(&self) -> &str {
        &self.text
    }
}

fn pattern(known: &'static OnceLock<Option<Regex>>, text: &str) -> Option<&'static Regex> {
    known.get_or_init(|| Regex::new(text).ok()).as_ref()
}

pub(super) fn data_key(name: &str) -> String {
    let mut out = String::new();
    let mut parts = name.split('-');
    out.push_str(parts.next().unwrap_or_default());
    for part in parts {
        let mut letters = part.chars();
        out.extend(letters.next().map(|c| c.to_ascii_uppercase()));
        out.push_str(letters.as_str());
    }
    out
}

fn is_code(address: &str) -> bool {
    address
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .skip_while(|c| c.is_whitespace() || c.is_control())
        .take(11)
        .map(|c| c.to_ascii_lowercase())
        .eq("javascript:".chars())
}

pub(super) fn only_measures(url: &str) -> bool {
    ONLY_MEASURE.iter().any(|known| url.contains(known))
}

impl Script {
    fn new(text: String) -> Self {
        Self::from(Own::from(text))
    }

    fn from(own: Own) -> Self {
        Self {
            text: own.text,
            loaders: own.loaders,
            asks: OnceCell::new(),
            words: OnceCell::new(),
            imports: OnceCell::new(),
            lists: OnceCell::new(),
            parts: Memo::default(),
            known: Memo::default(),
        }
    }

    fn asks(&self) -> &HashSet<String> {
        self.asks.get_or_init(|| asks_for(&self.text))
    }

    fn lists(&self) -> Option<&(String, Vec<String>)> {
        self.lists
            .get_or_init(|| Some(listed(&self.text)).filter(|(_, files)| !files.is_empty()))
            .as_ref()
    }

    fn imports(&self) -> &[Import] {
        static IMPORTS: OnceLock<Option<Regex>> = OnceLock::new();
        self.imports.get_or_init(|| {
            pattern(
                &IMPORTS,
                r#"\b(?:(import\s*\()|import|from)(?:\s|//[^\n]*\n|/\*[^*]*\*+(?:[^/*][^*]*\*+)*/)*["'`]([^"'`\s]+)["'`]"#,
            )
            .into_iter()
            .flat_map(|imports| imports.captures_iter(&self.text))
            .filter_map(|found| {
                Some(Import {
                    target: found.get(2)?.as_str().to_owned(),
                    dynamic: found.get(1).is_some(),
                })
            })
            .collect()
        })
    }

    pub(crate) fn recall(&self, question: &str, answer: impl FnOnce() -> bool) -> bool {
        self.known.recall(question, answer)
    }

    fn loads_from_elsewhere(&self) -> bool {
        static ANY: OnceLock<Option<Regex>> = OnceLock::new();
        static NAMED: OnceLock<Option<Regex>> = OnceLock::new();
        static SOURCES: OnceLock<Option<Regex>> = OnceLock::new();
        static MADE: OnceLock<Option<Regex>> = OnceLock::new();
        static SETS: OnceLock<Option<Regex>> = OnceLock::new();
        static FETCHES: OnceLock<Option<Regex>> = OnceLock::new();
        static WRITES: OnceLock<Option<Regex>> = OnceLock::new();
        let text = self.text.as_str();
        let has = |known: &'static OnceLock<Option<Regex>>, shape: &str| {
            pattern(known, shape).is_none_or(|shape| shape.is_match(text))
        };
        if has(
            &ANY,
            concat!(
                r#"\bsrc:\s*["'`][^"'`\s]+\.m?js["'`?]|\bgetScript\(|\beval\b|\bFunction\(\s*[^)\s]"#,
                r#"|(?i:<|%3c|\\x3c|\\u003c)(?i:script\b|s(?:c(?:r(?:i(?:pt?)?)?)?)?["'`])"#,
                r#"|(?i:["'`]s(?:c(?:r(?:ip?)?)?)?["'`])\s*\+\s*["'`]"#,
                r#"|(?i:createElement)\(\s*(?:["'`]\w*["'`]\s*[^)\s,]|\[)"#,
                r#"|\bimport\((?:\s|//[^\n]*\n|/\*[^*]*\*+(?:[^/*][^*]*\*+)*/)*(?:[^"'`\s)/]|`[^`]*\$\{)"#,
            ),
        ) {
            return true;
        }
        if has(&FETCHES, r"\bfetch\(|\bXMLHttpRequest\b")
            && has(
                &WRITES,
                r"\b(?:inner|outer)HTML\s*\+?=|\binsertAdjacentHTML\b|\bcreateContextualFragment\b|\bsetHTMLUnsafe\b|\bDOMParser\b",
            )
        {
            return true;
        }
        if !has(&NAMED, r#"(?i)["'`]script["'`]"#) {
            return false;
        }
        let urls: Vec<&str> = pattern(&SOURCES, r#"\.src\s*=\s*["'`]([^"'`\s]*)["'`]"#)
            .into_iter()
            .flat_map(|sources| sources.captures_iter(text))
            .filter_map(|found| found.get(1))
            .map(|url| url.as_str())
            .collect();
        let count = |known: &'static OnceLock<Option<Regex>>, shape: &str| {
            pattern(known, shape).map_or(usize::MAX, |shape| shape.find_iter(text).count())
        };
        let made = count(
            &MADE,
            r#"(?i)\b(?:createElement|jsxs?|jsxDEV)\)?\(\s*["'`]script["'`]"#,
        );
        let set = count(
            &SETS,
            r#"\.src\s*(?:\|\||\?\?|\+)?=[^=]|["'`]src["'`]\s*[,\]]"#,
        );
        made.max(set) > urls.len() || urls.iter().any(|url| !only_measures(url))
    }

    fn puts_together(&self, name: &str) -> bool {
        self.parts
            .recall(name, || is_put_together(&self.text, name))
    }

    fn says(&self, name: &str) -> bool {
        let plain = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-');
        if !name.chars().all(plain) {
            return self.text.contains(name);
        }
        self.words
            .get_or_init(|| {
                self.text
                    .split(|c: char| !plain(c))
                    .filter(|word| !word.is_empty())
                    .map(str::to_owned)
                    .collect()
            })
            .contains(name)
    }
}

pub(super) fn takes_classes(script: &str) -> bool {
    static SITES: OnceLock<Option<Regex>> = OnceLock::new();
    static PLAIN: OnceLock<Option<Regex>> = OnceLock::new();
    static FIRST: OnceLock<Option<Regex>> = OnceLock::new();
    let sites = pattern(
        &SITES,
        concat!(
            r"className\s*\+?=\s*[^=\s]|\bclassName\s*:|classList\s*(?:\?\.)?\[",
            r#"|\[["'`]class(?:Name|List)["'`]\]|classList\s*=|\.classList\s*[;,\n]"#,
            r#"|removeAttribute\(\s*["'`]class["'`]"#,
            r"|classList\s*\??\.\s*(?:add|toggle|replace)\s*(?:\?\.)?\(",
            r"|classList\s*\??\.\s*value\s*\+?=\s*[^=\s]",
            r#"|[aA]ttribute(?:NS)?\([^()\n]{0,80}?["'`]class["'`]\s*,"#,
            r"|attributes\s*\.\s*class|\battr\(\s*\{[^{}]*\bclass\b|className\s*/\*|outerHTML\s*=",
            r#"|\battr\(\s*["'`]class["'`]\s*,|\b(?:add|toggle|switch)Class\("#,
        ),
    );
    let plain = pattern(
        &PLAIN,
        concat!(
            r#"^\s*(?:"[^"\n]*"|'[^'\n]*'|`[^`$\n]*`)\s*"#,
            r#"(?:,\s*(?:"[^"\n]*"|'[^'\n]*'|`[^`$\n]*`)\s*)*(?:[;)}]|$|\n\s*(?:[A-Za-z}\]/$]|$))"#,
            r#"|^\s*[\w.!=&| ()]{1,80}\?\s*(?:"[^"\n]*"|'[^'\n]*')\s*:\s*(?:"[^"\n]*"|'[^'\n]*')\s*(?:[;,)}]|$|\n\s*(?:[A-Za-z}\]/$]|$))"#,
        ),
    );
    let first = pattern(&FIRST, r#"^\s*(?:"[^"\n]*"|'[^'\n]*'|`[^`$\n]*`)\s*,"#);
    let (Some(sites), Some(plain), Some(first)) = (sites, plain, first) else {
        return true;
    };
    sites.find_iter(script).any(|site| {
        let said = site.as_str();
        let from = if said.contains('=') {
            site.end() - said.chars().next_back().map_or(0, char::len_utf8)
        } else {
            site.end()
        };
        let rest: &str = script.get(from..).unwrap_or_default();
        let near = (0..=300.min(rest.len()))
            .rev()
            .find_map(|end| rest.get(..end))
            .unwrap_or_default();
        let one = said.contains("toggle") || said.ends_with(':') || said.contains('=');
        !(plain.is_match(near) || (one && first.is_match(near)))
    })
}

fn is_put_together(script: &str, name: &str) -> bool {
    let joined = script.contains(".join(")
        && name.split_once(['-', '_']).is_some_and(|(first, _)| {
            ['"', '\'', '`']
                .iter()
                .any(|mark| script.contains(&format!("{mark}{first}{mark}")))
        });
    if joined {
        return true;
    }
    name.match_indices(['-', '_']).any(|(at, _)| {
        let start = name.get(..=at).unwrap_or_default();
        let end = name.get(at..).unwrap_or_default();
        script.match_indices(start).any(|(at, _)| {
            script
                .get(at + start.len()..)
                .is_some_and(|rest| rest.starts_with(['"', '\'', '`', '$']))
        }) || script.match_indices(end).any(|(at, _)| {
            script
                .get(..at)
                .is_some_and(|before| before.ends_with(['"', '\'', '`', '}']))
        })
    })
}

fn sets_an_id(script: &str) -> bool {
    static SITES: OnceLock<Option<Regex>> = OnceLock::new();
    pattern(
        &SITES,
        r#"\.id\s*(?:\|\||\?\?|\+)?=[^=]|["'`]id["'`]\s*[,)\]]|\battributes\.id\b|\battr\(\s*\{[^{}]*\bid\b"#,
    )
    .is_none_or(|sites| sites.is_match(script))
}

pub(super) fn may_switch(scripts: &[Rc<Script>], name: &str) -> bool {
    let says = |name: &str| {
        scripts
            .iter()
            .any(|script| script.says(name) || script.puts_together(name))
    };
    match name.strip_prefix('[') {
        Some("open") => true,
        Some(attribute) => {
            says(attribute)
                || attribute
                    .strip_prefix("data-")
                    .is_some_and(|key| says(&data_key(key)))
        }
        None if name.starts_with('#') => {
            says(name.trim_start_matches('#'))
                || scripts
                    .iter()
                    .any(|script| script.recall("sets an id", || sets_an_id(script)))
        }
        None => name.strip_prefix('.').is_some_and(says),
    }
}

#[derive(Default)]
pub(super) struct Scripts {
    loaded: HashMap<PathBuf, Option<Rc<Script>>>,
}

#[derive(Default)]
pub(super) struct Loaded {
    pub(super) scripts: Vec<Rc<Script>>,
    pub(super) unseen: bool,
    pub(super) running: bool,
    pub(super) bindings: Option<Rc<Script>>,
}

impl Scripts {
    fn read(&mut self, path: &Path) -> Option<Rc<Script>> {
        if let Some(known) = self.loaded.get(path) {
            return known.clone();
        }
        let script = std::fs::read(path)
            .ok()
            .map(|bytes| own_code(path, String::from_utf8_lossy(&bytes).into_owned()))
            .map(|own| Rc::new(Script::from(own)));
        drop(self.loaded.insert(path.to_path_buf(), script.clone()));
        script
    }

    fn follow(
        &mut self,
        folder: &Folder,
        (path, first, module): (&Path, &Script, bool),
        found: &mut Loaded,
    ) {
        let mut left: Vec<(PathBuf, Import)> = first
            .imports()
            .iter()
            .filter(|import| module || import.dynamic)
            .map(|import| (path.to_path_buf(), import.clone()))
            .collect();
        let mut seen = HashSet::new();
        while let Some((from, import)) = left.pop() {
            let import = import.target;
            if has_scheme(&import) || import.starts_with("//") {
                found.unseen = true;
                continue;
            }
            if !import.starts_with(['.', '/']) {
                continue;
            }
            let Some(target) = local_target(folder, &from, &import) else {
                found.unseen = true;
                continue;
            };
            let target = target.canonicalize().unwrap_or(target);
            if !seen.insert(target.clone()) {
                continue;
            }
            if let Some(script) = self.read(&target) {
                left.extend(
                    script
                        .imports()
                        .iter()
                        .map(|import| (target.clone(), import.clone())),
                );
                found.scripts.push(script);
            }
        }
    }

    fn also(&mut self, file: Option<PathBuf>, found: &mut Loaded) {
        match file.and_then(|file| self.read(&file)) {
            Some(script) => {
                found.running = true;
                if !found.scripts.iter().any(|known| Rc::ptr_eq(known, &script)) {
                    found.scripts.push(script);
                }
            }
            None => found.unseen = true,
        }
    }

    fn preloaded(&mut self, folder: &Folder, path: &Path, page: &Page, found: &mut Loaded) {
        for link in page.named("link") {
            let href = link.attr("href").unwrap_or_default();
            let script = link
                .attr("as")
                .is_some_and(|kind| kind.trim().eq_ignore_ascii_case("script"));
            if script && !only_measures(href) {
                self.also(page.local(folder, path, href), found);
            }
        }
    }

    fn of_next(
        &mut self,
        folder: &Folder,
        path: &Path,
        page: &Page,
        payload: &str,
        found: &mut Loaded,
    ) {
        let addresses = |name: &'static str, attribute: &'static str| {
            page.named(name)
                .filter_map(move |element| element.attr(attribute))
                .filter(|address| address.contains("/_next/static/"))
        };
        let Some((base, _)) = addresses("script", "src").find_map(|src| src.split_once("static/"))
        else {
            return;
        };
        let payload = read_payload(payload);
        found.unseen |= payload.holds_code;
        let mut left = payload.files;
        let mut seen = HashSet::new();
        let mut read = 0;
        loop {
            for script in found.scripts.get(read..).unwrap_or_default() {
                left.extend(
                    script
                        .lists()
                        .into_iter()
                        .flat_map(|(_, files)| files)
                        .cloned(),
                );
            }
            read = found.scripts.len();
            let Some(file) = left.pop() else {
                break;
            };
            if !seen.insert(file.clone()) {
                continue;
            }
            if file.contains(".css") {
                found.unseen |= !addresses("link", "href").any(|href| href.contains(file.as_str()));
            } else {
                self.also(page.local(folder, path, &format!("{base}{file}")), found);
            }
        }
        let loaders: HashSet<&String> = found
            .scripts
            .iter()
            .flat_map(|script| &script.loaders)
            .collect();
        found.unseen |= !loaders.is_empty()
            && found
                .scripts
                .iter()
                .any(|script| loaders.iter().any(|id| script.asks().contains(*id)));
        found.unseen |= found.scripts.iter().any(|script| {
            script.recall("loads more", || {
                loads_more(script.lists().map_or(script, |(text, _)| text))
                    || script.contains("__next_s") && script.contains("push([\"")
            })
        });
    }

    pub(super) fn of(&mut self, folder: &Folder, path: &Path, page: &Page) -> Loaded {
        let mut found = Loaded::default();
        let mut payload = String::new();
        for element in page.named("script") {
            let module = element
                .attr("type")
                .is_some_and(|kind| kind.trim().eq_ignore_ascii_case("module"));
            if !module && element.attr("nomodule").is_some() {
                continue;
            }
            let (script, from) = if let Some(src) = element.attr("src") {
                let file = page.local(folder, path, src);
                let script = file.as_deref().and_then(|file| self.read(file));
                let (Some(file), Some(script)) = (file, script) else {
                    found.unseen |= (module || runs_as_script(&element)) && !only_measures(src);
                    continue;
                };
                (script, file)
            } else if attributes(&element).any(|(name, _)| name == "href") {
                found.unseen = true;
                continue;
            } else {
                let text = element.text().collect::<String>();
                if let Some(data) = pushed(&text) {
                    payload.push_str(&data);
                    continue;
                }
                (Rc::new(Script::new(text)), path.to_path_buf())
            };
            let maps = element
                .attr("type")
                .is_some_and(|kind| kind.trim().eq_ignore_ascii_case("importmap"));
            found.unseen |= maps;
            if module || runs_as_script(&element) {
                found.running = true;
                self.follow(folder, (&from, &script, module), &mut found);
            }
            found.scripts.push(script);
        }
        found.unseen |= page.named("iframe").any(|frame| {
            frame
                .attr("srcdoc")
                .is_some_and(|inside| inside.contains('<'))
                || frame
                    .attr("src")
                    .is_some_and(|src| page.local(folder, path, src).is_some())
        });
        self.preloaded(folder, path, page, &mut found);
        self.of_next(folder, path, page, &payload, &mut found);
        let handlers: String = page
            .elements()
            .flat_map(|element| {
                attributes(&element)
                    .filter_map(|(name, value)| {
                        let code = percent_encoding::percent_decode_str(value).decode_utf8_lossy();
                        if name.starts_with("on") {
                            Some(format!("{value}\n"))
                        } else if is_code(&code) {
                            Some(format!("{code}\n"))
                        } else {
                            None
                        }
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        if !handlers.is_empty() {
            found.running = true;
            found.scripts.push(Rc::new(Script::new(handlers)));
        }
        let bindings: String = page
            .elements()
            .flat_map(|element| {
                attributes(&element)
                    .filter(|(name, _)| {
                        name.starts_with([':', '@'])
                            || ["data-", "ng-", "v-", "x-"]
                                .iter()
                                .any(|start| name.starts_with(start))
                    })
                    .map(|(_, code)| format!("{code}\n"))
                    .collect::<Vec<_>>()
            })
            .collect();
        if !bindings.is_empty() && (found.running || found.unseen) {
            found.bindings = Some(Rc::new(Script::new(bindings)));
        }
        found.unseen |= found
            .scripts
            .iter()
            .any(|script| script.recall("loads from elsewhere", || script.loads_from_elsewhere()));
        found
    }
}

#[cfg(test)]
mod tests {
    use super::{Script, Scripts, may_switch};
    use crate::audit::discover::Folder;
    use crate::audit::fix::page::Page;
    use std::rc::Rc;

    #[test]
    fn names_that_a_script_may_switch() {
        let script = [Rc::new(Script::new(
            "b.className = t ? 'box open' : 'box'; x.dataset.isOn = 1; y.setAttribute('aria-busy', 1); k = 'md:h-10'".to_owned(),
        ))];
        for name in [
            ".open",
            ".box",
            "[data-is-on",
            "[aria-busy",
            "[open",
            ".md:h-10",
        ] {
            assert!(may_switch(&script, name), "{name}");
        }
        let parts = [Rc::new(Script::new(
            "b.className = `t-${t}`; c.classList.add('is-' + s, `${s}_on`)".to_owned(),
        ))];
        for name in [".t-dark", ".is-open", ".big_on"] {
            assert!(may_switch(&parts, name), "{name}");
        }
        for name in [".tt-dark", ".isopen", ".big_off"] {
            assert!(!may_switch(&parts, name), "{name}");
        }
        let named = [Rc::new(Script::new("document.body.id = 'dark'".to_owned()))];
        assert!(may_switch(&named, "#dark"));
        assert!(may_switch(&named, "#light"), "any id may go");
        assert!(may_switch(&script, "#box"));
        assert!(!may_switch(&script, "#light"));
        for name in [".ope", ".opened", "[data-on", "[hidden", ".md:h-1x", ""] {
            assert!(!may_switch(&script, name), "{name}");
        }
    }

    #[test]
    fn modules_are_followed_and_scripts_from_elsewhere_are_known_to_be_missing() {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, text: &str| std::fs::write(dir.path().join(name), text).unwrap();
        write("m.js", "import './g.js'; import x from \"react\";");
        write("g.js", "import('./m.js'); g()");
        write("far.js", "export * from 'https://cdn.example/x.js'");
        let folder = Folder {
            dir: dir.path().to_path_buf(),
            mount: String::new(),
        };
        let of = |html: &str| {
            let page = Page::parse("a.html", html.to_owned());
            let loaded = Scripts::default().of(&folder, &dir.path().join("a.html"), &page);
            (loaded.scripts.len(), loaded.unseen)
        };
        assert_eq!(of("<script type=module src=m.js></script>"), (3, false));
        assert_eq!(of("<script src=m.js></script>"), (1, false));
        assert_eq!(of("<script type=module src=far.js></script>"), (1, true));
        assert_eq!(
            of("<script src=https://cdn.tailwindcss.com></script>"),
            (0, true)
        );
        assert_eq!(of("<script src=gone.js></script>"), (0, true));
        assert_eq!(of("<script>import('./g.js')</script>"), (3, false));
        assert_eq!(of("<script>import('./gone.js')</script>"), (1, true));
        assert_eq!(of("<script>import(/* a */ './g.js')</script>"), (3, false));
        for code in [
            "import(u)",
            "import(/* @vite-ignore */ u)",
            "import(/* a * b *//* c */u)",
            "import( // a\n u)",
            "import(`./${u}.js`)",
        ] {
            assert_eq!(of(&format!("<script>{code}</script>")), (1, true), "{code}");
        }
        assert!(of("<script type=importmap>{}</script>").1);
        for inside in [
            "<svg><script href='g.js'></script></svg>",
            "<svg><script xlink:href='g.js'></script></svg>",
            "<iframe srcdoc='&lt;script>x()&lt;/script>'></iframe>",
            "<iframe src=a.html></iframe>",
        ] {
            write("a.html", "");
            assert!(of(inside).1, "{inside}");
        }
        assert!(!of("<iframe src=https://player.example/x></iframe>").1);
        let gtag = "https://www.googletagmanager.com/gtag/js";
        let made = "s=d.createElement('script');s.src=";
        for (code, unseen) in [
            (format!("{made}'{gtag}'"), false),
            (format!("{made}u;{made}'{gtag}'"), true),
            (
                format!("function add(u){{{made}u}}add('{gtag}');add('/w.js')"),
                true,
            ),
            (
                "document.write(unescape('%3Cscript src=\"/w.js\"%3E'))".to_owned(),
                true,
            ),
            (
                "s=d.createElement('scr'+'ipt');s.src='/w.js'".to_owned(),
                true,
            ),
            ("s=d.createElement('SCRIPT');s['src']=u".to_owned(), true),
            ("document.write('<scr'+'ipt src=/w.js>')".to_owned(), true),
            (
                "document.write('\\\\x3Cscript src=/w.js>')".to_owned(),
                true,
            ),
            (
                "Object.assign(d.createElement('script'),{src})".to_owned(),
                true,
            ),
            (format!("{made}w?'{gtag}':'/w.js'"), true),
            ("fetch(u).then(t=>eval(t))".to_owned(), true),
            ("fetch(u).then(t=>{e.innerHTML=t})".to_owned(), true),
            ("fetch(u).then(t=>{e.textContent=t})".to_owned(), false),
            ("add('scr'+'ipt',u)".to_owned(), true),
            ("(0,r.jsx)('script',{ src:u })".to_owned(), true),
            ("e.innerHTML='<b>x</b>'".to_owned(), false),
        ] {
            assert_eq!(of(&format!("<script>{code}</script>")).1, unseen, "{code}");
        }
        let tag = |url: &str| {
            format!("<script>j=d.createElement('script');j.async=true;j.src='{url}?id='+i</script>")
        };
        assert_eq!(
            of(&tag("https://www.googletagmanager.com/gtm.js")),
            (1, true)
        );
        assert_eq!(
            of(&tag("https://www.googletagmanager.com/gtag/js")),
            (1, false)
        );
        assert_eq!(of(&tag("/own.js")), (1, true));
        assert_eq!(
            of("<script type=text/x-data src=gone.js></script>"),
            (0, false)
        );
        let measured =
            "<script async src=\"https://www.googletagmanager.com/gtag/js?id=1\"></script>";
        assert_eq!(of(measured), (0, false));
    }
}

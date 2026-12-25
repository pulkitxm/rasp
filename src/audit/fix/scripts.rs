use std::borrow::Cow;
use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::OnceLock;

use regex::Regex;

use super::page::{Page, attributes, has_scheme, local_target, runs_as_script};
use super::runtime::{Own, asks_for, is_media, listed, loads_more, own_code, pushed, read_payload};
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

pub(crate) type Shape = OnceLock<Option<Regex>>;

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
    given: OnceCell<HashSet<String>>,
    imports: OnceCell<Vec<Import>>,
    lists: OnceCell<Option<(String, Vec<String>)>>,
    loaders: Vec<String>,
    asks: OnceCell<HashSet<String>>,
    selected: OnceCell<HashSet<String>>,
    is_data: bool,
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

fn is_plain(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-')
}

fn closed_up(text: String) -> String {
    static GAPS: OnceLock<Option<Regex>> = OnceLock::new();
    match pattern(&GAPS, r"([(\[])\s+|[ \t]+([)\]])").map(|gaps| gaps.replace_all(&text, "$1$2")) {
        Some(Cow::Owned(closed)) => closed,
        _ => text,
    }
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
            text: closed_up(own.text),
            loaders: own.loaders,
            asks: OnceCell::new(),
            selected: OnceCell::new(),
            words: OnceCell::new(),
            given: OnceCell::new(),
            imports: OnceCell::new(),
            lists: OnceCell::new(),
            is_data: false,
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

    pub(crate) fn matches(&self, known: &'static Shape, shape: &str) -> bool {
        self.recall(&format!("\0{known:p}"), || {
            pattern(known, shape).is_none_or(|shape| shape.is_match(&self.text))
        })
    }

    fn loads_from_elsewhere(&self) -> bool {
        static ANY: OnceLock<Option<Regex>> = OnceLock::new();
        static NAMED: OnceLock<Option<Regex>> = OnceLock::new();
        static SOURCES: OnceLock<Option<Regex>> = OnceLock::new();
        static MADE: OnceLock<Option<Regex>> = OnceLock::new();
        static SETS: OnceLock<Option<Regex>> = OnceLock::new();
        static FUNCTIONS: OnceLock<Option<Regex>> = OnceLock::new();
        static FRAMES: OnceLock<Option<Regex>> = OnceLock::new();
        static INSIDE: OnceLock<Option<Regex>> = OnceLock::new();
        static SNIPPETS: OnceLock<Option<Regex>> = OnceLock::new();
        let text = pattern(
            &SNIPPETS,
            concat!(
                r"\(function\(h,\s*o,\s*t,\s*j,\s*a,\s*r\)\s*\{[^/`]{0,600}\}\)\(window,\s*document,\s*",
                r#"["']https://static\.hotjar\.com/c/hotjar-["'],\s*["']\.js\?sv=["']\)"#,
                r"|\(function\(i,\s*s,\s*o,\s*g,\s*r,\s*a,\s*m\)\s*\{[^/`]{0,600}\}\)\(window,\s*document,\s*",
                r#"["']script["'],\s*["'](?:https:)?//www\.google-analytics\.com/analytics\.js["'],\s*["']ga["']\)"#,
            ),
        )
        .map_or(Cow::Borrowed(self.text.as_str()), |snippets| {
            snippets.replace_all(&self.text, "")
        });
        let text = text.as_ref();
        let has = |known: &'static OnceLock<Option<Regex>>, shape: &str| {
            pattern(known, shape).is_none_or(|shape| shape.is_match(text))
        };
        if has(
            &ANY,
            concat!(
                r#"\bsrc:\s*["'`][^"'`\s]+\.m?js["'`?]|\bgetScript\(|\beval\s*\(|[=,(:]\s*(?:(?:window|globalThis|self)\.)?eval\b"#,
                r#"|(?i:<|%3c|\\x3c|\\u003c)(?i:script\b|s(?:c(?:r(?:i(?:pt?)?)?)?)?["'`])"#,
                r#"|(?i:["'`]s(?:c(?:r(?:ip?)?)?)?["'`])\s*\+\s*["'`]"#,
                r#"|(?i:createElement)\(\s*(?:["'`]\w*["'`]\s*[^)\s,]|\[)"#,
                r#"|\bimport\((?:\s|//[^\n]*\n|/\*[^*]*\*+(?:[^/*][^*]*\*+)*/)*(?:[^"'`\s)/]|`[^`]*\$\{)"#,
            ),
        ) {
            return true;
        }
        let made = pattern(&FUNCTIONS, r"\bFunction\(\s*([^)\s][^)]*)")
            .into_iter()
            .flat_map(|made| made.captures_iter(text))
            .filter_map(|found| found.get(1))
            .any(|code| {
                let code: String = code
                    .as_str()
                    .chars()
                    .filter(|c| !matches!(c, '"' | '\'' | '`' | ' ' | ';'))
                    .collect();
                !matches!(code.as_str(), "returnthis" | "r,regeneratorRuntime=r")
            });
        let frames = has(&FRAMES, r"\biframe\b")
            && has(
                &INSIDE,
                r#"["'`](?:[^"'`\s:/]|/[^"'`\s:/])[^"'`\s:]*\.x?html?(?:[?\#][^"'`]*)?["'`]"#,
            );
        if made || frames {
            return true;
        }
        if !has(&NAMED, r#"(?i)["'`]script["'`]"#) {
            return false;
        }
        let urls: Vec<&str> = pattern(
            &SOURCES,
            r#"(?:\.src\s*=|["'`]src["'`]\s*,)\s*["'`]([^"'`\s]*)["'`]"#,
        )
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

    pub(crate) fn counts(&self, tag: &str) -> bool {
        static LINKS: Shape = OnceLock::new();
        static METAS: Shape = OnceLock::new();
        let (known, more) = if tag == "link" {
            (
                &LINKS,
                r"|\[(?:(?:href|rel|crossorigin)\]|href[*^]=|rel[~^*|]?=[^\]]*preconnect)[^)]*?",
            )
        } else {
            (&METAS, "")
        };
        let chosen =
            format!(r#"\(["'`](?i:(?:[^"'`]*[\s>,+~])?{tag}(?:\s*[,:][^"'`]*{more})?)["'`]\)"#);
        let placed =
            format!(r#"|\(["'`](?i:(?:[^"'`]*[\s>,+~])?{tag}:(?:first|last|eq|nth|only|lt|gt))"#);
        let shape = [
            r"(?s)\[[\w$,\s]+\]\s*=\s*(?:\[\.{3}|Array\.from\()?[\w$.]*(?:getElementsByTagName|querySelectorAll|\$|jQuery)",
            &chosen,
            r"|(?:getElementsByTagName|querySelectorAll|\$|jQuery|\.find)",
            &chosen,
            r"(?:\s*(?:(?:\?\.)?\[|\.slice\()|.*?(?:[\w$)\]]\[\d+\]|\.(?:item|eq|get|at)\(\d|\.(?:first|last)\(|\.forEach\((?:function)?\s*\(?\s*[\w$]+\s*,))",
            "|querySelector",
            &chosen,
            &placed,
            r#"|\bhead\b["'`)\[\]\d]*\.(?:children|childNodes)(?:\[|\.item\()"#,
            r#"|(?:document\.|["'`])head["'`)\[\]\d]*\.firstElementChild\."#,
        ]
        .concat();
        self.matches(known, &shape)
    }

    pub(crate) fn selects(&self, attribute: &str) -> bool {
        static SELECTED: Shape = OnceLock::new();
        self.selected
            .get_or_init(|| {
                pattern(
                    &SELECTED,
                    r#"\[\s*([\w:-]+)\s*(?:[~|^$*]?=|\](?:["'`:>.\\]|\s+[\w.\#>*\[]))"#,
                )
                .into_iter()
                .flat_map(|names| names.captures_iter(&self.text))
                .filter_map(|found| Some(found.get(1)?.as_str().to_owned()))
                .collect()
            })
            .contains(attribute)
    }

    fn gives(&self, name: &str) -> bool {
        static CUTS: Shape = OnceLock::new();
        if !name.chars().all(is_plain)
            || self.matches(
                &CUTS,
                r#"\.(?:slice|substr|substring)\(1\)|\.replace\(["'`/^]*\\?\."#,
            )
        {
            return self.says(name);
        }
        self.given
            .get_or_init(|| {
                const FINDS: [&str; 2] = ["getElementById(", "getElementsByClassName("];
                let mut found = HashSet::new();
                let mut from = 0;
                for word in self.text.split(|c: char| !is_plain(c)) {
                    let before = self.text.get(..from).unwrap_or_default();
                    from += word.len();
                    from += self
                        .text
                        .get(from..)
                        .and_then(|rest| rest.chars().next())
                        .map_or(0, char::len_utf8);
                    let only_finds = before.ends_with('.')
                        || before
                            .strip_suffix(['"', '\'', '`'])
                            .is_some_and(|before| FINDS.iter().any(|call| before.ends_with(call)));
                    if !word.is_empty() && !only_finds {
                        _ = found.insert(word.to_owned());
                    }
                }
                found
            })
            .contains(name)
    }

    fn puts_together(&self, name: &str) -> bool {
        self.parts
            .recall(name, || is_put_together(&self.text, name))
    }

    pub(crate) fn says(&self, name: &str) -> bool {
        if !name.chars().all(is_plain) {
            return self.text.contains(name);
        }
        self.words
            .get_or_init(|| {
                self.text
                    .split(|c: char| !is_plain(c))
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

fn sets_an_id(script: &Script) -> bool {
    static SITES: Shape = OnceLock::new();
    script.matches(
        &SITES,
        concat!(
            r#"\.id\s*(?:\|\||\?\?|\+)?=[^=]|["'`]id["'`]\s*[,)\]]|\battributes\.id\b"#,
            r"|\battr\(\s*\{[^{}]*\bid\b|<\w[^<>]*\sid=|\bassign\([^)]*\bid\b",
        ),
    )
}

fn sets_any_attribute(script: &Script) -> bool {
    static SITES: Shape = OnceLock::new();
    script.matches(
        &SITES,
        r#"\bsetAttribute\(\s*[^"'`\s]|\w\[\w+\]\s*=\s*\w+\[\w+\]"#,
    )
}

fn works_out_an_id(script: &Script) -> bool {
    static SITES: Shape = OnceLock::new();
    script.matches(
        &SITES,
        concat!(
            r#"\.id\s*(?:(?:\|\||\?\?|\+)=|=\s*(?:[^=\s"'`]|["'`][^"'`\n]*["'`]\s*[+.]|`[^`]*\$\{))"#,
            r#"|["'`]id["'`]\s*(?:[)\]]|,\s*(?:[^\s"'`]|["'`][^"'`\n]*["'`]\s*[+.]|`[^`]*\$\{))"#,
            r#"|\battributes\.id\b|\battr\(\s*\{[^{}]*\bid\b|<\w[^<>]*\sid=\\?["'`]?\s*(?:\+|\$\{|["'`]\s*[+.])"#,
        ),
    )
}

fn has_text_in(scripts: &[Rc<Script>]) -> bool {
    static FETCHES: Shape = OnceLock::new();
    static READS: Shape = OnceLock::new();
    static WRITES: Shape = OnceLock::new();
    let any = |known, shape| scripts.iter().any(|script| script.matches(known, shape));
    any(&FETCHES, r"\bfetch\b|\bXMLHttpRequest\b")
        && any(
            &READS,
            r"\.text\s*\(\s*\)|\bresponseText\b|\bresponseXML\b|\.response\b",
        )
        && any(
            &WRITES,
            concat!(
                r#"\b(?:inner|outer)HTML\s*\+?=\s*(?:[^=\s"'`]|["'][^"'\n]*["']\s*\+|`[^`]*\$\{)"#,
                r"|\b(?:inner|outer)HTML\s*:|\b__html\b|\binsertAdjacentHTML\b|\bdocument\.write",
                r"|\bcreateContextualFragment\b|\bsetHTMLUnsafe\b|\bDOMParser\b",
            ),
        )
}

fn may_run(address: &str) -> bool {
    let path = address.split(['?', '#']).next().unwrap_or_default();
    !is_media(address) || path.to_ascii_lowercase().ends_with(".svg")
}

pub(super) fn may_switch(scripts: &[Rc<Script>], name: &str, off: bool) -> bool {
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
                || attribute.starts_with("aria-") && says(&data_key(attribute))
        }
        None if name.starts_with('#') => {
            let any = |sets: fn(&Script) -> bool| scripts.iter().any(|script| sets(script));
            let named = || says(name.trim_start_matches('#'));
            any(sets_an_id) && (off || named() || any(works_out_an_id))
                || !off && named() && any(sets_any_attribute)
        }
        None => name.strip_prefix('.').is_some_and(|name| {
            if off {
                says(name)
            } else {
                scripts
                    .iter()
                    .any(|script| script.gives(name) || script.puts_together(name))
            }
        }),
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
                let mut script = Script::new(text);
                script.is_data = element
                    .attr("type")
                    .is_some_and(|kind| kind.to_ascii_lowercase().contains("json"));
                (Rc::new(script), path.to_path_buf())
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
        let inside = page
            .named("iframe")
            .flat_map(|frame| {
                let inside: Vec<&str> = attributes(&frame)
                    .filter(|(name, _)| *name == "src" || name.starts_with("data-"))
                    .map(|(_, address)| address)
                    .collect();
                inside
            })
            .chain(page.named("embed").filter_map(|frame| frame.attr("src")))
            .chain(page.named("object").filter_map(|frame| frame.attr("data")))
            .any(|src| may_run(src) && page.local(folder, path, src).is_some());
        found.unseen |= inside
            || page
                .named("iframe")
                .filter_map(|frame| frame.attr("srcdoc"))
                .any(|inside| inside.contains('<'));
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
            .filter(|script| !script.is_data)
            .any(|script| script.recall("loads from elsewhere", || script.loads_from_elsewhere()))
            || has_text_in(&found.scripts);
        found
    }
}

#[cfg(test)]
mod tests {
    use super::{Script, Scripts, has_text_in, may_switch};
    use crate::audit::discover::Folder;
    use crate::audit::fix::page::Page;
    use std::path::{Path, PathBuf};
    use std::rc::Rc;

    const HOTJAR: &str = "(function(h,o,t,j,a,r){h.hj=h.hj||function(){(h.hj.q=h.hj.q||[]).push(arguments)};a=o.getElementsByTagName('head')[0];r=o.createElement('script');r.async=1;r.src=t+h._hjSettings.hjid+j+h._hjSettings.hjsv;a.appendChild(r);})(window,document,'https://static.hotjar.com/c/hotjar-','.js?sv=');";

    #[test]
    fn fetched_text_that_becomes_markup_is_not_seen() {
        let has = |parts: [&str; 2]| {
            has_text_in(&parts.map(|part| Rc::new(Script::new(part.to_owned()))))
        };
        assert!(has(["f=u=>fetch(u).then(r=>r.text())", "e.innerHTML=f(1)"]));
        assert!(!has([
            "f=u=>fetch(u).then(r=>r.json())",
            "e.innerHTML=f(1)"
        ]));
        assert!(!has([
            "f=u=>fetch(u).then(r=>r.text())",
            "e.textContent=f(1)"
        ]));
        assert!(!has(["f=u=>fetch(u).then(r=>r.text())", "x=e.innerHTML"]));
        assert!(!has([
            "f=u=>fetch(u).then(r=>r.text())",
            "e.innerHTML='<b>x</b>'"
        ]));
    }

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
            assert!(may_switch(&script, name, false), "{name}");
        }
        let parts = [Rc::new(Script::new(
            "b.className = `t-${t}`; c.classList.add('is-' + s, `${s}_on`)".to_owned(),
        ))];
        let finds = [Rc::new(Script::new(
            "d.querySelector( '.nav' ).classList.toggle( 'open' ); d.getElementById('menu'); d.getElementsByClassName('box')".to_owned(),
        ))];
        for (name, on) in [
            (".open", true),
            (".nav", false),
            (".menu", false),
            (".box", false),
        ] {
            assert_eq!(may_switch(&finds, name, false), on, "{name}");
            assert!(may_switch(&finds, name, true), "{name}");
        }
        let cut = [Rc::new(Script::new(
            "e.classList.add('.nav'.slice(1))".to_owned(),
        ))];
        assert!(may_switch(&cut, ".nav", false));
        for name in [".t-dark", ".is-open", ".big_on"] {
            assert!(may_switch(&parts, name, false), "{name}");
        }
        for name in [".tt-dark", ".isopen", ".big_off"] {
            assert!(!may_switch(&parts, name, false), "{name}");
        }
        let named = [Rc::new(Script::new("document.body.id = 'dark'".to_owned()))];
        assert!(may_switch(&named, "#dark", false));
        assert!(may_switch(&named, "#light", true), "any id may go");
        assert!(!may_switch(&named, "#light", false));
        assert!(!may_switch(&script, "#light", true));
        for (code, id, on) in [
            ("d.getElementById('box').onclick=f", "#box", false),
            ("e.innerHTML='<p id=\"box\">'", "#box", true),
            ("e.innerHTML='<p id=\"box\">'", "#top", false),
            ("h.id=slug(h)", "#box", true),
            ("o={id:'box'};h.setAttribute(k,o[k])", "#box", true),
            ("s.src='https://x.example/gtag/js?id='+box", "#box", false),
            ("h.id=`${x}`", "#box", true),
            ("h.id=\"b\".concat(x)", "#box", true),
            ("h.setAttribute('id',x)", "#box", true),
            ("h.setAttribute('id','top')", "#box", false),
        ] {
            let script = [Rc::new(Script::new(code.to_owned()))];
            assert_eq!(may_switch(&script, id, false), on, "{code} {id}");
        }
        for name in [".ope", ".opened", "[data-on", "[hidden", ".md:h-1x", ""] {
            assert!(!may_switch(&script, name, false), "{name}");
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
        write("a.pdf", "");
        write("a.svg", "");
        assert!(!of("<iframe src=a.pdf></iframe>").1);
        assert!(of("<iframe data-src=a.html></iframe>").1);
        assert!(of("<object data=a.svg></object>").1);
        assert!(of("<embed src=a.svg>").1);
    }

    #[test]
    fn a_script_that_loads_something_unknown_is_known() {
        let folder = Folder {
            dir: PathBuf::from("gone"),
            mount: String::new(),
        };
        let of = |html: &str| {
            let page = Page::parse("a.html", html.to_owned());
            let loaded = Scripts::default().of(&folder, Path::new("gone/a.html"), &page);
            (loaded.scripts.len(), loaded.unseen)
        };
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
            ("add('scr'+'ipt',u)".to_owned(), true),
            ("(0,r.jsx)('script',{ src:u })".to_owned(), true),
            ("e.innerHTML='<b>x</b>'".to_owned(), false),
            ("x=self||Function('return this')()".to_owned(), false),
            ("Function('r','a=r')(r)".to_owned(), true),
            (
                "Function(\"r\",\"regeneratorRuntime = r\")(r)".to_owned(),
                false,
            ),
            ("f=d.createElement('iframe');f.src='a.html'".to_owned(), true),
            ("f=d.createElement('iframe');f.src=u".to_owned(), false),
            (
                "f=d.createElement('iframe');f.src='https://player.example/'+u".to_owned(),
                false,
            ),
            ("/* never eval */log('eval')".to_owned(), false),
            (
                "</script><script type=application/ld+json>{\"a\":\"eval(1)\"}".to_owned(),
                false,
            ),
            ("(0,eval)(t)".to_owned(), true),
            (HOTJAR.to_owned(), false),
            (HOTJAR.replace("static.hotjar.com", "x.example"), true),
            (
                "s=d.createElement('script');s.setAttribute('src','https://www.googletagmanager.com/gtag/js?id=1')"
                    .to_owned(),
                false,
            ),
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

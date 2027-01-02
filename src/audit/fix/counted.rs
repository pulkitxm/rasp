use std::collections::BTreeSet;
use std::sync::OnceLock;

use regex::{Captures, Regex};

const SHORT: usize = 2;
const FAR: usize = 20_000;
const MANY: usize = 100;
const LISTS: usize = 20;
const HEAD: usize = 2_000;
const DEEPEST: usize = 20;
const CALLS: &str = r"(?:getElementsByTagName|querySelectorAll|\$|jQuery|\.find)";

const CHILDREN: &str =
    r"\.(?:children|childNodes)(?:\(\))?[)\]]*(?:\[|\.(?:item|eq|get|first|last|slice)\()";

type Shape = OnceLock<Option<Regex>>;

fn is_named(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '$')
}

fn chosen(tag: &str) -> String {
    let more = if tag == "link" {
        r"|\[(?:(?:href|rel|crossorigin)\]|href[*^]=|rel[~^*|]?=[^\]]*preconnect)[^)]*?"
    } else {
        ""
    };
    format!(r#"\(["'`](?i:(?:[^"'`]*[\s>,+~])?{tag}(?:\s*[,:][^"'`]*{more})?)["'`]\)"#)
}

const HEAD_ITSELF: &str = r#"(?:\bhead\b["'`)\[\]\d]*|\bdocumentElement\.(?:firstElementChild|children(?:\[0\]|\.item\(0\))))"#;

fn passes_the_name(text: &str, tag: &str) -> bool {
    static LINK: Shape = OnceLock::new();
    static META: Shape = OnceLock::new();
    static TAKES: Shape = OnceLock::new();
    static HELPS: Shape = OnceLock::new();
    const ASKS: &str = r"[\w$.]*(?:getElementsByTagName|querySelector(?:All)?)\(\s*([\w$]+)\s*\)";
    let takes = TAKES.get_or_init(|| Regex::new(ASKS).ok());
    let helps = HELPS.get_or_init(|| {
        Regex::new(&format!(
            r"([\w$]+)\s*(?:=\s*(?:function\s*)?)?\(?\s*([\w$]+)\s*\)?\s*(?:=>|\{{)\s*(?:return\s+)?(?:\[\.{{3}})?{ASKS}"
        ))
        .ok()
    });
    let gives = if tag == "link" { &LINK } else { &META }.get_or_init(|| {
        let chosen = chosen(tag);
        let word = chosen.trim_start_matches(r"\(").trim_end_matches(r"\)");
        Regex::new(&format!(r"([\w$]+)\s*(?:=\s*|\(\s*){word}")).ok()
    });
    let (Some(takes), Some(helps), Some(gives)) = (takes, helps, gives) else {
        return true;
    };
    let first = |found: Captures<'_>| Some(found.get(1)?.as_str().to_owned());
    let names: BTreeSet<String> = gives.captures_iter(text).filter_map(first).collect();
    !names.is_empty()
        && (takes
            .captures_iter(text)
            .filter_map(first)
            .chain(helps.captures_iter(text).filter_map(first))
            .any(|name| names.contains(&name)))
}

fn at_once(tag: &str) -> Option<Regex> {
    let chosen = chosen(tag);
    let shape = [
        r"\[[\w$,\s]+\]\s*=\s*(?:\[\.{3}|Array\.from\()?[\w$.]*(?:getElementsByTagName|querySelectorAll|\$|jQuery)",
        &chosen,
        "|querySelector",
        &chosen,
        &format!(
            r#"|\(["'`](?i:(?:[^"'`]*[\s>,+~])?{tag}:(?:first|last|eq|nth|only|lt|gt))"#
        ),
        &format!("|{HEAD_ITSELF}{CHILDREN}"),
        r#"|(?:document\.|["'`])head["'`)\[\]\d]*\.firstElementChild\."#,
        r"|\bdocumentElement\.firstElementChild\.(?:first|last)ElementChild\b",
        r"|\{[^{}]*\b(?:children|childNodes|(?:first|last)ElementChild)\b[^{}]*\}\s*=\s*[\w$.]*\bhead\b",
        r#"|["'`](?:[^"'`]*[\s>,+~])?head\s*[\s>]\s*\*?:(?:first|last|nth|only)-"#,
    ]
    .concat();
    Regex::new(&shape).ok()
}

fn listed(tag: &str) -> Option<Regex> {
    let chosen = chosen(tag);
    Regex::new(&format!(
        r"(?:([\w$]+)\s*=\s*)?(?:\[\.{{3}}|Array\.from\()?[\w$.]*{CALLS}{chosen}[)\]]*"
    ))
    .ok()
}

fn argument(rest: &str) -> Option<&str> {
    let rest = rest.trim_start();
    let end = rest.find([']', ')'])?;
    rest.get(..end).map(str::trim)
}

fn is_alone(text: &str, at: usize, word: &str) -> bool {
    let before = text.get(..at).and_then(|text| text.chars().next_back());
    let after = text
        .get(at + word.len()..)
        .and_then(|text| text.chars().next());
    !before.is_some_and(is_named) && !after.is_some_and(is_named)
}

fn walks(text: &str, index: &str) -> bool {
    let steps = [
        format!("{index}++"),
        format!("++{index}"),
        format!("{index}--"),
        format!("--{index}"),
        format!("{index}+=1"),
        format!("{index} += 1"),
        format!("{index} in "),
    ];
    steps.iter().any(|step| {
        text.match_indices(step.as_str()).any(|(at, _)| {
            let before = text.get(..at).and_then(|text| text.chars().next_back());
            !before.is_some_and(is_named)
        })
    })
}

#[derive(Debug, Default)]
struct Function {
    from: usize,
    to: usize,
    outer: Option<usize>,
}

#[derive(Debug, Default)]
struct Code {
    functions: Vec<Function>,
}

fn starts_a_function(before: &str) -> bool {
    let before = before.trim_end();
    if before.ends_with("=>") {
        return true;
    }
    if !before.ends_with(')') {
        return false;
    }
    let mut depth = 0_usize;
    for (at, byte) in before.bytes().enumerate().rev().take(HEAD) {
        match byte {
            b')' => depth += 1,
            b'(' if depth == 1 => {
                let head = before.get(..at).unwrap_or_default().trim_end();
                return !["if", "for", "while", "switch", "catch", "with", "await"]
                    .iter()
                    .any(|word| {
                        head.strip_suffix(word)
                            .is_some_and(|rest| !rest.chars().next_back().is_some_and(is_named))
                    });
            }
            b'(' => depth -= 1,
            _ => {}
        }
    }
    false
}

fn closing(bytes: &[u8], from: usize, end: u8) -> usize {
    let mut at = from + 1;
    let mut in_class = false;
    while let Some(byte) = bytes.get(at) {
        match byte {
            b'\\' => at += 1,
            b'\n' if end != b'`' => return at,
            b'[' if end == b'/' => in_class = true,
            b']' if end == b'/' => in_class = false,
            _ if *byte == end && !in_class => return at,
            _ => {}
        }
        at += 1;
    }
    bytes.len()
}

fn template_end(bytes: &[u8], from: usize, depth: usize) -> usize {
    let mut at = from + 1;
    while let Some(byte) = bytes.get(at) {
        match byte {
            b'\\' => at += 1,
            b'`' => return at,
            b'$' if bytes.get(at + 1) == Some(&b'{') && depth < DEEPEST => {
                at = hole_end(bytes, at + 1, depth + 1);
            }
            _ => {}
        }
        at += 1;
    }
    bytes.len()
}

fn hole_end(bytes: &[u8], from: usize, depth: usize) -> usize {
    let mut open = 0_usize;
    let mut at = from;
    while let Some(byte) = bytes.get(at) {
        match byte {
            b'"' | b'\'' => at = closing(bytes, at, *byte),
            b'`' => at = template_end(bytes, at, depth),
            b'{' => open += 1,
            b'}' if open <= 1 => return at,
            b'}' => open -= 1,
            _ => {}
        }
        at += 1;
    }
    bytes.len()
}

impl Code {
    fn read(text: &str) -> Self {
        let bytes = text.as_bytes();
        let mut code = Self::default();
        let mut open: Vec<Option<usize>> = Vec::new();
        let mut inner = None;
        let mut last = b';';
        let mut at = 0;
        while let Some(byte) = bytes.get(at).copied() {
            match byte {
                b'"' | b'\'' => at = closing(bytes, at, byte),
                b'`' => at = template_end(bytes, at, 0),
                b'/' if bytes.get(at + 1) == Some(&b'/') => {
                    at = text
                        .get(at..)
                        .and_then(|rest| rest.find('\n'))
                        .map_or(bytes.len(), |end| at + end);
                }
                b'/' if bytes.get(at + 1) == Some(&b'*') => {
                    at = text
                        .get(at + 2..)
                        .and_then(|rest| rest.find("*/"))
                        .map_or(bytes.len(), |end| at + end + 3);
                }
                b'/' if b"(,=:[!&|?{};+>".contains(&last)
                    || ends_with_word(
                        text.get(..at).unwrap_or_default(),
                        &["return", "typeof", "case", "of", "in"],
                    ) =>
                {
                    at = closing(bytes, at, b'/');
                }
                b'{' => {
                    let is_function = starts_a_function(text.get(..at).unwrap_or_default());
                    open.push(is_function.then_some(code.functions.len()));
                    if is_function {
                        code.functions.push(Function {
                            from: at,
                            to: bytes.len(),
                            outer: inner,
                        });
                        inner = Some(code.functions.len() - 1);
                    }
                }
                b'}' => {
                    let ended = open.pop().flatten();
                    if let Some(ended) = ended.and_then(|ended| code.functions.get_mut(ended)) {
                        ended.to = at;
                        inner = ended.outer;
                    }
                }
                _ => {}
            }
            if !byte.is_ascii_whitespace() {
                last = byte;
            }
            at += 1;
        }
        code
    }

    fn around(&self, at: usize) -> (usize, usize) {
        let mut next = self
            .functions
            .partition_point(|function| function.from < at)
            .checked_sub(1);
        while let Some(function) = next.and_then(|next| self.functions.get(next)) {
            if at < function.to {
                return (function.from, function.to);
            }
            next = function.outer;
        }
        (0, usize::MAX)
    }

    fn uses<'a>(
        text: &'a str,
        name: &'a str,
        (from, to): (usize, usize),
    ) -> impl Iterator<Item = usize> + 'a {
        let within = text.get(from..to.min(text.len())).unwrap_or_default();
        within
            .match_indices(name)
            .map(move |(at, _)| from + at)
            .filter(move |at| is_alone(text, *at, name))
    }

    fn reach_of(&self, name: &str, at: usize) -> (usize, usize) {
        if name.len() > SHORT {
            (0, usize::MAX)
        } else {
            self.around(at)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Use {
    ByPlace,
    Harmless,
    Unknown,
}

fn only_walks(text: &str, index: &str) -> bool {
    static STEPS: Shape = OnceLock::new();
    let steps = STEPS.get_or_init(|| {
        Regex::new(concat!(
            r"^\s*(?:\]|\+\+|--|\+=\s*1\b|in\s|;|=\s*0\s*[,;)]|=\s*[\w$.]+\.length\b",
            r"|<\s*[\w$.]+\.length\s*[;,)]|>=\s*0\s*[;,)]|>\s*-1\s*[;,)])",
        ))
        .ok()
    });
    steps.as_ref().is_some_and(|steps| {
        text.match_indices(index)
            .filter(|(at, _)| is_alone(text, *at, index))
            .all(|(at, _)| {
                let before = text.get(..at).unwrap_or_default();
                let after = text.get(at + index.len()..).unwrap_or_default();
                before.ends_with("++") || before.ends_with("--") || steps.is_match(after)
            })
    })
}

fn stores(text: &str) -> bool {
    static STORES: Shape = OnceLock::new();
    STORES
        .get_or_init(|| {
            Regex::new(
                r"\.(?:push|unshift|add|set|concat|assign|splice)\(|\[[^\]\d][^\]]*\]\s*=[^=]",
            )
            .ok()
        })
        .as_ref()
        .is_none_or(|stores| stores.is_match(text))
}

fn index_of(index: &str, near: &str) -> Use {
    let from_the_end = index
        .rsplit_once(".length")
        .is_some_and(|(_, rest)| matches!(rest.trim(), "-1" | "- 1"));
    if from_the_end {
        return Use::Harmless;
    }
    let step = ["++", "--"].iter().find_map(|step| {
        index
            .strip_prefix(step)
            .or_else(|| index.strip_suffix(step))
    });
    let is_walked = step.is_some() || walks(near, index);
    if is_walked && only_walks(near, step.unwrap_or(index).trim()) {
        Use::Harmless
    } else {
        Use::ByPlace
    }
}

fn is_numbered(before: &str, rest: &str) -> bool {
    static NUMBERED: Shape = OnceLock::new();
    before.trim_end().ends_with(".call(")
        && NUMBERED
            .get_or_init(|| {
                Regex::new(r"^\s*,\s*\(*\s*(?:async\s*)?(?:function\s*[\w$]*)?\s*\(\s*[\w$]+\s*,")
                    .ok()
            })
            .as_ref()
            .is_none_or(|numbered| numbered.is_match(rest))
}

fn used(rest: &str, near: &str) -> Use {
    static PLACED: Shape = OnceLock::new();
    static EACH: Shape = OnceLock::new();
    let rest = rest.trim_start();
    let rest = rest.strip_prefix("?.").unwrap_or(rest);
    let called = |name: &str| {
        rest.trim_start_matches('.')
            .strip_prefix(name)
            .and_then(|rest| rest.strip_prefix('('))
            .and_then(argument)
    };
    if let Some(index) = rest.strip_prefix('[') {
        return argument(index)
            .filter(|index| !index.contains('='))
            .map_or(Use::Unknown, |index| index_of(index, near));
    }
    let taken = ["item", "eq", "get", "at"]
        .iter()
        .find_map(|name| called(name))
        .filter(|index| !index.is_empty());
    if let Some(index) = taken {
        return index_of(index, near);
    }
    if let Some(count) = rest.strip_prefix(".length") {
        let count = count.trim_start();
        let other = count.trim_start_matches(['=', '!', '<', '>']);
        let counts = other.len() < count.len()
            && other.trim_start().starts_with(|c| ('1'..='9').contains(&c));
        return if counts { Use::ByPlace } else { Use::Harmless };
    }
    let placed = PLACED.get_or_init(|| {
        Regex::new(concat!(
            r"^\.(?:first|last|slice|splice|shift|pop|reverse)\(",
            r"|^\.\w+\(\(*\s*(?:async\s*)?(?:function\s*[\w$]*)?\s*\(\s*[\w$]+\s*,",
            r"|^\.each\(\(*\s*(?:function\s*[\w$]*)?\s*\(?\s*[\w$]+\s*(?:\)|=>)",
        ))
        .ok()
    });
    let each = EACH.get_or_init(|| {
        Regex::new(r"^\.(?:forEach|each)\(\(*\s*(?:async\s*)?(?:function\b|\(|[\w$]+\s*=>)").ok()
    });
    let fits = |shape: &Option<Regex>| shape.as_ref().is_some_and(|shape| shape.is_match(rest));
    if fits(placed) {
        Use::ByPlace
    } else if fits(each) {
        Use::Harmless
    } else {
        Use::Unknown
    }
}

fn ends_with_word(text: &str, words: &[&str]) -> bool {
    let text = text.trim_end();
    words.iter().any(|word| {
        text.strip_suffix(word)
            .is_some_and(|rest| !rest.chars().next_back().is_some_and(is_named))
    })
}

fn names_the_head(text: &str, code: &Code) -> bool {
    static HEADS: Shape = OnceLock::new();
    static INSIDE: Shape = OnceLock::new();
    let heads = HEADS.get_or_init(|| {
        Regex::new(concat!(
            r"([\w$]+)\s*=\s*(?:document\.head\b",
            r#"|[\w$.]*(?:getElementsByTagName|querySelector|\$|jQuery)\(["'`]head["'`]\)(?:\[0\])?)\s*(?:[,;)\n}]|$)"#,
        ))
        .ok()
    });
    let inside = INSIDE.get_or_init(|| Regex::new(&format!("^{CHILDREN}")).ok());
    let (Some(heads), Some(inside)) = (heads, inside) else {
        return true;
    };
    let named: BTreeSet<(&str, (usize, usize))> = heads
        .captures_iter(text)
        .filter_map(|found| found.get(1))
        .map(|name| (name.as_str(), code.reach_of(name.as_str(), name.start())))
        .collect();
    named.into_iter().any(|(name, reach)| {
        Code::uses(text, name, reach)
            .filter_map(|at| text.get(at + name.len()..))
            .any(|rest| inside.is_match(rest))
    })
}

fn counts_later(after: &str) -> bool {
    static LATER: Shape = OnceLock::new();
    LATER
        .get_or_init(|| {
            Regex::new(concat!(
                r"[\w$)\]]\[\d+\]|\.(?:item|eq|get|at)\(\d|\.(?:first|last)\(",
                r"|\.forEach\((?:function)?\s*\(?\s*[\w$]+\s*,",
            ))
            .ok()
        })
        .as_ref()
        .is_none_or(|later| later.is_match(after))
}

fn name_before(before: &str) -> Option<&str> {
    static NAME: Shape = OnceLock::new();
    let from = before.rfind([';', '{', '}', '\n']).map_or(0, |at| at + 1);
    NAME.get_or_init(|| Regex::new(r"([\w$]+)\s*[=:](?:[^=>]|$)").ok())
        .as_ref()?
        .captures_iter(before.get(from..)?)
        .last()?
        .get(1)
        .map(|name| name.as_str())
}

fn declares(before: &str) -> bool {
    let from = before
        .rfind([';', '{', '}', '(', ')', '\n'])
        .map_or(0, |at| at + 1);
    let start = before.get(from..).unwrap_or_default().trim_start();
    ["var ", "let ", "const "]
        .iter()
        .any(|word| start.starts_with(word))
}

fn is_counted(text: &str, code: &Code, found: &Captures<'_>) -> bool {
    let Some(call) = found.get(0) else {
        return true;
    };
    let near = |at: usize| {
        let (from, to) = code.around(at);
        text.get(from..to.min(text.len())).unwrap_or_default()
    };
    let before = text.get(..call.start()).unwrap_or_default();
    let after = text.get(call.end()..).unwrap_or_default();
    let here = near(call.start());
    let next = after.trim_start();
    if next.strip_prefix("?.").unwrap_or(next).starts_with('[') {
        return true;
    }
    if is_numbered(before, after) {
        return true;
    }
    let is_kept = stores(here);
    match used(after, here) {
        Use::ByPlace => return true,
        Use::Harmless if !is_kept => return false,
        Use::Unknown if !is_kept && ends_with_word(before, &["of"]) => return false,
        _ => {}
    }
    let own = found.get(1);
    let ended = after.trim_start_matches([' ', '\t', '\r']);
    let is_a_property = before.ends_with('.');
    let is_plain = own.is_some()
        && !is_a_property
        && declares(before)
        && (ended.is_empty() || ended.starts_with([',', ';', '\n', ')', '}']));
    let long_before = before.char_indices().rev().nth(FAR).map_or(0, |(at, _)| at);
    let name = own.map_or_else(
        || name_before(before.get(long_before..).unwrap_or_default()),
        |name| Some(name.as_str()),
    );
    let Some(name) = name else {
        return counts_later(after);
    };
    let mut seen = 0;
    let mut all_harmless = !is_kept;
    for at in Code::uses(text, name, code.reach_of(name, call.start())) {
        if own.is_some_and(|own| own.start() == at) {
            continue;
        }
        let earlier = text.get(..at).unwrap_or_default();
        if earlier.ends_with('.') && !earlier.ends_with("...") && name.len() <= SHORT {
            continue;
        }
        let rest = text.get(at + name.len()..).unwrap_or_default();
        let how = match used(rest, near(at)) {
            Use::Unknown if is_numbered(earlier, rest) => Use::ByPlace,
            Use::Unknown if ends_with_word(earlier, &["of", "in", "var", "let"]) => Use::Harmless,
            how => how,
        };
        seen += 1;
        if how == Use::ByPlace || seen > MANY {
            return true;
        }
        all_harmless &= how == Use::Harmless && !stores(near(at));
    }
    !(is_plain && seen > 0 && all_harmless) && counts_later(after)
}

pub(super) fn looks_up(text: &str, address: &str) -> bool {
    static MAKES: Shape = OnceLock::new();
    let makes = MAKES.get_or_init(|| {
        Regex::new(concat!(
            r#"(?:^|[^\[\w$-])href\\*["'`]?\s*[:=,]\s*\\*["'`]"#,
            r#"(?:https?:)?(?:\\*/){2}fonts\.googleapis\.com\\*/css2?\?(?:[^"'`\\]*&)?$"#,
        ))
        .ok()
    });
    text.match_indices(address).any(|(at, _)| {
        let from = (at.saturating_sub(HEAD)..=at)
            .find(|from| text.is_char_boundary(*from))
            .unwrap_or(at);
        let before = text.get(from..at).unwrap_or_default();
        !makes.as_ref().is_some_and(|makes| makes.is_match(before))
    })
}

pub(super) fn finds_by_place(text: &str, tag: &str) -> bool {
    static LINK: (Shape, Shape) = (OnceLock::new(), OnceLock::new());
    static META: (Shape, Shape) = (OnceLock::new(), OnceLock::new());
    let known = if tag == "link" { &LINK } else { &META };
    let first = known.0.get_or_init(|| at_once(tag));
    let lists = known.1.get_or_init(|| listed(tag));
    let (Some(first), Some(lists)) = (first, lists) else {
        return true;
    };
    if first.is_match(text) || passes_the_name(text, tag) {
        return true;
    }
    if !lists.is_match(text) && !text.contains("head") {
        return false;
    }
    let code = Code::read(text);
    names_the_head(text, &code)
        || lists.find_iter(text).nth(LISTS).is_some()
        || lists
            .captures_iter(text)
            .any(|found| is_counted(text, &code, &found))
}

#[cfg(test)]
mod tests {
    use super::{finds_by_place, looks_up};

    const SCRIPTS: &[(&str, bool)] = &[
        (
            "var t=function(e){for(var r=document.getElementsByTagName(\"link\"),n=0;n<r.length;n++){var o=r[n],a=o.getAttribute(\"href\");if(a===e)return o}};function z(r,c){return r[0]+c[1]}",
            false,
        ),
        (
            "for (const l of document.querySelectorAll('link')) log(l); a[0] = 1",
            false,
        ),
        (
            "var links = document.getElementsByTagName('link'); for (var i in links) log(links[i].href)",
            false,
        ),
        (
            "document.querySelectorAll('link').forEach(l => log(l.href)); x.at(0)",
            false,
        ),
        (
            "class T{constructor(){this.links=document.querySelectorAll('link');this.links[1].disabled=true}}",
            true,
        ),
        (
            "const theme={links:document.querySelectorAll('link')};theme.links[k].disabled=true",
            true,
        ),
        (
            "window.links=document.querySelectorAll('link');window.links[1].remove()",
            true,
        ),
        (
            "var links=[].slice.call(document.getElementsByTagName('link'));links[1].remove()",
            true,
        ),
        (
            "var links=document.getElementsByTagName('head')[0].getElementsByTagName('link');links[1].remove()",
            true,
        ),
        (
            "var links=$('head').find('link');links.eq(1).remove()",
            true,
        ),
        (
            "function links(){return document.querySelectorAll('link')} links()[1].remove()",
            true,
        ),
        (
            "const links=()=>document.querySelectorAll('link'); links()[1].remove()",
            true,
        ),
        (
            "var links=document.head&&document.querySelectorAll('link')||[];links[1].remove()",
            true,
        ),
        (
            "function f(x){var l;if(x){l=document.querySelectorAll('link')}l[1].remove()}",
            true,
        ),
        (
            "var l=document.querySelectorAll('link'),e='}';l[1].remove()",
            true,
        ),
        (
            "function f(){var l=document.querySelectorAll('link'),e=/['}]/;l[1].remove()}",
            true,
        ),
        (
            "function f(){return document.querySelectorAll('link')} g(f(), 1); a[0]=1",
            true,
        ),
        (
            "(()=>{let t;function n(){t=document.querySelectorAll(\"link\");for(let e=0;e<t.length;e++)t[e].dataset.n=e}function r(e){t[1].disabled=!e}n(),r(!1)})()",
            true,
        ),
        (
            "var l=document.querySelectorAll(\"link\");l.forEach(e=>{e.title=\"\"});[...l][1].disabled=true",
            true,
        ),
        (
            "var links=document.querySelectorAll('link');console.log(links.length);var s=`a ${b?`it's`:''} c`;links[1].disabled=true;",
            true,
        ),
        (
            "function a(){var l=document.querySelectorAll('link');log(l.length);if(/'/.test(s)){return/['}]/.test(s)&&l[1]}}",
            true,
        ),
        (
            "var links=document.querySelectorAll('link');links[links.length-2].remove()",
            true,
        ),
        (
            "for(var r=document.querySelectorAll('link'),n=0;n<r.length;n++)1===n&&(r[n].disabled=!0)",
            true,
        ),
        (
            "var links=document.querySelectorAll('link');for(var i=0;i<links.length;i++)links[i].disabled=i!==pick;",
            true,
        ),
        (
            "var links=document.querySelectorAll('link');for(var i=0;i<links.length;i++)switch(i){case 1:links[i].remove()}",
            true,
        ),
        (
            "var links=document.querySelectorAll('link');[].forEach.call(links,function(e,i){if(i==1)e.remove()});",
            true,
        ),
        (
            "[].forEach.call(document.querySelectorAll('link'),function(e){log(e)});",
            false,
        ),
        (
            "function f(){const t=document.getElementsByTagName(\"link\");for(let e=t.length-1;e>=0;e--){const n=t[e];if(n.href===u)return}}",
            false,
        ),
        (
            "function pick(n){for(var i=0;i<2;i++)document.getElementsByTagName(\"link\")[i].disabled=i===n}pick(1)",
            true,
        ),
        (
            "for(var i=0;i<3;i++)if(i>0)document.querySelectorAll(\"link\")[i].disabled=true",
            true,
        ),
        (
            "var all=[];document.querySelectorAll(\"link\").forEach(l=>all.push(l));all[1].disabled=true",
            true,
        ),
        (
            "const links=document.querySelectorAll(\"link\"),all=[];for(const l of links)all.push(l);all[1].disabled=true",
            true,
        ),
        (
            "var all=[],links=document.querySelectorAll('link');for(var i=0;i<links.length;i++)all[i]=links[i];all[1].remove()",
            true,
        ),
        (
            "const links=document.querySelectorAll(\"link\");function pick(n){for(let i=0;i<links.length;i++)links[i].disabled=i===n}pick(1);const first=document.title.split(\" \")[0]",
            true,
        ),
        (
            "document.querySelectorAll('link').forEach((function(e,t){1===t&&e.remove()}))",
            true,
        ),
        (
            "var links=document.querySelectorAll('link'),i=0,l;while(l=links[i++]){log(l)} a[0]=1",
            false,
        ),
        (
            "var links=document.querySelectorAll('link');for(var i=links.length;i;) f(links[--i].href); a[0]=1",
            false,
        ),
        (
            "function f(){var links=document.querySelectorAll('link');for(var i=0;i<links.length;i++){log(links[i])}} function pad(i){if(i===0)return a[0]}",
            false,
        ),
        (
            "var links=document.querySelectorAll('link');log(links[links.length-1]);",
            false,
        ),
        (
            "var link=document.querySelectorAll('link');for(const l of link)log(l);$('link[rel=canonical]')",
            false,
        ),
        (
            "links = document.getElementsByTagName(\"link\"); links[k].href = 'x'",
            true,
        ),
        (
            "function f(){ links = document.getElementsByTagName('link') } function g(){ links[2].remove() }",
            true,
        ),
        ("document.querySelectorAll(\"link\").item(i)", true),
        ("Array.from(document.head.children)[5].remove()", true),
        ("[...document.head.children][4].id = 't'", true),
        ("var h=document.head;h.children[4].id='t'", true),
        (
            "var h = document.getElementsByTagName('head')[0]; h.children[3].remove()",
            true,
        ),
        (
            "function a(){var h=document.head;h.appendChild(s)}function b(h){return h.children[0]}",
            false,
        ),
        ("$('head').children().eq(3).remove()", true),
        (
            "Array.from(document.querySelectorAll('link')).shift().remove()",
            true,
        ),
        (
            "if (document.querySelectorAll('link').length == 1) go()",
            true,
        ),
        (
            "if (document.querySelectorAll('link').length > 0) go()",
            false,
        ),
        ("[...document.querySelectorAll('link')][n].remove()", true),
        (
            "$(\"link\").each(function(i){ if (i==1) $(this).remove() })",
            true,
        ),
        (
            "document.querySelector(\"head > :nth-child(6)\").remove()",
            true,
        ),
        (
            "var r=document.getElementsByTagName('link');for(var n=0;n<r.length;n++){if(n===1)r[n].remove()}",
            true,
        ),
        (
            "document.querySelector('.head :first-child').focus()",
            false,
        ),
        (
            "const l = document.querySelectorAll('link'); l?.[1].remove()",
            true,
        ),
        (
            "const t = 'link'; document.querySelector(t).href = 'b.css'",
            true,
        ),
        (
            "let first='link[rel]';document.getElementsByTagName(first)[0].remove()",
            true,
        ),
        (
            "const $$ = (s) => document.querySelector(s); $$('link').remove()",
            true,
        ),
        (
            "function one(s) { return document.querySelector(s) } one('link').remove()",
            true,
        ),
        (
            "function one(s){return document.querySelector(s)} one('.menu').remove();jsx('link',{})",
            false,
        ),
        (
            "const t='link',s='.menu';make(t);document.querySelector(s).focus()",
            false,
        ),
        (
            "document.documentElement.firstElementChild.children[2].remove()",
            true,
        ),
        (
            "document.documentElement.children[0].children[2].remove()",
            true,
        ),
        (
            "const {children} = document.head; children[2].remove()",
            true,
        ),
        ("const {style} = document.head; log(style)", false),
    ];

    #[test]
    fn a_place_belongs_to_the_list_it_is_taken_from() {
        for (script, held) in SCRIPTS {
            assert_eq!(finds_by_place(script, "link"), *held, "{script}");
        }
    }

    #[test]
    fn an_address_that_makes_a_link_is_no_lookup() {
        let address = "family=Inter:wght@400;700";
        let whole = format!("https://fonts.googleapis.com/css2?{address}");
        for (script, held) in [
            (r#"jsx("link",{rel:"stylesheet",href:"F"})"#, false),
            ("l.href = 'F'", false),
            ("l.setAttribute('href', 'F')", false),
            (r#"push([1,"{\"href\":\"F\"}"])"#, false),
            (r#"document.write('<link href="F">')"#, false),
            ("q('link[href=\"F\"]')", true),
            ("l.href=='F'", true),
            ("'F'===l.getAttribute('href')", true),
            ("const F='F';links.find(({href})=>href===F)", true),
            ("['F'].includes(l.href)", true),
            ("({'F':'print'})[l.href]", true),
            ("/family=Inter:wght@400;700$/.test(l.href)", true),
        ] {
            let script = script.replace('F', &whole);
            assert_eq!(looks_up(&script, address), held, "{script}");
        }
    }
}

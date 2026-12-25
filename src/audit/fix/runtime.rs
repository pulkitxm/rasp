use std::collections::HashSet;
use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;

const OF_NEXT: [(&str, &str); 19] = [
    ("Minified React error #", "; visit "),
    ("error-decoder.html?invariant=\"+", "Minified"),
    ("\"next-route-announcer\"", "attachShadow"),
    ("__NEXT_IMAGE_IMPORTED=", "globalThis"),
    ("id:\"__next_error__\"", "children:"),
    ("next={version:", "appDir:"),
    (".setAttributesFromProps)(", "createElement(\"script\")"),
    ("\"setAttributesFromProps\",{", "enumerable"),
    ("_N_E_STYLE_LOAD=", "precedence:\"next\""),
    ("\"data-n-href\"", "createElement(\"style\")"),
    ("Failed to load stylesheet: ", "Failed to load script: "),
    (".next-error-h1{", "Segoe UI Emoji"),
    ("var(--next-error-btn-bg)", "var(--next-error-btn-border)"),
    ("[data-next-head]", "isEqualNode"),
    ("__html:this.rootHtml", "this.htmlAttributes"),
    (
        "An unexpected response was received from the server.",
        "RSC_CONTENT_TYPE_HEADER",
    ),
    ("numHashes:this.numHashes", "bitArray:this.bitArray"),
    ("._bfl_s.import(", "._bfl_d.import("),
    (
        "__turbopack_load_page_chunks__=",
        "failed to load chunks for page ",
    ),
];

const COMPILED: [&str; 2] = [",\"__esModule\",{value:!0})", "Symbol.for(\"react."];

fn is_of_next(text: &str) -> bool {
    COMPILED.iter().any(|mark| text.contains(mark))
        && OF_NEXT
            .iter()
            .any(|(mark, near)| text.contains(mark) && text.contains(near))
}

pub(crate) fn loads_scripts(module: &str) -> bool {
    module.contains("handleClientScriptLoad:")
}

pub(crate) fn asks_for(text: &str) -> HashSet<String> {
    static ASKED: OnceLock<Option<Regex>> = OnceLock::new();
    found_by(&ASKED, r#"[\w$]\((\d[\de]*|"[^"\s]+")\)"#, text)
        .into_iter()
        .map(str::to_owned)
        .collect()
}

#[derive(Debug, Default)]
pub(crate) struct Own {
    pub(crate) text: String,
    pub(crate) loaders: Vec<String>,
}

impl From<String> for Own {
    fn from(text: String) -> Self {
        Self {
            text,
            loaders: Vec::new(),
        }
    }
}

const NOT_FOUND: &str = "\"dangerouslySetInnerHTML\":{\"__html\":\"body{color:#000;background:#fff;margin:0}.next-error-h1{";

const STATIC: &str = "/_next/static/";

fn is_runtime(path: &Path, text: &str) -> bool {
    let shown = path.to_string_lossy().replace('\\', "/");
    shown
        .rsplit_once(STATIC)
        .and_then(|(_, inside)| inside.strip_prefix("chunks/")?.strip_suffix(".js"))
        .is_some_and(|name| {
            !name.contains(['/', '.'])
                && !["]).push([", "push([["]
                    .iter()
                    .any(|start| text.contains(start))
                && ((name.starts_with("webpack-") && text.contains("webpackChunk"))
                    || (name.starts_with("turbopack-") && text.contains("TURBOPACK")))
        })
}

pub(crate) fn own_code(path: &Path, text: String) -> Own {
    let shown = path.to_string_lossy().replace('\\', "/");
    if !shown.contains(STATIC) {
        return text.into();
    }
    if is_runtime(path, &text) {
        return Own::default();
    }
    if !is_of_next(&text) {
        return text.into();
    }
    without_framework(&text).unwrap_or_else(|| text.into())
}

#[cfg(feature = "js")]
fn without_framework(text: &str) -> Option<Own> {
    super::bundle::without_modules(text, is_of_next)
}

#[cfg(not(feature = "js"))]
const fn without_framework(_: &str) -> Option<Own> {
    None
}

pub(crate) fn loads_more(text: &str) -> bool {
    static LAZY: OnceLock<Option<Regex>> = OnceLock::new();
    LAZY.get_or_init(|| Regex::new(r#"\.(?:e|A)\((?:["\d]|[\w$]+\[\d+\]\))|\.map\((?:[\w$]+\.e\)|\(?[\w$]+\)?=>[\w$]+\.l\()"#).ok())
        .as_ref()
        .is_none_or(|lazy| lazy.is_match(text))
}

pub(crate) fn listed(text: &str) -> (String, Vec<String>) {
    static LISTS: OnceLock<Option<Regex>> = OnceLock::new();
    let lists = LISTS.get_or_init(|| {
        Regex::new(r#"Promise\.all\(\[("static/[^"\s]+\.js"(?:,"static/[^"\s]+\.js")*)\]\.map\([\w$]+=>[\w$]+\.l\([\w$]+\)\)\)"#).ok()
    });
    let Some(lists) = lists else {
        return (text.to_owned(), Vec::new());
    };
    let files = lists
        .captures_iter(text)
        .filter_map(|found| found.get(1))
        .flat_map(|names| names.as_str().split(','))
        .map(|name| name.trim_matches('"').to_owned())
        .collect();
    (lists.replace_all(text, "").into_owned(), files)
}

pub(crate) struct Payload {
    pub(crate) files: Vec<String>,
    pub(crate) holds_code: bool,
}

fn found_by<'a>(
    known: &'static OnceLock<Option<Regex>>,
    shape: &str,
    text: &'a str,
) -> Vec<&'a str> {
    known
        .get_or_init(|| Regex::new(shape).ok())
        .iter()
        .flat_map(|shape| shape.captures_iter(text))
        .filter_map(|found| Some(found.get(1)?.as_str()))
        .collect()
}

fn runs_an_address(text: &str) -> bool {
    const SHOWN: [&str; 7] = [
        "audio", "embed", "iframe", "img", "source", "track", "video",
    ];
    const START: &str = "[\"$\",\"";
    static ADDRESS: OnceLock<Option<Regex>> = OnceLock::new();
    let Some(address) = ADDRESS.get_or_init(|| Regex::new(r#""src":\s*"([^"]*)""#).ok()) else {
        return true;
    };
    text.split(START).enumerate().any(|(at, part)| {
        let kind = part
            .split('"')
            .next()
            .filter(|_| at > 0)
            .unwrap_or_default();
        if SHOWN.contains(&kind) {
            return false;
        }
        let described = kind != "script" && part.contains("\"alt\":");
        !described
            && address
                .captures_iter(part)
                .filter_map(|found| Some(found.get(1)?.as_str()))
                .filter(|url| !url.is_empty() && !super::scripts::only_measures(url))
                .filter(|url| !(url.contains(STATIC) && url.strip_suffix(".js").is_some()))
                .any(|url| kind == "script" || !is_media(url))
    })
}

pub(crate) fn is_media(url: &str) -> bool {
    const KNOWN: [&str; 11] = [
        "avif", "gif", "jpeg", "jpg", "mp3", "mp4", "pdf", "png", "svg", "webm", "webp",
    ];
    Path::new(url.split(['?', '#']).next().unwrap_or_default())
        .extension()
        .is_some_and(|extension| {
            KNOWN
                .iter()
                .any(|known| extension.eq_ignore_ascii_case(known))
        })
}

fn without_markup(text: &str) -> String {
    const START: &str = "[\"$\",\"";
    static MARKUP: OnceLock<Option<Regex>> = OnceLock::new();
    static ACTS: OnceLock<Option<Regex>> = OnceLock::new();
    let known = (
        MARKUP.get_or_init(|| {
            Regex::new(
                r#""dangerouslySetInnerHTML":\{"__html":"(?:\$([0-9a-f]+)|(?:[^"\\]|\\.)*)"\}"#,
            )
            .ok()
        }),
        ACTS.get_or_init(|| {
            Regex::new(
                r"(?i)(?:<|\\u003c)(?:script|style|link|iframe)\b|\bon[a-z]+\s*=|javascript:",
            )
            .ok()
        }),
    );
    let (Some(markup), Some(acts)) = known else {
        return text.to_owned();
    };
    let quiet = !acts.is_match(text);
    let mut out = String::with_capacity(text.len());
    let mut named = Vec::new();
    for (at, part) in text.split(START).enumerate() {
        if at > 0 {
            out.push_str(START);
        }
        let kind = part.split('"').next().unwrap_or_default();
        let shown = match kind {
            "script" => part.contains(r#""type":"application/ld+json""#),
            "style" => false,
            _ => quiet && kind.starts_with(|c: char| c.is_ascii_lowercase()),
        };
        if at > 0 && shown {
            named.extend(markup.captures(part).and_then(|found| found.get(1)));
            out.push_str(&markup.replacen(part, 1, ""));
        } else {
            out.push_str(part);
        }
    }
    for id in named {
        out = without_row(&out, id.as_str());
    }
    out
}

fn without_row(text: &str, id: &str) -> String {
    let row = format!("{id}:T");
    let found = text
        .match_indices(&row)
        .find(|(at, _)| {
            text.get(..*at)
                .is_some_and(|before| !before.ends_with(|c: char| c.is_ascii_hexdigit()))
        })
        .filter(|_| !text.contains(&format!("\"${id}\"")))
        .and_then(|(at, _)| {
            let (length, _) = text.get(at + row.len()..)?.split_once(',')?;
            let start = at + row.len() + length.len() + 1;
            let end = start.checked_add(usize::from_str_radix(length, 16).ok()?)?;
            Some(format!("{}{}", text.get(..at)?, text.get(end..)?))
        });
    found.unwrap_or_else(|| text.to_owned())
}

pub(crate) fn read_payload(text: &str) -> Payload {
    static FILES: OnceLock<Option<Regex>> = OnceLock::new();
    static CODE: OnceLock<Option<Regex>> = OnceLock::new();
    let text = &without_markup(&text.replace(NOT_FOUND, ""));
    let code = found_by(
        &CODE,
        r#"(=>|\bfunction\s*[\w$]*\s*\(|\b(?:document|window|globalThis|self|location)(?:\.\w|\[)|dangerouslySetInnerHTML|"strategy"|"children":\s*"[^"]*[\w$]\([^"\s]*\);?")"#,
        text,
    );
    let mut files: Vec<String> = found_by(&FILES, r#"(static/[^"\\\s]+\.(?:js|css))"#, text)
        .into_iter()
        .map(str::to_owned)
        .collect();
    files.sort_unstable();
    files.dedup();
    Payload {
        files,
        holds_code: !code.is_empty() || runs_an_address(text),
    }
}

pub(crate) fn pushed(script: &str) -> Option<String> {
    let script = script.trim().trim_end_matches(';');
    let data = [
        "self.__next_f.push(",
        "(self.__next_f=self.__next_f||[]).push(",
    ]
    .iter()
    .find_map(|start| script.strip_prefix(start)?.strip_suffix(')'))?;
    let data: serde_json::Value = serde_json::from_str(data).ok()?;
    let text = data
        .as_array()?
        .get(1)
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default();
    Some(text.to_owned())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    #[cfg(feature = "js")]
    use super::OF_NEXT;
    use super::{asks_for, listed, loads_more, own_code, pushed, read_payload};

    #[test]
    #[cfg(feature = "js")]
    fn modules_of_the_framework_are_not_code_of_the_site() {
        for (mark, near) in OF_NEXT {
            let inside = [mark, near].map(|part| part.replace(['\\', '\''], ""));
            let written = |start: &str| {
                format!(
                    "(self.webpackChunk_N_E=[]).push([[1],{{7:e=>{{{start}a('{}');b('{}')}},8:e=>{{own()}}}}])",
                    inside[0], inside[1]
                )
            };
            let path = Path::new("out/_next/static/chunks/1.js");
            let copied = own_code(path, written("")).text;
            assert!(copied.contains(&inside[0]), "{mark}: {copied}");
            let chunk = written("Object.defineProperty(t,\"__esModule\",{value:!0});");
            let kept = own_code(Path::new("out/_next/static/chunks/1.js"), chunk).text;
            assert!(kept.contains("own()"), "{mark}: {kept}");
            assert!(!kept.contains(&inside[0]), "{mark}: {kept}");
        }
    }

    #[test]
    fn chunks_that_a_chunk_lists_are_known() {
        let list = "a.v(b=>Promise.all([\"static/chunks/a.js\",\"static/chunks/b.js\"].map(b=>a.l(b))).then(c))";
        let (left, files) = listed(list);
        assert_eq!(files, ["static/chunks/a.js", "static/chunks/b.js"]);
        assert!(loads_more(list) && !loads_more(&left), "{left}");
        assert_eq!(
            listed(&list.replace("static/chunks/b.js", "/b.js")).1,
            Vec::<String>::new()
        );
    }

    #[test]
    fn the_loader_of_the_framework_is_not_read() {
        let runtime =
            |path: &str| own_code(Path::new(path), "self.webpackChunk_N_E".to_owned()).text;
        assert_eq!(runtime("out/_next/static/chunks/webpack-1.js"), "");
        assert_ne!(runtime("out/_next/static/chunks/pages/webpack-1.js"), "");
        assert_ne!(runtime("out/_next/static/chunks/webpack-demo.1.js"), "");
        let own = "(self.webpackChunk_N_E=[]).push([[1],{7:e=>{own()}}])";
        let named = Path::new("out/_next/static/chunks/webpack-guide.js");
        assert_eq!(own_code(named, own.to_owned()).text, own);
    }

    #[test]
    fn data_for_the_framework_is_no_script() {
        assert_eq!(
            pushed("self.__next_f.push([1,\"x\"])"),
            Some("x".to_owned())
        );
        assert!(pushed("(self.__next_f=self.__next_f||[]).push([0])").is_some());
        assert!(pushed("run(self.__next_f)").is_none());
        assert!(pushed("self.__next_f.push([0]);run()").is_none());
        let plain =
            read_payload(r#"0:["$","img",null,{"src":"/a.png","alt":"This document. The rest"}]"#);
        assert!(!plain.holds_code && plain.files.is_empty());
        for code in [
            r#"{"id":"r","children":"document.title=1"}"#,
            r#"{"src":"/resize.js"}"#,
            r#"{"src":"https://a.example/widget?x=1"}"#,
            r#"["$","$L5",null,{"src":"/embed/widget"}]"#,
            r#"["$","$L5",null,{"src":"https://x.example/embed.php"}]"#,
            r#"["$","script",null,{"src":"/run"}],["$","img",null,{"src":"/a.png","alt":""}]"#,
            r#"["$","$L5",null,{"id":"x","children":"resizeAll()"}]"#,
            r#"["$","$L5",null,{"dangerouslySetInnerHTML":{"__html":"run()"}}]"#,
            r#"["$","script",null,{"dangerouslySetInnerHTML":{"__html":"run()"}}]"#,
            r#"["$","div",null,{"dangerouslySetInnerHTML":{"__html":"$3"}}]["$","$L5",null,{"children":"$3"}]3:T10,<p>()=>x;</p>abc"#,
            r#"["$","div",null,{"dangerouslySetInnerHTML":{"__html":"<style>@import url(a.css)</style>"}}]"#,
        ] {
            assert!(read_payload(code).holds_code, "{code}");
        }
        for data in [
            r#"["$","img",null,{"src":"https://cdn.example/photo"}]"#,
            r#"["$","$L5",null,{"src":"https://cdn.example/photo?w=1","alt":"A fox"}]"#,
            r#"["$","$L5",null,{"src":"/a.webp?v=1"}]"#,
            r#"["$","script",null,{"src":"https://www.googletagmanager.com/gtag/js?id=1"}]"#,
            r#"["$","p",null,{"children":"A fox (red)"}]"#,
            r#"["$","script","script-0",{"src":"/_next/static/chunks/a.js","async":true}]"#,
            r#"["$","style",null,{"dangerouslySetInnerHTML":{"__html":"body{color:#000;background:#fff;margin:0}.next-error-h1{b:c}"}}]"#,
            r#"["$","p",null,{"children":"The function of a fox"}]"#,
            r#"["$","script",null,{"type":"application/ld+json","dangerouslySetInnerHTML":{"__html":"{\"a\":\"window.x\"}"}}]"#,
            r#"["$","div",null,{"dangerouslySetInnerHTML":{"__html":"<p>a =&gt; b</p>"}}]"#,
            r#"["$","div",null,{"dangerouslySetInnerHTML":{"__html":"$3"}}]3:T10,<p>()=>x;</p>abc4:["$","p"]"#,
        ] {
            assert!(!read_payload(data).holds_code, "{data}");
        }
        let files =
            read_payload(r#"4:I[9,["55","/_next/static/chunks/55-a.js"],""] static/css/a.css"#);
        assert_eq!(
            files.files,
            ["static/chunks/55-a.js", "static/css/a.css"].map(str::to_owned)
        );
    }

    #[cfg(feature = "js")]
    #[test]
    fn only_the_modules_of_the_framework_are_left_out() {
        let framework = "77:(e,t)=>{Object.defineProperty(t,\"__esModule\",{value:!0});o.rel=\"stylesheet\";(0,d.setAttributesFromProps)(createElement(\"script\"))}";
        let path = Path::new("a/_next/static/chunks/a.js");
        for own in [
            "4711(e,t,r){own()}",
            "1e3:(e,t)=>{own()}",
            "aB3x(e,t){own()}",
            "aB3x:(e,t)=>{own()}",
            "88:(e,{ a:b }=f())=>{own()}",
            "\"./app/x.js\":function(e){own()}",
            "88:e=>{own();q(\"next-route-announcer\",\"Minified React error #1\",\"__next_error__\")}",
            "88:e=>{own();href=\"https://nextjs.org/docs/messages/x\"}",
        ] {
            for chunk in [
                format!("(self.w=[]).push([[1],{{{framework},{own}}}])"),
                format!("(self.w=[]).push([[1],{{{own},{framework}}}])"),
            ] {
                let text = own_code(path, chunk).text;
                assert!(text.contains(own) && !text.contains("Props"), "{text}");
            }
        }
        let loader = framework.replace("o.rel=", "n={handleClientScriptLoad:function(){}};o.rel=");
        for chunk in [
            format!("(self.w=[]).push([[1],{{{loader},5:(e,t,r)=>{{var n=r(77);n()}}}}])"),
            format!(
                "T.push([t,{},5,(a,b)=>{{b.exports=a.r(77)}}])",
                loader.replacen(':', ",", 1)
            ),
        ] {
            let own = own_code(path, chunk);
            assert!(!own.text.contains("Props"), "{}", own.text);
            assert_eq!(own.loaders, ["77"]);
            assert!(asks_for(&own.text).contains("77"));
        }
        for (key, ids) in [
            ("1e3:", vec!["1e3"]),
            ("\"aB3x\":", vec!["\"aB3x\""]),
            ("77,78,", vec!["78", "77"]),
            ("...x,", Vec::new()),
        ] {
            let module = loader.replacen("77:", key, 1);
            let chunk = if key.ends_with(':') {
                format!("(self.w=[]).push([[1],{{{module}}}])")
            } else {
                format!("T.push([t,{module}])")
            };
            let own = own_code(path, chunk);
            assert_eq!(own.loaders, ids);
            assert_eq!(own.text.contains("Props"), ids.is_empty(), "{}", own.text);
        }
        let list = "96517,(e,t)=>{Symbol.for(\"react.lazy\");x(\"Minified React error #\"+n+\"; visit \")},22737,(e,t)=>{own()}";
        for chunk in [
            format!("(globalThis.T||=[]).push([1,{list}])"),
            format!("T.push([t,(()=>{{\"use strict\";return[{list}]}})()])"),
            format!("(()=>{{\"use strict\";T.push([t,...[{list}]])}})()"),
        ] {
            let text = own_code(path, chunk).text;
            assert!(text.contains("own()") && !text.contains("React"), "{text}");
        }
        for chunk in [
            format!("(self.w=[]).push([[1],{{{framework}}}]);own()"),
            format!("(self.w=[]).push([[1],{{{framework}}}],own())"),
        ] {
            assert!(own_code(path, chunk).text.contains("own()"));
        }
        let broken = format!("(self.w=[]).push([[1],{{{framework}}}");
        assert_eq!(own_code(path, broken.clone()).text, broken);
        let elsewhere = format!("(self.w=[]).push([[1],{{{framework}}}])");
        let kept = own_code(Path::new("a/assets/a.js"), elsewhere.clone()).text;
        assert_eq!(kept, elsewhere);
        for lazy in [
            "n.e(t[1]).then(()=>n(t[0]))",
            "Promise.all(t.slice(1).map(n.e))",
            "Promise.all(t.map(t=>e.l(t)))",
        ] {
            assert!(loads_more(lazy), "{lazy}");
        }
        assert!(loads_more("n.e(123)") && loads_more("e.A(9)") && !loads_more("a.e(b)"));
    }
}

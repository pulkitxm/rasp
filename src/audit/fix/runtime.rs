use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;

const OF_NEXT: [(&str, &str); 8] = [
    ("Minified React error #", "; visit "),
    ("error-decoder.html?invariant=\"+", "Minified"),
    ("\"next-route-announcer\"", "attachShadow"),
    ("__NEXT_IMAGE_IMPORTED=", "globalThis"),
    ("id:\"__next_error__\"", "children:"),
    ("next={version:", "appDir:"),
    (".setAttributesFromProps)(", "createElement(\"script\")"),
    ("\"setAttributesFromProps\",{", "enumerable"),
];

fn is_of_next(text: &str) -> bool {
    OF_NEXT
        .iter()
        .any(|(mark, near)| text.contains(mark) && text.contains(near))
}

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

pub(crate) fn own_code(path: &Path, text: String) -> String {
    let shown = path.to_string_lossy().replace('\\', "/");
    if !shown.contains(STATIC) {
        return text;
    }
    if is_runtime(path, &text) {
        return String::new();
    }
    if !is_of_next(&text) {
        return text;
    }
    without_framework(&text).unwrap_or(text)
}

#[cfg(feature = "js")]
fn without_framework(text: &str) -> Option<String> {
    super::bundle::without_modules(text, is_of_next)
}

#[cfg(not(feature = "js"))]
const fn without_framework(_: &str) -> Option<String> {
    None
}

pub(crate) fn loads_more(text: &str) -> bool {
    static LAZY: OnceLock<Option<Regex>> = OnceLock::new();
    LAZY.get_or_init(|| Regex::new(r#"\.(?:e|A)\((?:["\d]|[\w$]+\[\d+\]\))|\.map\((?:[\w$]+\.e\)|\(?[\w$]+\)?=>[\w$]+\.l\()"#).ok())
        .as_ref()
        .is_none_or(|lazy| lazy.is_match(text))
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
    address.captures_iter(text).any(|found| {
        let at = found.get_match().start();
        let url = found.get(1).map_or("", |url| url.as_str());
        let before = text.get(..at).unwrap_or_default();
        let start = before.rfind(START).map(|start| start + START.len());
        let kind = start
            .and_then(|start| before.get(start..)?.split('"').next())
            .unwrap_or_default();
        if SHOWN.contains(&kind) || url.is_empty() || super::scripts::only_measures(url) {
            return false;
        }
        let props = text.get(start.unwrap_or(at)..).unwrap_or_default();
        let props = props.split(START).next().unwrap_or_default();
        let shown = Path::new(url.split(['?', '#']).next().unwrap_or_default())
            .extension()
            .is_some_and(|extension| {
                [
                    "avif", "gif", "jpeg", "jpg", "mp4", "png", "svg", "webm", "webp",
                ]
                .iter()
                .any(|known| extension.eq_ignore_ascii_case(known))
            });
        kind == "script" || !(shown || props.contains("\"alt\":"))
    })
}

pub(crate) fn read_payload(text: &str) -> Payload {
    static FILES: OnceLock<Option<Regex>> = OnceLock::new();
    static CODE: OnceLock<Option<Regex>> = OnceLock::new();
    let code = found_by(
        &CODE,
        r#"(=>|\bfunction\b|\b(?:document|window|globalThis|self|location)(?:\.\w|\[)|dangerouslySetInnerHTML|"strategy"|"children":\s*"[^"]*[\w$]\([^"\s]*\);?")"#,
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

    use super::{loads_more, own_code, pushed, read_payload};

    #[test]
    fn the_loader_of_the_framework_is_not_read() {
        let runtime = |path: &str| own_code(Path::new(path), "self.webpackChunk_N_E".to_owned());
        assert_eq!(runtime("out/_next/static/chunks/webpack-1.js"), "");
        assert_ne!(runtime("out/_next/static/chunks/pages/webpack-1.js"), "");
        assert_ne!(runtime("out/_next/static/chunks/webpack-demo.1.js"), "");
        let own = "(self.webpackChunk_N_E=[]).push([[1],{7:e=>{own()}}])";
        let named = Path::new("out/_next/static/chunks/webpack-guide.js");
        assert_eq!(own_code(named, own.to_owned()), own);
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
        ] {
            assert!(read_payload(code).holds_code, "{code}");
        }
        for data in [
            r#"["$","img",null,{"src":"https://cdn.example/photo"}]"#,
            r#"["$","$L5",null,{"src":"https://cdn.example/photo?w=1","alt":"A fox"}]"#,
            r#"["$","$L5",null,{"src":"/a.webp?v=1"}]"#,
            r#"["$","script",null,{"src":"https://www.googletagmanager.com/gtag/js?id=1"}]"#,
            r#"["$","p",null,{"children":"A fox (red)"}]"#,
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
        let framework = "77:(e,t)=>{o.rel=\"stylesheet\";(0,d.setAttributesFromProps)(createElement(\"script\"))}";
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
                let text = own_code(path, chunk);
                assert!(text.contains(own) && !text.contains("Props"), "{text}");
            }
        }
        let list =
            "96517,(e,t)=>{x(\"Minified React error #\"+n+\"; visit \")},22737,(e,t)=>{own()}";
        for chunk in [
            format!("(globalThis.T||=[]).push([1,{list}])"),
            format!("T.push([1,(()=>{{\"use strict\";return[{list}]}})()])"),
            format!("(()=>{{\"use strict\";T.push([1,...[{list}]])}})()"),
        ] {
            let text = own_code(path, chunk);
            assert!(text.contains("own()") && !text.contains("React"), "{text}");
        }
        for chunk in [
            format!("(self.w=[]).push([[1],{{{framework}}}]);own()"),
            format!("(self.w=[]).push([[1],{{{framework}}}],own())"),
        ] {
            assert!(own_code(path, chunk).contains("own()"));
        }
        let broken = format!("(self.w=[]).push([[1],{{{framework}}}");
        assert_eq!(own_code(path, broken.clone()), broken);
        let elsewhere = format!("(self.w=[]).push([[1],{{{framework}}}])");
        let kept = own_code(Path::new("a/assets/a.js"), elsewhere.clone());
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

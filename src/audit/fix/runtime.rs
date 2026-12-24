use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;

const OF_NEXT: [&str; 8] = [
    "react.dev/errors/\"",
    "docs/error-decoder.html?invariant=",
    "nextjs.org/docs/messages/",
    "\"next-route-announcer\"",
    "__NEXT_IMAGE_IMPORTED",
    "__next_error__",
    "next={version:",
    "setAttributesFromProps",
];

const STATIC: &str = "/_next/static/";

fn is_runtime(path: &Path, text: &str) -> bool {
    let shown = path.to_string_lossy().replace('\\', "/");
    shown
        .rsplit_once(STATIC)
        .and_then(|(_, inside)| inside.strip_prefix("chunks/")?.strip_suffix(".js"))
        .is_some_and(|name| {
            !name.contains(['/', '.'])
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
    if !is_one_call(&text) || !OF_NEXT.iter().any(|mark| text.contains(mark)) {
        return text;
    }
    modules(&text)
        .into_iter()
        .filter(|module| !OF_NEXT.iter().any(|mark| module.contains(mark)))
        .collect()
}

pub(crate) fn loads_more(text: &str) -> bool {
    static LAZY: OnceLock<Option<Regex>> = OnceLock::new();
    LAZY.get_or_init(|| Regex::new(r#"\.(?:e|A)\(["\d]"#).ok())
        .as_ref()
        .is_none_or(|lazy| lazy.is_match(text))
}

pub(crate) fn lazy_chunks(path: &Path) -> Vec<PathBuf> {
    let Some(chunks) = path
        .ancestors()
        .find(|dir| dir.ends_with("_next/static/chunks"))
    else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = std::fs::read_dir(chunks)
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|extension| extension == "js"))
        .collect();
    found.sort();
    found
}

fn is_one_call(text: &str) -> bool {
    text.lines()
        .rfind(|line| !line.trim().is_empty() && !line.trim_start().starts_with("//"))
        .is_some_and(|line| line.trim_end().trim_end_matches(';').ends_with("])"))
}

fn modules(text: &str) -> Vec<&str> {
    static START: OnceLock<Option<Regex>> = OnceLock::new();
    let start = START.get_or_init(|| {
        Regex::new(
            r#"[,{(\[](?:\d[\de]*|"(?:\.{0,2}/|\[project\]|\()[^"\n]*")(?:[,:]\(?(?:async )?(?:\([^()]*\)=>|[\w$]+=>|function\b)|\([\w$,\s]*\)\{)"#,
        )
        .ok()
    });
    let mut found = Vec::new();
    let mut from = 0;
    for module in start.iter().flat_map(|start| start.find_iter(text)) {
        found.extend(text.get(from..module.start()));
        from = module.start();
    }
    found.extend(text.get(from..));
    found
}

pub(crate) fn is_payload(script: &str) -> bool {
    let script = script.trim().trim_end_matches(';');
    [
        "self.__next_f.push(",
        "(self.__next_f=self.__next_f||[]).push(",
    ]
    .iter()
    .find_map(|start| script.strip_prefix(start)?.strip_suffix(')'))
    .is_some_and(|data| serde_json::from_str::<serde::de::IgnoredAny>(data).is_ok())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{is_payload, loads_more, own_code};

    #[test]
    fn only_the_modules_of_the_framework_are_left_out() {
        let chunk = r#"(globalThis.T||=[]).push([1,96517,(e,t,r)=>{o.rel="stylesheet";x("https://react.dev/errors/"+n)},22737,(e,t)=>{img.style.width="1px"}])"#;
        let of = |path: &str| own_code(Path::new(path), chunk.to_owned());
        let own = of("out/_next/static/chunks/12g.js");
        assert!(own.contains("img.style.width"), "{own}");
        assert!(!own.contains("stylesheet"), "{own}");
        assert_eq!(of("out/assets/12g.js"), chunk, "another framework");
        let runtime = |path: &str| own_code(Path::new(path), "self.webpackChunk_N_E".to_owned());
        assert_eq!(runtime("out/_next/static/chunks/webpack-1.js"), "");
        assert_ne!(runtime("out/_next/static/chunks/pages/webpack-1.js"), "");
        assert_ne!(runtime("out/_next/static/chunks/webpack-demo.1.js"), "");
        assert_eq!(of("out/_next/static/chunks/webpack-1.js"), own);
        let webpack = r#"(self.webpackChunk_N_E=[]).push([[1],{4711:(e,t)=>{own()},815:function(e){r("reactjs.org/docs/error-decoder.html?invariant=")}}])"#;
        let own = own_code(Path::new("a/_next/static/a.js"), webpack.to_owned());
        assert!(own.contains("own()") && !own.contains("decoder"), "{own}");
    }

    #[test]
    fn data_for_the_framework_is_no_script() {
        assert!(is_payload("self.__next_f.push([1,\"x\"])"));
        assert!(is_payload("(self.__next_f=self.__next_f||[]).push([0])"));
        assert!(!is_payload("run(self.__next_f)"));
        assert!(!is_payload("self.__next_f.push([0]);run()"));
    }

    #[test]
    fn every_way_to_write_a_module_is_split() {
        let framework = "77:(e,t)=>{setAttributesFromProps()}";
        for own in [
            ",4711(e,t,r){own()}",
            ",1e3:(e,t)=>{own()}",
            ",7:(e)=>{own()}",
            ",\"./app/x.js\":function(e){own()}",
            ",\"[project]/app/x.js [app-client] (ecmascript)\",((e)=>{own()}",
        ] {
            let text = own_code(
                Path::new("a/_next/static/chunks/a.js"),
                format!("push([[1],{{{framework}{own}}}])"),
            );
            assert!(text.contains("own()") && !text.contains("Props"), "{text}");
        }
        let more = format!("push([[1],{{{framework}}}]);own()");
        let kept = own_code(Path::new("a/_next/static/chunks/a.js"), more.clone());
        assert_eq!(kept, more);
    }

    #[test]
    fn a_link_to_the_docs_of_the_framework_is_own_code() {
        let text =
            "push([[1],{4711:(e,t)=>{own();href=\"https://nextjs.org/docs?utm_source=x\"}}])";
        let own = own_code(Path::new("a/_next/static/chunks/a.js"), text.to_owned());
        assert_eq!(own, text);
        assert!(loads_more("n.e(123)") && loads_more("e.A(9)") && !loads_more("a.e(b)"));
    }
}

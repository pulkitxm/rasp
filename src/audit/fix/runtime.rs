use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;

const OF_NEXT: [&str; 8] = [
    "react.dev/errors",
    "docs/error-decoder",
    "nextjs.org/docs",
    "next-route-announcer",
    "__NEXT_IMAGE_IMPORTED",
    "__next_",
    "next={version:",
    "setAttributesFromProps",
];

pub(crate) fn own_code(path: &Path, text: String) -> String {
    let shown = path.to_string_lossy().replace('\\', "/");
    let Some((_, name)) = shown.rsplit_once("/_next/static/") else {
        return text;
    };
    let name = name.rsplit('/').next().unwrap_or_default();
    if ["webpack-", "turbopack-", "polyfills-"]
        .iter()
        .any(|start| name.starts_with(start))
    {
        return String::new();
    }
    if !OF_NEXT.iter().any(|mark| text.contains(mark)) {
        return text;
    }
    modules(&text)
        .into_iter()
        .filter(|module| !OF_NEXT.iter().any(|mark| module.contains(mark)))
        .collect()
}

fn modules(text: &str) -> Vec<&str> {
    static START: OnceLock<Option<Regex>> = OnceLock::new();
    let start = START.get_or_init(|| {
        Regex::new(r"[,{(\[]\d{2,}[,:](?:async )?(?:\([\w$,\s]*\)=>|[\w$]+=>|function\()").ok()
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
    let script = script.trim_start();
    script.starts_with("self.__next_f.push(")
        || script.starts_with("(self.__next_f=self.__next_f||[]).push(")
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{is_payload, own_code};

    #[test]
    fn only_the_modules_of_the_framework_are_left_out() {
        let chunk = r#"(globalThis.T||=[]).push([1,96517,(e,t,r)=>{o.rel="stylesheet";x("https://react.dev/errors/"+n)},22737,(e,t)=>{img.style.width="1px"}])"#;
        let of = |path: &str| own_code(Path::new(path), chunk.to_owned());
        let own = of("out/_next/static/chunks/12g.js");
        assert!(own.contains("img.style.width"), "{own}");
        assert!(!own.contains("stylesheet"), "{own}");
        assert_eq!(of("out/assets/12g.js"), chunk, "another framework");
        assert_eq!(of("out/_next/static/chunks/webpack-1.js"), "");
        let webpack = r#"(self.webpackChunk_N_E=[]).push([[1],{4711:(e,t)=>{own()},815:function(e){r("reactjs.org/docs/error-decoder")}}])"#;
        let own = own_code(Path::new("a/_next/static/a.js"), webpack.to_owned());
        assert!(own.contains("own()") && !own.contains("decoder"), "{own}");
    }

    #[test]
    fn data_for_the_framework_is_no_script() {
        assert!(is_payload("self.__next_f.push([1,\"x\"])"));
        assert!(is_payload("(self.__next_f=self.__next_f||[]).push([0])"));
        assert!(!is_payload("run(self.__next_f)"));
    }
}

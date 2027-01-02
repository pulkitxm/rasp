use super::*;

fn by_content(rel: &str, text: &str) -> Option<Keep> {
    super::by_content(Lang::detect(rel), text)
}

const LICENCE: &str = "/*!\n * A library v1.0.0\n * (c) 2024 A. Uthor\n * MIT\n */\n";
const SCRIPT: &str = r#"!function(t,e){"object"==typeof exports&&"undefined"!=typeof module?module.exports=e():"function"==typeof define&&define.amd?define(e):(t=t||self).a=e()}(this,function(){"use strict";var t=function(t){return t&&t.b?t.b:t};function e(n){this.c=n;for(var r=0;r<n.length;r++)t(n[r])}return e.prototype.d=function(){return this.c},e.prototype.f=function(n,t){var r=[];for(var i=0;i<n.length;i++)r.push(t(n[i],i));return r},e.g=function(n){return Array.isArray(n)?n:[n]},e.h=function(n){if(null==n)throw new TypeError("a");for(var t=Object(n),r=1;r<arguments.length;r++)for(var i in arguments[r])t[i]=arguments[r][i];return t},e});"#;
const SHEET: &str = ".g{font:1rem/1.5 a,b;letter-spacing:0;text-align:center;vertical-align:middle;white-space:nowrap}.h{border:1px solid #ddd;border-radius:4px;box-shadow:0 1px 2px rgba(0,0,0,.05)}.i{position:absolute;top:0;right:0;bottom:0;left:0;z-index:10}.a,.b{margin:0;padding:0}.a:hover{color:#fff;background:#000}.c>.d{display:flex;align-items:center;justify-content:space-between}@media (min-width:640px){.a{width:50%}.b{width:25%;float:left}}.e::before{content:\"\\201c\";font-size:4rem}.f{transform:translate(-50%,-50%)}";
const MAP: &str = r#"{"version":3,"file":"a.js","sources":["a.ts"],"names":[],"mappings":"AAAA"}"#;

#[test]
fn minified_code_is_known_by_its_content() {
    let crlf = |text: &str| text.replace('\n', "\r\n");
    for text in [
        SCRIPT.to_owned(),
        format!("{SCRIPT}\n"),
        format!("\u{feff}{SCRIPT}\n"),
        format!("{LICENCE}{SCRIPT}\n"),
        crlf(&format!("{LICENCE}{SCRIPT}\n")),
        format!("// a\n// b\n{SCRIPT}\n//# sourceMappingURL=a.js.map\n"),
        format!("#!/usr/bin/env node\n{SCRIPT}\n"),
        format!("{SCRIPT}\n{LICENCE}{SCRIPT}\n"),
        format!("{LICENCE}// a\n{SCRIPT}\n{SCRIPT}\n").replace('\n', "\r"),
        format!("{SCRIPT}{SCRIPT}\n").repeat(200),
        SCRIPT.replace("t.b?", "/[/\"]'/.test(t)?"),
        SCRIPT.replace("t.b?", "t.b==\"\u{65e5}\u{672c}\"?"),
    ] {
        assert_eq!(by_content("a.js", &text), Some(Keep::Minified), "{text}");
        assert_eq!(by_content("b/a.mjs", &text), Some(Keep::Minified), "{text}");
    }
    for text in [
        SHEET.to_owned(),
        format!("@charset \"UTF-8\";{SHEET}\n"),
        format!("{LICENCE}{SHEET}\n/*# sourceMappingURL=a.css.map */\n"),
    ] {
        assert_eq!(by_content("a.css", &text), Some(Keep::Minified), "{text}");
    }
}

#[test]
fn source_maps_and_the_files_tied_to_them_are_known() {
    let built = "var a = 1;\n";
    let long = "A".repeat(5000);
    for (rel, text) in [
        ("a.json", MAP.to_owned()),
        ("a.json", format!("{MAP}\n")),
        (
            "a.json",
            format!(
                "{{\"version\":3,\"sections\":[{{\"offset\":{{\"line\":0,\"column\":0}},\"map\":{MAP}}}]}}"
            ),
        ),
        ("a.json", format!("\u{feff}{MAP}\n")),
        ("a.json", format!(")]}}'\n{MAP}")),
        ("a.js", format!("{built}//# sourceMappingURL=a.js.map")),
        (
            "a.js",
            format!("{built}//# sourceMappingURL=a.js.map\r\n\r\n"),
        ),
        ("a.js", format!("{built}//@ sourceMappingURL=a.js.map\n")),
        (
            "a.js",
            format!("{built}//# sourceMappingURL=data:application/json;base64,{long}\n"),
        ),
        (
            "a.d.ts",
            "export {};\n//# sourceMappingURL=a.d.ts.map".to_owned(),
        ),
        (
            "a.css",
            "a {\n  b: c;\n}\n/*# sourceMappingURL=a.css.map */\n".to_owned(),
        ),
    ] {
        assert_eq!(by_content(rel, &text), Some(Keep::Mapped), "{rel} {text}");
    }
}

#[test]
fn lines_that_end_with_a_carriage_return_are_lines() {
    let line = "const a=b.c.d;\n";
    let style = ".a{color:red;}\n";
    for (rel, text) in [("a.js", line), ("a.css", style)] {
        let text = text.repeat(60);
        assert_eq!(by_content(rel, &text), None);
        assert_eq!(by_content(rel, &text.replace('\n', "\r\n")), None);
        assert_eq!(by_content(rel, &text.replace('\n', "\r")), None);
    }
    let linked = "a();\r//# sourceMappingURL=a.js.map\r";
    assert_eq!(by_content("a.js", linked), Some(Keep::Mapped));
}

#[test]
fn code_that_a_person_wrote_is_not_minified() {
    let long = "x".repeat(3000);
    let spaced = "const a = [b(1), b(2), b(3), b(4)]; ".repeat(40);
    let icons = "M10 20v-6h4v6h5v-8h3L12 3 2 12h3v8z ".repeat(60);
    let lines = "const a = (b) => { return c(b); };\n".repeat(400);
    for (rel, text) in [
        ("a.js", String::new()),
        (
            "a.css",
            ".b{background:url(a.png) -0px 0;width:16px;height:16px;display:inline-block;vertical-align:middle;margin:0 2px;padding:0;border:0;line-height:16px;text-indent:-9999px;overflow:hidden;cursor:pointer;zoom:1}\n".repeat(8),
        ),
        (
            "a.js",
            format!("export const f=a=>a{};\n", ".map(b=>b.c(d))".repeat(16)).repeat(30),
        ),
        ("a.json", "{\"version\":3,\"sections\":[],\"mappings\":1}".to_owned()),
        ("a.js", "a()".to_owned()),
        ("a.js", "\u{feff}".to_owned()),
        ("a.js", "/*".to_owned()),
        ("a.js", format!("// {long}")),
        ("a.js", format!("export const a = \"{long}\";\n")),
        (
            "a.js",
            format!("export const a = \"{long}\\\";;;;;;;;;;((((((((((\";\n"),
        ),
        ("a.js", format!("export const home = '{icons}';\n")),
        (
            "a.js",
            format!("export const a = '{icons}';\nexport const b = '{icons}';\n"),
        ),
        (
            "a.js",
            format!("exports.a = \"{}\";\n", SCRIPT.replace('"', "'").repeat(5)),
        ),
        ("a.js", spaced),
        ("a.js", format!("{lines}const a = '{long}';\n")),
        ("a.js", format!("{lines}{SCRIPT}\n")),
        ("a.js", lines),
        ("a.js", "a();b();c();d();e();f();g();h();i();\n".repeat(50)),
        (
            "a.js",
            format!("export default [{}];\n", "1024,".repeat(900)),
        ),
        (
            "a.js",
            format!("export default /{}/u;\n", "[a-z]|".repeat(900)),
        ),
        ("a.ts", format!("{SCRIPT}\n")),
        ("a.py", format!("{SCRIPT}\n")),
        ("a.md", format!("{SCRIPT}\n")),
        ("a.scss", format!("{SHEET}\n")),
        (
            "a.css",
            format!("a {{ background: url(data:image/png;base64,{long}); }}\n"),
        ),
        (
            "a.css",
            "a { color: red; margin: 0; padding: 0; } ".repeat(40),
        ),
        ("a.json", format!("{{\"a\":\"{long}\"}}")),
        (
            "a.json",
            "{\"version\":3,\"mappings\":{\"a\":1},\"sources\":[]}".to_owned(),
        ),
        ("a.json", "{\"mappings\":\"\",\"sources\":[]}".to_owned()),
        ("a.ts", format!("{SCRIPT}\n")),
        ("a.json", MAP.replace(":3", ":2")),
        ("a.json", MAP.replace('}', "")),
        ("a.js", "const url = '//# sourceMappingURL=a';\n".to_owned()),
        ("a.js", "//# sourceMappingURL=\n".to_owned()),
        ("a.js", "let a = `\n//# sourceMappingURL=${b}`".to_owned()),
        (
            "a.js",
            "let a = '\\\n//# sourceMappingURL=' + url;\n".to_owned(),
        ),
        (
            "a.css",
            format!(".a{{{}}}\n", "color:red;margin:0;".repeat(12)),
        ),
        (
            "a.js",
            "//# sourceMappingURL=a.map\nlet a = 1;\n".to_owned(),
        ),
    ] {
        let shown = text.get(..60).unwrap_or(&text);
        assert_eq!(by_content(rel, &text), None, "{rel} {shown}");
    }
}

#[test]
fn a_long_string_does_not_make_code_minified() {
    let font = format!("const font =\n  \"{}\";\n", "QUJD".repeat(600));
    let body = [0, 1, 2]
        .map(|n| format!("export function f{n}(a,b){{\n      return a+b*{n}\n}}\n"))
        .concat();
    let calls: Vec<_> = (0..30).map(|n| format!("f{}({n},1)", n % 3)).collect();
    let text = format!("{font}{body}const x=[{}];\n", calls.join(","));
    assert_eq!(by_content("a.js", &text), None);
}

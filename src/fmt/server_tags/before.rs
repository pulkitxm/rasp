use std::sync::LazyLock;

use regex::Regex;

use super::outside_browser_code;
use crate::generate::Random;

static NOT_SERVER_CODE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?is)<!--(?:-->|[^\[>].*?-->)|<script\s[^>]*?\btype\s*=\s*["']?[^"'\s>]*(?:template|tmpl|html|ejs|underscore)[^>]*>.*?</script\s*>"#,
    )
    .unwrap()
});

const PIECES: [&str; 32] = [
    "[",
    "<!--",
    "-->",
    "<!-->",
    "<!--->",
    "<script ",
    "<script\n",
    "<script",
    "<SCRIPT ",
    "<script\u{a0}",
    "<scripts ",
    "type=",
    "TYPE = \"",
    "type='",
    "xtype=",
    "text/template",
    "text/html",
    "x-tmpl",
    "module",
    "\"",
    "'",
    ">",
    ">",
    "</script>",
    "</script >",
    "</SCRIPT\n>",
    "</script",
    "<%",
    "%>",
    " ",
    "a",
    "\u{e9}",
];

#[test]
fn browser_code_is_found_like_the_old_pattern_did() {
    let mut changed = 0;
    for seed in 0..60_000 {
        let html = Random::new(seed).text(&PIECES, 40);
        let old = NOT_SERVER_CODE.replace_all(&html, "");
        assert_eq!(outside_browser_code(&html), old, "seed {seed}: {html:?}");
        changed += usize::from(old != html);
    }
    assert!(changed > 10_000, "{changed}");
}

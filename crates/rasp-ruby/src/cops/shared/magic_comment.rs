use std::sync::LazyLock;

use crate::ruby_regex::Regexp;
use crate::source::RubyStr;

const TOKEN: &str = r"([[:alnum:]\-_]+)";

crate::regexes! {
    EMACS = r"-\*-(.+)-\*-";
    VIM = r"#\s*vim:\s*(.+)";
}

static EMACS_TOKEN: LazyLock<Regexp> = LazyLock::new(|| {
    let keywords = "(?:en)?coding|frozen[_-]string[_-]literal|warn[_-]indent|\
                    shareable[_-]constant[_-]value";
    Regexp::new(&format!(r"\A(?:{keywords})\s*:\s*{TOKEN}\z"), "")
});
static EMACS_ENCODING: LazyLock<Regexp> =
    LazyLock::new(|| Regexp::new(&format!(r"\A(?:en)?coding\s*:\s*{TOKEN}\z"), ""));
static VIM_TOKEN: LazyLock<Regexp> =
    LazyLock::new(|| Regexp::new(&format!(r"\Afileencoding\s*=\s*{TOKEN}\z"), ""));
static SIMPLE_ENCODING: LazyLock<Regexp> = LazyLock::new(|| {
    let frozen = r"(?:frozen_string_literal:\s*(?:true|false))?";
    Regexp::new(
        &format!(r"\A\s*\#\s*{frozen}\s*(?:en)?coding: {TOKEN}"),
        "i",
    )
});
static SIMPLE: LazyLock<Regexp> = LazyLock::new(|| {
    let keywords = "frozen[_-]string[_-]literal|warn[_-]indent|\
                    shareable[_-]constant[_-]value|typed|(rbs_inline)";
    Regexp::new(&format!(r"\A\s*#\s*(?:{keywords}):\s*{TOKEN}\s*\z"), "i")
});

fn emacs_has(list: &str, wanted: &Regexp) -> bool {
    list.split(';')
        .any(|token| wanted.is_match(token.strip_ws()))
}

fn vim_has_encoding(list: &str) -> bool {
    let tokens: Vec<_> = list.split(", ").collect();
    tokens.len() > 1
        && tokens
            .iter()
            .any(|token| VIM_TOKEN.is_match(token.strip_ws()))
}

#[must_use]
pub fn is_magic_comment(text: &str) -> bool {
    if let Some(found) = EMACS.captures(text) {
        emacs_has(&found[1], &EMACS_TOKEN)
    } else if let Some(found) = VIM.captures(text) {
        vim_has_encoding(&found[1])
    } else {
        SIMPLE_ENCODING.is_match(text)
            || SIMPLE.captures(text).is_some_and(|found| {
                found.get(1).is_none() || matches!(&found[2], "enabled" | "disabled")
            })
    }
}

#[must_use]
pub fn is_encoding_comment(text: &str) -> bool {
    if let Some(found) = EMACS.captures(text) {
        emacs_has(&found[1], &EMACS_ENCODING)
    } else if let Some(found) = VIM.captures(text) {
        vim_has_encoding(&found[1])
    } else {
        SIMPLE_ENCODING.is_match(text)
    }
}

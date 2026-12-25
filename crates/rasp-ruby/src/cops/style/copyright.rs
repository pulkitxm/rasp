use std::borrow::Cow;

use crate::cop::{Cop, CopDef, Cx};
use crate::ruby_regex::Regexp;
use crate::tokens::Token;

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(Copyright),
    ..CopDef::new("Style/Copyright")
};

struct Copyright;

crate::regexes! {
    NOTICE_MARKER = r"\A(?:\\A|\^)?#(?:\\s[*+?]?|\s)*";
    ENCODING = r"\A#.*coding\s?[:=]\s?(?:UTF|utf)-8";
}

fn token_text<'a>(cx: &Cx<'a>, token: &Token) -> &'a str {
    token.range(cx.src).source()
}

fn without_marker(text: &str) -> &str {
    text.strip_prefix('#')
        .map_or(text, |rest| rest.trim_start_matches(' '))
}

fn is_notice_found(cx: &Cx<'_>, notice: &Regexp) -> bool {
    let mut lines = String::new();
    for token in cx.lexed_tokens().iter().take_while(|t| t.is_comment()) {
        let text = token_text(cx, token);
        lines.push_str(without_marker(text));
        lines.push('\n');
        if notice.is_match(text) {
            break;
        }
    }
    notice.is_match(&lines)
}

fn as_comment(notice: &str) -> String {
    notice
        .split_inclusive('\n')
        .map(|line| {
            if line.starts_with('#') {
                Cow::Borrowed(line)
            } else if line.trim_end_matches(['\r', '\n']).is_empty() {
                Cow::Borrowed("#\n")
            } else {
                Cow::Owned(format!("# {line}"))
            }
        })
        .collect()
}

fn insertion_token<'t>(cx: &'t Cx<'_>) -> Option<&'t Token> {
    let is_shebang = |text: &str| text.starts_with("#!") && !text.contains('\n');
    let is_match = |index: usize, accept: &dyn Fn(&str) -> bool| {
        cx.lexed_tokens()
            .get(index)
            .is_some_and(|token| token.is_comment() && accept(token_text(cx, token)))
    };
    let mut index = usize::from(is_match(0, &is_shebang));
    index += usize::from(is_match(index, &|text| ENCODING.is_match(text)));
    cx.lexed_tokens().get(index)
}

impl<'a> Cop<'a> for Copyright {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let Some(notice) = cx.config.str("Notice").filter(|text| !text.is_empty()) else {
            return;
        };
        let marker = NOTICE_MARKER.find(notice).map_or(0, |found| found.end());
        let Ok(regexp) = Regexp::compile(&notice[marker..], "") else {
            return;
        };
        if is_notice_found(cx, &regexp) {
            return;
        }
        let message = format!("Include a copyright notice matching /{notice}/ before any code.");
        if cx.root.is_none() {
            cx.offense(cx.range(0, 0), message);
            return;
        }
        cx.add(cx.range(0, 1), message, |fix| {
            if !cx.is_correcting() {
                return;
            }
            let text = as_comment(cx.config.str("AutocorrectNotice").unwrap_or_default());
            let lines: Vec<_> = text.split('\n').map(without_marker).collect();
            if text.is_empty() || !regexp.is_match(&lines.join("\n")) {
                cx.abort();
                return;
            }
            let at = insertion_token(cx).map_or(cx.range(0, 0), |token| token.range(cx.src));
            fix.insert_before(at, format!("{text}\n"));
        });
    }
}

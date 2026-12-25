use std::cell::LazyCell;

use regex::Regex;

use super::{
    EM_DASH, FileCtx, KEPT_IN_PROSE, PATCHES, Place, Places, SECRET_PATTERNS, SECRET_SHOWN_CHARS,
    SpanFix as _, TABLES, has_extension, is_invisible, may_hold_a_secret, private_key, shapes_text,
};
use crate::diagnostic::Finding;
use crate::generate::Random;
use crate::lang::Lang;

fn between_words(text: &str, from: usize, start: usize, end: usize) -> bool {
    const QUOTES: [char; 5] = ['"', '\'', '`', '(', ')'];
    let before = text.get(from..start).unwrap_or("");
    let before = before.rsplit(['\n', '|']).next().unwrap_or("");
    let after = text.get(end..).unwrap_or("");
    let after = after.split(['\n', '|']).next().unwrap_or("");
    let quoted = before.ends_with(QUOTES) && after.starts_with(QUOTES);
    !quoted && before.contains(char::is_alphanumeric) && after.contains(char::is_alphanumeric)
}

fn old_no_em_dash(ctx: &FileCtx<'_>, out: &mut Vec<Finding>) {
    let bytes = ctx.text.as_bytes();
    let mut found = memchr::memmem::find_iter(bytes, EM_DASH.as_bytes()).peekable();
    if found.peek().is_none() {
        return;
    }
    let places = Places::new(ctx);
    let mut kept = KEPT_IN_PROSE
        .iter()
        .filter(|_| places.outside == Place::Prose)
        .flat_map(|re| re.find_iter(ctx.text))
        .peekable();
    for at in found {
        let end = at + EM_DASH.len();
        while kept.next_if(|span| span.end() <= at).is_some() {}
        let fixable = match places.at(at) {
            Place::Comment => {
                let from = places
                    .lexed
                    .comment_at(at)
                    .map_or(0, |comment| comment.start);
                between_words(ctx.text, from, at, end)
            }
            Place::Prose => {
                kept.peek().is_none_or(|span| at < span.start())
                    && between_words(ctx.text, 0, at, end)
            }
            Place::Code | Place::Value => false,
        };
        let finding = Finding::new(
            at,
            end,
            "em-dash found; use a comma, colon or separate sentence",
        );
        if !fixable {
            out.push(finding);
            continue;
        }
        let spaces = |side: &[u8]| side.iter().take_while(|byte| **byte == b' ').count();
        let before = bytes.get(..at).unwrap_or(&[]);
        let start = before
            .iter()
            .rposition(|byte| *byte != b' ')
            .map_or(0, |last| last + 1);
        out.push(finding.with_span_fix(start, end + spaces(bytes.get(end..).unwrap_or(&[])), ", "));
    }
}
fn old_mask_secrets(line: &str) -> std::borrow::Cow<'_, str> {
    let patterns: &[(&str, Regex)] = if may_hold_a_secret(line) {
        &SECRET_PATTERNS
    } else {
        &[]
    };
    let spans: Vec<(usize, usize)> = patterns
        .iter()
        .flat_map(|(_, re)| re.find_iter(line).map(|m| (m.start(), m.end())))
        .chain(private_key::to_hide(line).map(|key| (key.start, key.end)))
        .collect();
    if spans.is_empty() {
        return std::borrow::Cow::Borrowed(line);
    }
    let hidden = |at: usize| {
        spans.iter().any(|&(start, end)| {
            (start..end).contains(&at)
                && line
                    .get(start..at)
                    .is_some_and(|shown| shown.chars().count() >= SECRET_SHOWN_CHARS)
        })
    };
    std::borrow::Cow::Owned(
        line.char_indices()
            .map(|(at, c)| if hidden(at) { '*' } else { c })
            .collect(),
    )
}

fn old_invisible_unicode(ctx: &FileCtx<'_>, out: &mut Vec<Finding>) {
    if ctx.text.is_ascii() {
        return;
    }
    let places = LazyCell::new(|| Places::new(ctx));
    let mut chars = ctx.text.char_indices().peekable();
    let mut last = None;
    while let Some((at, c)) = chars.next() {
        let before = last.replace(c);
        if !is_invisible(c) || (at == 0 && c == '\u{FEFF}') {
            continue;
        }
        if shapes_text(c, before, chars.peek().map(|&(_, after)| after)) {
            continue;
        }
        let finding = Finding::new(
            at,
            at + c.len_utf8(),
            format!("invisible character U+{:04X}", u32::from(c)),
        );
        out.push(if places.at(at) == Place::Value {
            finding
        } else {
            finding.with_fix("")
        });
    }
}

fn old_no_smart_quotes(ctx: &FileCtx<'_>, out: &mut Vec<Finding>) {
    if ctx.text.is_ascii() || !ctx.lang.is_code() {
        return;
    }
    let places = LazyCell::new(|| Places::new(ctx));
    for (at, c) in ctx.text.char_indices() {
        let replacement = match c {
            '\u{2018}' | '\u{2019}' => "'",
            '\u{201C}' | '\u{201D}' => "\"",
            _ => continue,
        };
        let finding = Finding::new(at, at + c.len_utf8(), "curly quote in code");
        out.push(if places.at(at) == Place::Value {
            finding
        } else {
            finding.with_fix(replacement)
        });
    }
}

fn old_trailing_whitespace(ctx: &FileCtx<'_>, out: &mut Vec<Finding>) {
    if ctx.lang == Lang::Markdown || has_extension(ctx, PATCHES) || has_extension(ctx, TABLES) {
        return;
    }
    let bytes = ctx.text.as_bytes();
    let mut start = 0;
    for end in memchr::memchr_iter(b'\n', bytes).chain([bytes.len()]) {
        let line = ctx.text.get(start..end).unwrap_or("");
        if matches!(line.as_bytes().last(), Some(b' ' | b'\t' | b'\r')) {
            let content = line.trim_end_matches('\r');
            let kept = content.trim_end_matches([' ', '\t']);
            if kept.len() < content.len() {
                out.push(
                    Finding::new(
                        start + kept.len(),
                        start + content.len(),
                        "trailing whitespace",
                    )
                    .with_fix(""),
                );
            }
        }
        start = end + 1;
    }
}

const PIECES: [&str; 48] = [
    "\u{2014}",
    "\u{2014}",
    " \u{2014} ",
    " \u{2014} ",
    "a",
    "b1",
    "\u{e9}",
    "\u{65e5}",
    " ",
    " ",
    "  ",
    "\t",
    "\n",
    "\n",
    "\r\n",
    "\r",
    "|",
    "\"",
    "'",
    "`",
    "(",
    ")",
    "<!-- ",
    " -->",
    "// ",
    "# ",
    "/*",
    "*/",
    "```\n",
    "](",
    "https://",
    ": ",
    "- ",
    "\u{2018}",
    "\u{2019}",
    "\u{201c}",
    "\u{201d}",
    "\u{ad}",
    "\u{200b}",
    "\u{200c}",
    "\u{200d}",
    "\u{feff}",
    "\u{202e}",
    "\u{2060}",
    "\u{1f469}",
    "\u{0e01}",
    "\u{0628}",
    "\u{fe0f}",
];

const PATHS: [&str; 9] = [
    "a.md", "a.md", "a.txt", "a.js", "a.py", "a.html", "a.yaml", "a.rs", "a.csv",
];

type Rule = fn(&FileCtx<'_>, &mut Vec<Finding>);

const RULES: [(&str, Rule, Rule); 4] = [
    ("no-em-dash", super::no_em_dash, old_no_em_dash),
    (
        "invisible-unicode",
        super::invisible_unicode,
        old_invisible_unicode,
    ),
    (
        "no-smart-quotes",
        super::no_smart_quotes,
        old_no_smart_quotes,
    ),
    (
        "trailing-whitespace",
        super::trailing_whitespace,
        old_trailing_whitespace,
    ),
];

#[test]
fn rules_that_jump_ahead_find_what_the_old_scans_did() {
    let mut found = RULES.map(|_| 0);
    for seed in 0..40_000 {
        let random = &mut Random::new(seed);
        let path = PATHS[random.below(PATHS.len())];
        let text = random.text(&PIECES, 40);
        let ctx = FileCtx::new(path, &text, Lang::detect(path));
        for ((name, new, old), found) in RULES.iter().zip(&mut found) {
            let (mut one, mut other) = (Vec::new(), Vec::new());
            new(&ctx, &mut one);
            old(&ctx, &mut other);
            assert_eq!(one, other, "seed {seed}: {name} in {path} {text:?}");
            *found += one.len();
        }
    }
    assert!(found.iter().all(|found| *found > 5_000), "{found:?}");
}

#[test]
fn secrets_are_masked_like_the_old_check_did() {
    let key = format!("AKIA{}", "A1B2C3D4".repeat(2));
    let token = format!("ghp_{}", "a1B2".repeat(9));
    let [header, footer] =
        ["BEGIN", "END"].map(|edge| format!("-----{edge} RSA PRIVATE {}-----", "KEY"));
    let pieces = [
        &*key,
        &token,
        &header,
        &footer,
        &key,
        "AKIA",
        "ghp_",
        "MIIEpAIBAAKCAQEA0x",
        "\u{e9}",
        "\u{1f980}",
        " ",
        "\"",
        "=",
        "a",
        "\n",
        "\\n",
    ];
    let mut masked = 0;
    for seed in 0..10_000 {
        let line = Random::new(seed).text(&pieces, 14);
        let new = super::mask_secrets(&line);
        assert_eq!(new, old_mask_secrets(&line), "seed {seed}: {line:?}");
        masked += usize::from(new != line);
    }
    assert!(masked > 2_000, "{masked}");
}

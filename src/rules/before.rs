use super::{
    EM_DASH, ESCAPED_BLANK, FileCtx, LineQuotes, PATCHES, Place, SECRET_SHOWN_CHARS, SECRETS,
    SpanFix as _, TABLES, between_words, has_extension, holds_apart, is_invisible,
    may_be_in_a_name, private_key, reads, shapes_text,
};
use crate::diagnostic::Finding;
use crate::generate::Random;
use crate::keep;
use crate::kept_spaces::Spaces;
use crate::lang::Lang;

fn old_no_em_dash(ctx: &FileCtx<'_>, out: &mut Vec<Finding>) {
    let bytes = ctx.text.as_bytes();
    for (at, _) in ctx.text.match_indices(EM_DASH) {
        let end = at + EM_DASH.len();
        let quoted = |span, kinds| LineQuotes::new(ctx.text).hold(span, at, kinds);
        let fixable = match ctx.place(at) {
            Place::Comment => ctx.comment(at).is_some_and(|comment| {
                let mark = if comment.body.starts_with("#'") { 2 } else { 0 };
                !quoted((comment.start + mark, comment.end), 3)
                    && !reads(ctx, &comment)
                    && between_words(ctx.text, comment.start, at, end)
            }),
            Place::Prose => {
                let kinds = if ctx.lang == Lang::Markdown { 1 } else { 3 };
                !quoted((0, ctx.text.len()), kinds) && between_words(ctx.text, 0, at, end)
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
    let spans: Vec<(usize, usize)> = SECRETS
        .iter()
        .filter_map(super::Secret::regex)
        .flat_map(|re| super::secrets_by(re, line).map(|m| (m.start(), m.end())))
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
    let chars: Vec<(usize, char)> = ctx.text.char_indices().collect();
    for (place, &(at, c)) in chars.iter().enumerate() {
        let hides = |&(at, c): &(usize, char)| is_invisible(c) && !(at == 0 && c == '\u{FEFF}');
        if !hides(&(at, c)) {
            continue;
        }
        let (before, rest) = chars.split_at(place);
        let after = rest.get(1..).unwrap_or(&[]);
        let last = |found: Option<&(usize, char)>| found.map(|(_, c)| *c);
        if shapes_text(c, last(before.last()), last(after.first())) {
            continue;
        }
        let finding = Finding::new(
            at,
            at + c.len_utf8(),
            format!("invisible character U+{:04X}", u32::from(c)),
        );
        let last_visible = last(before.iter().rev().find(|one| !hides(one)));
        let next_visible = last(after.iter().find(|(_, c)| !is_invisible(*c)));
        let is_page = ctx.lang == Lang::Html || has_extension(ctx.path, &["xml", "svg", "xhtml"]);
        let place = ctx.place(at);
        let is_read = || ctx.comment(at).is_some_and(|comment| reads(ctx, &comment));
        let reason = match place {
            Place::Value => Some(keep::VALUE),
            Place::Prose | Place::Code if is_page => Some(keep::VALUE),
            Place::Comment if is_read() => Some("not fixed: a program reads this comment"),
            _ if holds_apart(c, place, last_visible, next_visible) => {
                Some("not fixed: it keeps two characters apart")
            }
            Place::Code if may_be_in_a_name(ctx.lang, c) => {
                Some("not fixed: it may be part of a name")
            }
            _ => None,
        };
        out.push(match reason {
            Some(reason) => finding.without_fix(reason),
            None => finding.with_fix(""),
        });
    }
}

fn old_no_smart_quotes(ctx: &FileCtx<'_>, out: &mut Vec<Finding>) {
    if !ctx.lang.is_code() {
        return;
    }
    for (at, c) in ctx.text.char_indices() {
        let replacement = match c {
            '\u{2018}' | '\u{2019}' => "'",
            '\u{201C}' | '\u{201D}' => "\"",
            _ => continue,
        };
        let finding = Finding::new(at, at + c.len_utf8(), "curly quote in code");
        out.push(if ctx.place(at) == Place::Value {
            finding
        } else {
            finding.with_fix(replacement)
        });
    }
}

fn old_trailing_whitespace(ctx: &FileCtx<'_>, out: &mut Vec<Finding>) {
    if ctx.lang == Lang::Markdown
        || has_extension(ctx.path, PATCHES)
        || has_extension(ctx.path, TABLES)
    {
        return;
    }
    let mut start = 0;
    for line in ctx.text.split_inclusive('\n') {
        let content = line.trim_end_matches(['\n', '\r']);
        let kept = content.trim_end_matches([' ', '\t', '\r']);
        let run = content.get(kept.len()..).unwrap_or("");
        if let Some(blank) = run.find([' ', '\t']) {
            let (from, to) = (start + kept.len() + blank, start + content.len());
            let spaces = Spaces::new(ctx);
            let literals = ctx.literals();
            let finding = Finding::new(from, to, "trailing whitespace");
            out.push(if ctx.lang == Lang::PowerShell && kept.ends_with('`') {
                finding.without_fix(ESCAPED_BLANK)
            } else if !ctx.is_read_exactly(from) && literals.keeps_blank(ctx.text, from) {
                finding.without_fix(literals.reason())
            } else if spaces.keep(from, to) && !ctx.is_read_by_literals_alone(to) {
                finding.without_fix(spaces.reason(to))
            } else {
                finding.with_fix("\r".repeat(run.matches('\r').count() - blank))
            });
        }
        start += line.len();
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

#[test]
fn a_cloudflare_key_is_masked_however_its_name_is_written() {
    let key = "q7Rk2LmX9vTz4WcB8nHs1JdF6pYg3KaE5uQw0ZiN";
    for (name, end) in [
        ("cloudflare", "_api_token"),
        ("cf", "_api_key"),
        ("cf", "-auth-key"),
    ] {
        for upper in 0..1_usize << name.len() {
            let name: String = name
                .char_indices()
                .map(|(at, c)| {
                    if upper >> at & 1 == 1 {
                        c.to_ascii_uppercase()
                    } else {
                        c
                    }
                })
                .collect();
            let line = format!("{name}{end} = \"{key}\"");
            let masked = super::mask_secrets(&line);
            assert!(!masked.contains(key), "{masked}");
            assert_eq!(masked, old_mask_secrets(&line));
        }
    }
}

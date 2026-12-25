use crate::cop::Cx;
use crate::tokens::Token;

pub fn check_before<'a>(cx: &Cx<'a>, is_kind: fn(&Token) -> bool, name: &str) {
    let block_style = cx.all.for_cop("Layout/SpaceInsideBlockBraces");
    let after_curly = block_style.str("EnforcedStyle").unwrap_or("space") == "space";
    let parens = cx.all.for_enabled_cop("Layout/SpaceInsideParens");
    let after_parens = matches!(parens.str("EnforcedStyle"), Some("space" | "compact"));
    for pair in cx.tokens.windows(2) {
        let (first, second) = (&pair[0], &pair[1]);
        if !is_kind(second)
            || second.begin <= first.end
            || cx.token_line(first) != cx.token_line(second)
            || (first.is_left_curly_brace() && after_curly)
            || (first.is_left_parens() && after_parens)
        {
            continue;
        }
        let space = cx.range(first.end as usize, second.begin as usize);
        cx.add(space, format!("Space found before {name}."), |fix| {
            fix.remove(space);
        });
    }
}

pub fn check_after<'a>(
    cx: &Cx<'a>,
    kind: fn(&Token, &Token) -> Option<&'static str>,
    style_cop: &str,
) {
    let style = cx.all.for_cop(style_cop).str("EnforcedStyle");
    for pair in cx.lexed_tokens().windows(2) {
        let (first, second) = (&pair[0], &pair[1]);
        let Some(name) = kind(first, second) else {
            continue;
        };
        if cx.token_line(first) != cx.token_line(second)
            || second.begin != first.begin + 1
            || matches!(
                second.kind,
                "tRPAREN" | "tRBRACK" | "tPIPE" | "tSTRING_DEND"
            )
            || (second.is_right_curly_brace() && style == Some("no_space"))
        {
            continue;
        }
        let range = first.range(cx.src);
        cx.add(range, format!("Space missing after {name}."), |fix| {
            fix.replace(range, format!("{} ", range.source()));
        });
    }
}

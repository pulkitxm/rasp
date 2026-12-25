use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::frozen_string_literal::{
    FROZEN_STRING_LITERAL_ENABLED, has_frozen_string_literal_comment,
    is_frozen_string_literal_specified, is_frozen_string_literals_enabled,
};
use crate::cops::shared::magic_comment::{Keyword, MagicComment};
use crate::rewriter::Corrector;
use crate::source::Range;
use crate::tokens::Token;
use crate::util::{Space, with_surrounding_space};

pub static COP: CopDef = CopDef {
    min_ruby: 23,
    autocorrect: true,
    make: |_| Box::new(FrozenStringLiteralComment),
    ..CopDef::new("Style/FrozenStringLiteralComment")
};

struct FrozenStringLiteralComment;

const MSG_MISSING_TRUE: &str = "Missing magic comment `# frozen_string_literal: true`.";
const MSG_MISSING: &str = "Missing frozen string literal comment.";
const MSG_UNNECESSARY: &str = "Unnecessary frozen string literal comment.";
const MSG_DISABLED: &str = "Frozen string literal comment must be set to `true`.";

fn frozen_string_literal_range<'a>(cx: &Cx<'a>) -> Option<Range<'a>> {
    cx.lexed_tokens()
        .iter()
        .map(|token| token.range(cx.src))
        .find(|range| {
            MagicComment::parse(range.source()).is_specified(Keyword::FrozenStringLiteral)
        })
}

fn last_special_comment<'a>(cx: &Cx<'a>) -> Option<Range<'a>> {
    let range = |token: &Token| token.range(cx.src);
    let mut tokens = cx.lexed_tokens().iter().map(range).peekable();
    let shebang = tokens.next_if(|token| token.source().starts_with("#!"));
    tokens
        .next()
        .filter(|token| MagicComment::parse(token.source()).is_specified(Keyword::Encoding))
        .or(shebang)
}

fn insert_comment<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>) {
    if let Some(comment) = last_special_comment(cx) {
        fix.insert_after(
            cx.src.line_range(comment.line()),
            format!("\n{FROZEN_STRING_LITERAL_ENABLED}"),
        );
    } else {
        fix.insert_before(cx.src.whole(), format!("{FROZEN_STRING_LITERAL_ENABLED}\n"));
    }
}

impl<'a> Cop<'a> for FrozenStringLiteralComment {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        if cx.tokens.is_empty() {
            return;
        }
        let start = cx.range(0, 1);
        match cx.style() {
            "never" => {
                if has_frozen_string_literal_comment(cx)
                    && let Some(comment) = frozen_string_literal_range(cx)
                {
                    cx.add(comment, MSG_UNNECESSARY, |fix| {
                        fix.remove(with_surrounding_space(comment, Space::RIGHT));
                    });
                }
            }
            "always_true" => {
                if !is_frozen_string_literal_specified(cx) {
                    cx.add(start, MSG_MISSING_TRUE, |fix| insert_comment(cx, fix));
                } else if !is_frozen_string_literals_enabled(cx)
                    && let Some(comment) = frozen_string_literal_range(cx)
                {
                    cx.add(comment, MSG_DISABLED, |fix| {
                        let text =
                            MagicComment::parse(comment.source()).new_frozen_string_literal(true);
                        fix.replace(cx.src.line_range(comment.line()), text);
                    });
                }
            }
            _ => {
                if !has_frozen_string_literal_comment(cx) {
                    cx.add(start, MSG_MISSING, |fix| insert_comment(cx, fix));
                }
            }
        }
    }
}

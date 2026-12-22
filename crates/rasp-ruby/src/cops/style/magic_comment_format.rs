use std::sync::LazyLock;

use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::magic_comment::MagicComment;
use crate::file::Comment;
use crate::ruby_regex::Regexp;
use crate::source::{Range, RubyStr};

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(MagicCommentFormat),
    ..CopDef::new("Style/MagicCommentFormat")
};

struct MagicCommentFormat;

const DIRECTIVE: &str = "(?:en)?coding|frozen[_-]string[_-]literal|rbs_inline|warn[_-]indent\
                         |shareable[_-]constant[_-]value|typed";

static DIRECTIVES: LazyLock<Regexp> = LazyLock::new(|| Regexp::new(DIRECTIVE, "i"));
static VALUES: LazyLock<Regexp> =
    LazyLock::new(|| Regexp::new(&format!("(?i:{DIRECTIVE}): *(.*?)(?=;|$)"), ""));

#[derive(Clone, Copy)]
enum Capitalization {
    Lowercase,
    Uppercase,
}

impl Capitalization {
    fn of(cx: &Cx<'_>, key: &str) -> Option<Self> {
        let name = cx.config.str(key)?;
        let is_supported = cx
            .config
            .strings("SupportedCapitalizations")
            .iter()
            .any(|supported| supported == name);
        match name {
            "lowercase" if is_supported => Some(Self::Lowercase),
            "uppercase" if is_supported => Some(Self::Uppercase),
            _ => {
                if !is_supported {
                    cx.abort();
                }
                None
            }
        }
    }

    fn apply(capitalization: Option<Self>, text: &str) -> String {
        match capitalization {
            Some(Self::Lowercase) => text.to_lowercase(),
            Some(Self::Uppercase) => text.to_uppercase(),
            None => text.to_owned(),
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Lowercase => "lowercase",
            Self::Uppercase => "uppercase",
        }
    }
}

fn ranges<'a>(comment: Comment<'a>, pattern: &Regexp, group: usize) -> Vec<Range<'a>> {
    let text = comment.text();
    let begin = comment.range.begin_pos();
    pattern
        .captures_iter(text)
        .filter_map(|found| {
            let found = found.get(group)?;
            let start = begin + text[..found.start()].char_len();
            Some(
                comment
                    .range
                    .with_begin(start)
                    .resize(found.as_str().char_len()),
            )
        })
        .collect()
}

fn check<'a>(
    cx: &Cx<'a>,
    ranges: Vec<Range<'a>>,
    message: &str,
    corrected: impl Fn(&str) -> String,
) {
    for range in ranges {
        let replacement = corrected(range.source());
        if replacement != range.source() {
            cx.add(range, message, |fix| fix.replace(range, replacement));
        }
    }
}

impl<'a> Cop<'a> for MagicCommentFormat {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        if cx.root.is_none() {
            return;
        }
        let code_line = cx
            .lexed_tokens()
            .iter()
            .find(|token| !token.is_comment())
            .map_or(usize::MAX, |token| cx.token_line(token));
        let is_snake = cx.is_style("snake_case");
        let (wrong, separator, style) = if is_snake {
            ('-', "_", "snake")
        } else {
            ('_', "-", "kebab")
        };
        let magic_comments = cx.comments.iter().filter(|comment| {
            comment.line() < code_line && MagicComment::parse(comment.text()).is_valid()
        });
        for comment in magic_comments {
            let directive_case = Capitalization::of(cx, "DirectiveCapitalization");
            let value_case = Capitalization::of(cx, "ValueCapitalization");
            let case = match directive_case {
                Some(Capitalization::Lowercase) => "lower ",
                Some(Capitalization::Uppercase) => "upper ",
                None => "",
            };
            let message = format!("Prefer {case}{style} case for magic comments.");
            check(cx, ranges(*comment, &DIRECTIVES, 0), &message, |text| {
                Capitalization::apply(directive_case, text).replace(wrong, separator)
            });
            if let Some(case) = value_case {
                let message = format!("Prefer {} for magic comment values.", case.name());
                check(cx, ranges(*comment, &VALUES, 1), &message, |text| {
                    Capitalization::apply(value_case, text)
                });
            }
        }
    }
}

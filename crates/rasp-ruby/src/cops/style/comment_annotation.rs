use std::cmp::Reverse;

use crate::cop::{Cop, CopDef, Cx};
use crate::file::Comment;
use crate::ruby_regex::Regexp;
use crate::source::{Range, RubyStr};
use crate::util::is_comment_line;

pub static COP: CopDef = CopDef {
    autocorrect: true,
    make: |_| Box::new(CommentAnnotation),
    ..CopDef::new("Style/CommentAnnotation")
};

struct CommentAnnotation;

struct Annotation<'a> {
    range: Range<'a>,
    keyword: &'a str,
    has_colon: bool,
    has_space: bool,
    has_note: bool,
}

fn is_capitalized(word: &str) -> bool {
    let mut chars = word.chars();
    chars.next().is_none_or(|first| !first.is_lowercase()) && !chars.any(char::is_uppercase)
}

impl<'a> Annotation<'a> {
    fn new(comment: Comment<'a>, regexp: &Regexp) -> Option<Self> {
        let found = regexp.captures(comment.text())?;
        let part = |index| found.get(index).map_or("", |part| part.as_str());
        let keyword = found.get(2)?;
        let (margin, colon, space) = (part(1), part(3), part(4));
        let length = keyword.as_str().char_len() + colon.char_len() + space.char_len();
        let begin = comment.range.begin_pos() + margin.char_len();
        Some(Self {
            range: comment.range.src.range(begin, begin + length),
            keyword: comment.text().get(keyword.range())?,
            has_colon: !colon.is_empty(),
            has_space: !space.is_empty(),
            has_note: found.get(5).is_some(),
        })
    }

    fn is_annotation(&self) -> bool {
        let is_word_of_sentence =
            is_capitalized(self.keyword) && !self.has_colon && self.has_space && self.has_note;
        (self.has_colon || self.has_space) && !is_word_of_sentence
    }

    fn is_correct(&self, requires_colon: bool) -> bool {
        self.has_space
            && self.has_note
            && !self.keyword.chars().any(char::is_lowercase)
            && self.has_colon == requires_colon
    }

    fn message(&self, requires_colon: bool) -> String {
        let keyword = self.keyword;
        if !self.has_note {
            return format!("Annotation comment, with keyword `{keyword}`, is missing a note.");
        }
        let colon = if requires_colon { "a colon, and " } else { "" };
        format!(
            "Annotation keywords like `{keyword}` should be all upper case, \
             followed by {colon}a space, then a note describing the problem."
        )
    }
}

fn annotation_regexp(cx: &Cx<'_>) -> Regexp {
    let mut keywords = cx.config.strings("Keywords");
    keywords.sort_by_key(|keyword| Reverse(keyword.char_len()));
    let keywords: Vec<_> = keywords
        .iter()
        .map(|keyword| fancy_regex::escape(keyword).into_owned())
        .collect();
    let keywords = keywords.join("|");
    Regexp::shared(
        &format!(r"^(# ?)(\b(?:{keywords})\b)(\s*:)?(\s+)?(\S+)?"),
        "i",
    )
}

impl<'a> Cop<'a> for CommentAnnotation {
    fn on_new_investigation(&mut self, cx: &Cx<'a>) {
        let requires_colon = cx.config.truthy("RequireColon");
        let regexp = annotation_regexp(cx);
        let mut previous_line = None;
        for &comment in &cx.comments {
            let line = comment.line();
            let is_first = previous_line.is_none_or(|previous| previous + 1 < line);
            previous_line = Some(line);
            if !is_first && is_comment_line(comment.range.source_line()) {
                continue;
            }
            let Some(annotation) = Annotation::new(comment, &regexp) else {
                continue;
            };
            if !annotation.is_annotation() || annotation.is_correct(requires_colon) {
                continue;
            }
            cx.add(
                annotation.range,
                annotation.message(requires_colon),
                |fix| {
                    if annotation.has_note {
                        let colon = if requires_colon { ":" } else { "" };
                        let keyword = annotation.keyword.to_uppercase();
                        fix.replace(annotation.range, format!("{keyword}{colon} "));
                    }
                },
            );
        }
    }
}

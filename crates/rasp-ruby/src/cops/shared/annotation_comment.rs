use crate::cop::Cx;
use crate::file::Comment;
use crate::ruby_regex::Regexp;
use crate::source::RubyStr;

#[derive(Debug)]
pub struct AnnotationKeywords(Regexp);

#[derive(Clone, Copy, Debug, Default)]
pub struct AnnotationComment<'a> {
    keyword: Option<&'a str>,
    colon: Option<&'a str>,
    space: Option<&'a str>,
    note: Option<&'a str>,
}

impl AnnotationKeywords {
    #[must_use]
    pub fn new(cx: &Cx<'_>) -> Self {
        let mut keywords = cx
            .all
            .for_cop("Style/CommentAnnotation")
            .strings("Keywords");
        keywords.sort_by_key(|keyword| std::cmp::Reverse(keyword.char_len()));
        let union = if keywords.is_empty() {
            "(?!)".to_owned()
        } else {
            let escaped: Vec<_> = keywords.iter().map(|k| fancy_regex::escape(k)).collect();
            escaped.join("|")
        };
        Self(Regexp::shared(
            &format!(r"^# ?(\b(?:{union})\b)(\s*:)?(\s+)?(\S+)?"),
            "i",
        ))
    }

    #[must_use]
    pub fn parse<'a>(&self, comment: Comment<'a>) -> AnnotationComment<'a> {
        let Some(found) = self.0.captures(comment.text()) else {
            return AnnotationComment::default();
        };
        let group = |index| found.get(index).map(|m| m.as_str());
        AnnotationComment {
            keyword: group(1),
            colon: group(2),
            space: group(3),
            note: group(4),
        }
    }
}

fn is_capitalized(word: &str) -> bool {
    let mut chars = word.chars();
    chars.next().is_none_or(|c| c.to_uppercase().eq([c])) && chars.all(|c| c.to_lowercase().eq([c]))
}

impl AnnotationComment<'_> {
    #[must_use]
    pub fn is_annotation(&self) -> bool {
        self.keyword.is_some_and(|keyword| {
            (self.colon.is_some() || self.space.is_some())
                && !(is_capitalized(keyword)
                    && self.colon.is_none()
                    && self.space.is_some()
                    && self.note.is_some())
        })
    }
}

use super::super::super::Check;
use super::super::super::options::Options;
use super::content;

const OPEN: usize = "/**".len();
const CLOSE: usize = "*/".len();

pub(super) fn build(options: &mut Options<'_>) -> Check {
    let flags = if options.flag("ignoreCase", false) {
        "i"
    } else {
        ""
    };
    let format = options.pattern_with("format", "^$", flags);
    if options.flag("ignoreMarkup", false) {
        options.refuse("ignoreMarkup");
    }
    content::every(options, move |source, comment, _, found| {
        let text = source.file.text(comment.start, comment.end);
        let text = text.get(OPEN..text.len().saturating_sub(CLOSE));
        if !comment.is_repeated && text.is_some_and(|text| format.finds(text)) {
            let line = source.file.line(comment.start);
            found.line(line, "The Javadoc text matches a forbidden pattern");
        }
    })
}
